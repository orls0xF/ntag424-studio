//! Authentication and secure messaging (AES and LRP) for NTAG 424 DNA.
//!
//! This module implements:
//!
//! * `AuthenticateEV2First` (`71`) and `AuthenticateEV2NonFirst` (`77`) with
//!   session key derivation (datasheet NT4H2421Gx §9.1.7, AN12196 §5.6), and
//!   their LRP variants `AuthenticateLRPFirst` / `AuthenticateLRPNonFirst`
//!   (§9.2.5–§9.2.7, AN12321 §4): one [`Session`] type with a [`CryptoMode`].
//! * Secure messaging in the three communication modes (`Plain`, `MAC`,
//!   `Full`) with the command counter / transaction identifier rules from the
//!   datasheet §9.1.2–§9.1.10 (see also `docs/ARCHITECTURE.md`).
//! * Native response chaining (`91AF` → `90 AF 00 00 00`) and native command
//!   chaining (continuation frames sent with `AF`) for bodies that do not fit a
//!   short APDU. Secure messaging is applied over the whole, unsplit message.
//! * A status word → short English message mapping used for every card error.
//!
//! The PICC leaves the authenticated state on **any** error inside secure
//! messaging (datasheet §9.1.9). Callers must therefore discard the
//! [`Session`] whenever a function that took it returns an error, except for
//! [`AppError::Input`] errors, which are always raised before anything is sent.

use std::fmt;

use zeroize::Zeroizing;

use super::apdu::{Response, Transport, wrap_native};
use super::crypto::{
    Key16, ZERO_IV, aes_cbc_decrypt, aes_cbc_encrypt, aes_ecb_encrypt_block, cmac, cmac_t,
    mac_truncate, pad_m2, rotl1, unpad_m2,
};
use super::lrp::LrpKey;
use crate::error::{AppError, AppResult};

/// Native command code of `AuthenticateEV2First`.
pub const CMD_AUTH_EV2_FIRST: u8 = 0x71;
/// Native command code of `AuthenticateEV2NonFirst`.
pub const CMD_AUTH_EV2_NON_FIRST: u8 = 0x77;
/// Native command code used for additional frames (both directions).
pub const CMD_ADDITIONAL_FRAME: u8 = 0xAF;

/// Largest data field of a short ISO 7816-4 APDU. Native command bodies longer
/// than this are sent with native command chaining (`AF` continuation frames).
pub const MAX_APDU_DATA: usize = 255;

/// Upper bound on the number of response frames accepted for one command, so a
/// misbehaving card cannot keep the PC in an endless `91AF` loop.
const MAX_RESPONSE_FRAMES: usize = 32;

/// Length of the truncated secure-messaging MAC.
const MAC_LEN: usize = 8;

/// Communication mode used to protect a command and its response. The type
/// is owned by the data model (it is also part of the file settings); it is
/// re-exported here because every secure-messaging function takes it.
pub use super::model::{CommMode, CryptoMode};

/// Session keys: AES (EV2) or LRP with its encryption counter (§9.2.4).
enum Keys {
    Aes {
        enc: Zeroizing<Key16>,
        mac: Zeroizing<Key16>,
    },
    Lrp {
        enc: Box<LrpKey>,
        mac: Box<LrpKey>,
        enc_ctr: u32,
    },
}

/// An active secure-messaging session (AES or LRP).
///
/// The session keys are wiped on drop. The [`fmt::Debug`] implementation
/// never prints them.
pub struct Session {
    keys: Keys,
    ti: [u8; 4],
    cmd_ctr: u16,
    key_no: u8,
}

impl Session {
    /// Key number used by the most recent successful authentication.
    pub fn key_no(&self) -> u8 {
        self.key_no
    }

    /// Secure-messaging mode of this session.
    pub fn mode(&self) -> CryptoMode {
        match self.keys {
            Keys::Aes { .. } => CryptoMode::Aes,
            Keys::Lrp { .. } => CryptoMode::Lrp,
        }
    }

    /// Transaction identifier chosen by the PICC in `AuthenticateEV2First`.
    pub fn ti(&self) -> [u8; 4] {
        self.ti
    }

    /// Current command counter (the value the next command will use).
    pub fn cmd_ctr(&self) -> u16 {
        self.cmd_ctr
    }

    /// Builds a session from known parts (test vectors only).
    #[cfg(test)]
    pub(crate) fn from_parts(
        enc_key: Key16,
        mac_key: Key16,
        ti: [u8; 4],
        cmd_ctr: u16,
        key_no: u8,
    ) -> Self {
        Session {
            keys: Keys::Aes {
                enc: Zeroizing::new(enc_key),
                mac: Zeroizing::new(mac_key),
            },
            ti,
            cmd_ctr,
            key_no,
        }
    }

    /// AES session (enc, mac) keys (test assertions only).
    #[cfg(test)]
    fn aes_keys(&self) -> (&Key16, &Key16) {
        match &self.keys {
            Keys::Aes { enc, mac } => (enc, mac),
            Keys::Lrp { .. } => panic!("not an AES session"),
        }
    }

    /// Session encryption key (test assertions only).
    #[cfg(test)]
    pub(crate) fn enc_key(&self) -> &Key16 {
        self.aes_keys().0
    }

    /// Session MAC key (test assertions only).
    #[cfg(test)]
    pub(crate) fn mac_key(&self) -> &Key16 {
        self.aes_keys().1
    }

    /// `Full` mode encryption of padded data. AES: CBC with IV
    /// `E(KSesAuthENC, prefix || TI || ctr(LE) || 00×8)` (command `A5 5A`,
    /// response `5A A5`). LRP: LRICB with EncCtr, which advances.
    fn crypt(&mut self, prefix: [u8; 2], ctr: u16, data: &[u8], encrypt: bool) -> Vec<u8> {
        let ti = self.ti;
        match &mut self.keys {
            Keys::Aes { enc, .. } => {
                let mut b = [0u8; 16];
                b[..2].copy_from_slice(&prefix);
                b[2..6].copy_from_slice(&ti);
                b[6..8].copy_from_slice(&ctr.to_le_bytes());
                let iv = aes_ecb_encrypt_block(enc, &b);
                if encrypt {
                    aes_cbc_encrypt(enc, &iv, data)
                } else {
                    aes_cbc_decrypt(enc, &iv, data)
                }
            }
            Keys::Lrp { enc, enc_ctr, .. } => {
                let mut c = enc_ctr.to_be_bytes();
                let out = if encrypt {
                    enc.encrypt(&mut c, data)
                } else {
                    enc.decrypt(&mut c, data)
                };
                *enc_ctr = u32::from_be_bytes(c);
                out
            }
        }
    }

    /// Truncated MAC over `head || ctr(LE) || TI || rest`.
    fn mac(&self, head: u8, ctr: u16, parts: &[&[u8]]) -> [u8; 8] {
        let mut input = Vec::with_capacity(7 + parts.iter().map(|p| p.len()).sum::<usize>());
        input.push(head);
        input.extend_from_slice(&ctr.to_le_bytes());
        input.extend_from_slice(&self.ti);
        for p in parts {
            input.extend_from_slice(p);
        }
        match &self.keys {
            Keys::Aes { mac, .. } => cmac_t(mac, &input),
            Keys::Lrp { mac, .. } => mac_truncate(&mac.cmac(&input)),
        }
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("mode", &self.mode())
            .field("key_no", &self.key_no)
            .field("ti", &hex::encode_upper(self.ti))
            .field("cmd_ctr", &self.cmd_ctr)
            .field("keys", &"<redacted>")
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Status words
// ---------------------------------------------------------------------------

/// Short English description of a status word (native `91xx` and ISO `9000`/`6xxx`).
pub fn status_message(sw: u16) -> &'static str {
    match sw {
        0x9000 | 0x9100 => "Success",
        0x9190 => "Success (Read_Sig)",
        0x91AF => "Additional frame expected",
        0x910B => "Command not allowed (authentication required)",
        0x910C => "Command format error",
        0x911C => "Illegal command code",
        0x911E => "Integrity error (MAC, CRC or padding mismatch)",
        0x9140 => "No such key",
        0x917E => "Length error",
        0x919D => "Permission denied",
        0x919E => "Parameter error",
        0x91AD => "Authentication delay (too many failed attempts, retry later)",
        0x91AE => "Authentication error (wrong key or missing authentication)",
        0x91BE => "Boundary error (beyond the end of the file)",
        0x91CA => "Command aborted (previous command not completed)",
        0x91EE => "Memory error",
        0x91F0 => "File not found",
        0x6700 => "Wrong length",
        0x6982 => "Security status not satisfied",
        0x6985 => "Conditions of use not satisfied",
        0x6A80 => "Incorrect parameters in the command data",
        0x6A82 => "File or application not found",
        0x6A86 => "Incorrect parameters P1-P2",
        0x6A87 => "Lc inconsistent with P1-P2",
        0x6C00 => "Wrong Le field",
        0x6D00 => "Instruction not supported",
        0x6E00 => "Class not supported",
        sw if sw & 0xFF00 == 0x6C00 => "Wrong Le field (card reports the available length)",
        _ => "Unexpected status word",
    }
}

/// [`AppError::Card`] for a status word, with the message from [`status_message`].
pub fn card_error(sw: u16) -> AppError {
    AppError::card(sw, status_message(sw))
}

/// Ok if the response carries a success status (`9000` or `9100`), otherwise the matching card error.
pub fn check_status(r: &Response) -> AppResult<()> {
    if r.is_ok() {
        Ok(())
    } else {
        Err(card_error(r.sw()))
    }
}

/// Error for a status word that is not the one a protocol step expects.
fn unexpected_status(sw: u16, step: &str) -> AppError {
    if matches!(sw, 0x9000 | 0x9100 | 0x91AF) {
        AppError::protocol(format!("Unexpected status {sw:04X} during {step}"))
    } else {
        card_error(sw)
    }
}

// ---------------------------------------------------------------------------
// Framing (native chaining)
// ---------------------------------------------------------------------------

/// Sends a native command without secure messaging and returns the response data.
///
/// Bodies longer than [`MAX_APDU_DATA`] are split with native command chaining;
/// `91AF` responses are followed with `90 AF 00 00 00` and concatenated. Any
/// final status other than `9100`/`9000` becomes an [`AppError::Card`].
pub fn send_native(t: &mut dyn Transport, cmd: u8, body: &[u8]) -> AppResult<Vec<u8>> {
    transceive(t, cmd, body, MAX_APDU_DATA)
}

/// Native exchange with an explicit maximum frame size (tests use small frames).
/// Read_Sig command code: a real NTAG 424 DNA answers it with `9190` (AN12196
/// table 30), plain and inside a session, and MACs return code `90`.
const CMD_READ_SIG: u8 = 0x3C;
const SW_READ_SIG_OK: u16 = 0x9190;

fn transceive(t: &mut dyn Transport, cmd: u8, body: &[u8], max_frame: usize) -> AppResult<Vec<u8>> {
    transceive_rc(t, cmd, body, max_frame).map(|(data, _)| data)
}

/// [`transceive`] that also returns the return code (SW2) for the response MAC.
fn transceive_rc(
    t: &mut dyn Transport,
    cmd: u8,
    body: &[u8],
    max_frame: usize,
) -> AppResult<(Vec<u8>, u8)> {
    let max_frame = max_frame.clamp(1, MAX_APDU_DATA);
    let frames: Vec<&[u8]> = if body.is_empty() {
        vec![&[][..]]
    } else {
        body.chunks(max_frame).collect()
    };
    let last = frames.len() - 1;

    let mut resp: Option<Response> = None;
    for (i, frame) in frames.iter().enumerate() {
        let ins = if i == 0 { cmd } else { CMD_ADDITIONAL_FRAME };
        let r = t.transmit(&wrap_native(ins, frame))?;
        if i < last {
            // The card must ask for the next frame and must not return data yet.
            if !r.is_more() {
                return Err(unexpected_status(r.sw(), "command chaining"));
            }
            if !r.data.is_empty() {
                return Err(AppError::protocol(
                    "Card returned data before the chained command was complete",
                ));
            }
        } else {
            resp = Some(r);
        }
    }
    let mut r = resp.ok_or_else(|| AppError::protocol("No response from card"))?;

    let mut data = std::mem::take(&mut r.data);
    let mut frames_read = 1;
    while r.is_more() {
        if frames_read >= MAX_RESPONSE_FRAMES {
            return Err(AppError::protocol("Too many response frames from card"));
        }
        r = t.transmit(&wrap_native(CMD_ADDITIONAL_FRAME, &[]))?;
        data.extend_from_slice(&r.data);
        frames_read += 1;
    }
    if !(cmd == CMD_READ_SIG && r.sw() == SW_READ_SIG_OK) {
        check_status(&r)?;
    }
    Ok((data, (r.sw() & 0xFF) as u8))
}

// ---------------------------------------------------------------------------
// Authentication
// ---------------------------------------------------------------------------

/// Runs `AuthenticateEV2First` (AES) or `AuthenticateLRPFirst` (LRP) with
/// `key` in slot `key_no` and returns a new session (`CmdCtr = 0`, fresh TI
/// and session keys). An AES tag answers an LRP request in AES format
/// (datasheet Table 19): the session is then AES.
///
/// The NDEF application must be selected for application keys 0..4; at PICC
/// level the card answers `9140` / `919D`.
pub fn authenticate_first(
    t: &mut dyn Transport,
    key_no: u8,
    key: &Key16,
    mode: CryptoMode,
) -> AppResult<Session> {
    let rnd_a = random_rnd_a();
    auth_first_with_rnd_a(t, key_no, key, mode, &rnd_a)
}

/// [`authenticate_first`] sending `pcd_cap2` (0..6 bytes, as given) as
/// PCDCap2 instead of the mode's default (`LenCap = len`). The session mode
/// follows the tag's answer.
pub fn authenticate_first_with_cap(
    t: &mut dyn Transport,
    key_no: u8,
    key: &Key16,
    mode: CryptoMode,
    pcd_cap2: &[u8],
) -> AppResult<Session> {
    if pcd_cap2.len() > 6 {
        return Err(AppError::input("PCDCap2 is at most 6 bytes"));
    }
    let rnd_a = random_rnd_a();
    auth_first_inner(t, key_no, key, mode, &rnd_a, Some(pcd_cap2))
}

/// `AuthenticateEV2First` with a caller-supplied RndA, so tests can replay the
/// AN12196 traces deterministically.
#[cfg(test)]
pub(crate) fn authenticate_ev2_first_with_rnd_a(
    t: &mut dyn Transport,
    key_no: u8,
    key: &Key16,
    rnd_a: &[u8; 16],
) -> AppResult<Session> {
    auth_first_with_rnd_a(t, key_no, key, CryptoMode::Aes, rnd_a)
}

/// Runs `AuthenticateEV2NonFirst` or `AuthenticateLRPNonFirst` (the session's
/// mode) inside an existing session: on success the session keys and key
/// number are replaced, TI and `CmdCtr` are kept (LRP: EncCtr restarts at 0).
///
/// On error the PICC is no longer authenticated and the session must be dropped.
pub fn authenticate_non_first(
    t: &mut dyn Transport,
    session: &mut Session,
    key_no: u8,
    key: &Key16,
) -> AppResult<()> {
    let rnd_a = random_rnd_a();
    auth_non_first_with_rnd_a(t, session, key_no, key, &rnd_a)
}

/// Non-first authentication with a caller-supplied RndA (tests only).
#[cfg(test)]
pub(crate) fn authenticate_ev2_non_first_with_rnd_a(
    t: &mut dyn Transport,
    session: &mut Session,
    key_no: u8,
    key: &Key16,
    rnd_a: &[u8; 16],
) -> AppResult<()> {
    auth_non_first_with_rnd_a(t, session, key_no, key, rnd_a)
}

fn random_rnd_a() -> Zeroizing<[u8; 16]> {
    let mut rnd_a = Zeroizing::new([0u8; 16]);
    rand::fill(&mut rnd_a[..]);
    rnd_a
}

fn check_key_no(key_no: u8) -> AppResult<()> {
    if key_no > 4 {
        return Err(AppError::input(format!(
            "Key number must be 0..4, got {key_no}"
        )));
    }
    Ok(())
}

/// `AuthMode` byte that starts an LRP part-1 answer.
const AUTH_MODE_LRP: u8 = 0x01;

pub(crate) fn auth_first_with_rnd_a(
    t: &mut dyn Transport,
    key_no: u8,
    key: &Key16,
    mode: CryptoMode,
    rnd_a: &[u8; 16],
) -> AppResult<Session> {
    auth_first_inner(t, key_no, key, mode, rnd_a, None)
}

fn auth_first_inner(
    t: &mut dyn Transport,
    key_no: u8,
    key: &Key16,
    mode: CryptoMode,
    rnd_a: &[u8; 16],
    pcd_cap2: Option<&[u8]>,
) -> AppResult<Session> {
    check_key_no(key_no)?;
    // KeyNo || LenCap [|| PCDCap2]: PCDCap2.1 = 02h asks for LRP.
    let data: Vec<u8> = match (pcd_cap2, mode) {
        (Some(cap), _) => [&[key_no, cap.len() as u8][..], cap].concat(),
        (None, CryptoMode::Aes) => vec![key_no, 0x00],
        (None, CryptoMode::Lrp) => vec![key_no, 0x06, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00],
    };
    let r = auth_part1(t, CMD_AUTH_EV2_FIRST, &data, mode)?;
    if r.len() == 17 && r[0] == AUTH_MODE_LRP {
        let rnd_b: [u8; 16] = r[1..].try_into().expect("16 bytes");
        let (mac, enc) = lrp_session_keys(key, rnd_a, &rnd_b);
        let resp = lrp_part2(t, &mac, rnd_a, &rnd_b, 32)?;
        let (enc_data, picc_resp) = resp.split_at(16);
        let mut msg = Zeroizing::new(Vec::with_capacity(48));
        msg.extend_from_slice(&rnd_b);
        msg.extend_from_slice(rnd_a);
        msg.extend_from_slice(enc_data);
        if !ct_eq(picc_resp, &mac.cmac(&msg)) {
            return Err(AppError::protocol(
                "Authentication failed: the card's response MAC does not match",
            ));
        }
        // TI || PDCap2 || PCDCap2, encrypted with EncCtr 0.
        let mut ctr = [0u8; 4];
        let plain = Zeroizing::new(enc.decrypt(&mut ctr, enc_data));
        let mut ti = [0u8; 4];
        ti.copy_from_slice(&plain[..4]);
        return Ok(Session {
            keys: Keys::Lrp {
                enc: Box::new(enc),
                mac: Box::new(mac),
                enc_ctr: 1,
            },
            ti,
            cmd_ctr: 0,
            key_no,
        });
    }
    let rnd_b = aes_rnd_b(&r, key)?;
    let plain = auth_part2(t, key, rnd_a, &rnd_b, 32)?;
    // TI || RndA' || PDcap2 || PCDcap2
    verify_rnd_a(&plain[4..20], rnd_a)?;
    let mut ti = [0u8; 4];
    ti.copy_from_slice(&plain[..4]);
    let (enc, mac) = derive_session_keys(key, rnd_a, &rnd_b);
    Ok(Session {
        keys: Keys::Aes { enc, mac },
        ti,
        cmd_ctr: 0,
        key_no,
    })
}

fn auth_non_first_with_rnd_a(
    t: &mut dyn Transport,
    session: &mut Session,
    key_no: u8,
    key: &Key16,
    rnd_a: &[u8; 16],
) -> AppResult<()> {
    check_key_no(key_no)?;
    let mode = session.mode();
    let r = auth_part1(t, CMD_AUTH_EV2_NON_FIRST, &[key_no], mode)?;
    if mode == CryptoMode::Lrp {
        if r.len() != 17 || r[0] != AUTH_MODE_LRP {
            return Err(AppError::protocol(
                "Authentication part 1: expected an LRP answer",
            ));
        }
        let rnd_b: [u8; 16] = r[1..].try_into().expect("16 bytes");
        let (mac, enc) = lrp_session_keys(key, rnd_a, &rnd_b);
        let resp = lrp_part2(t, &mac, rnd_a, &rnd_b, 16)?;
        let mut msg = Zeroizing::new(Vec::with_capacity(32));
        msg.extend_from_slice(&rnd_b);
        msg.extend_from_slice(rnd_a);
        if !ct_eq(&resp, &mac.cmac(&msg)) {
            return Err(AppError::protocol(
                "Authentication failed: the card's response MAC does not match",
            ));
        }
        session.keys = Keys::Lrp {
            enc: Box::new(enc),
            mac: Box::new(mac),
            enc_ctr: 0,
        };
    } else {
        let rnd_b = aes_rnd_b(&r, key)?;
        let plain = auth_part2(t, key, rnd_a, &rnd_b, 16)?;
        verify_rnd_a(&plain[..16], rnd_a)?;
        let (enc, mac) = derive_session_keys(key, rnd_a, &rnd_b);
        session.keys = Keys::Aes { enc, mac };
    }
    session.key_no = key_no;
    Ok(())
}

/// Part 1: sends the auth command, returns the answer data (`91AF` expected).
fn auth_part1(
    t: &mut dyn Transport,
    cmd: u8,
    data: &[u8],
    mode: CryptoMode,
) -> AppResult<Zeroizing<Vec<u8>>> {
    let r = t.transmit(&wrap_native(cmd, data))?;
    if !r.is_more() {
        let e = unexpected_status(r.sw(), "authentication");
        return Err(if mode == CryptoMode::Aes {
            lrp_hint(e)
        } else {
            e
        });
    }
    Ok(Zeroizing::new(r.data))
}

/// AES part-1 answer: `E(K, RndB)`, decrypted.
fn aes_rnd_b(r: &[u8], key: &Key16) -> AppResult<Zeroizing<[u8; 16]>> {
    if r.len() != 16 {
        return Err(AppError::protocol(format!(
            "Authentication part 1: expected 16 bytes, got {}",
            r.len()
        )));
    }
    let mut rnd_b = Zeroizing::new([0u8; 16]);
    rnd_b.copy_from_slice(&aes_cbc_decrypt(key, &ZERO_IV, r));
    Ok(rnd_b)
}

/// Status word of a tag in LRP mode that receives an AES authentication
/// request (datasheet Table 19: PERMISSION_DENIED).
pub const SW_LRP_EXPECTED: u16 = 0x919D;

/// Adds a hint to the part-1 PERMISSION_DENIED answer to an AES request:
/// a tag in LRP mode gives it (datasheet Table 19).
fn lrp_hint(e: AppError) -> AppError {
    match e {
        AppError::Card { sw, message } if sw == SW_LRP_EXPECTED => AppError::Card {
            sw,
            message: format!("{message}. The tag may be in LRP mode"),
        },
        other => other,
    }
}

/// Part 2: sends `E(K, RndA || RndB')`, returns the decrypted card answer.
fn auth_part2(
    t: &mut dyn Transport,
    key: &Key16,
    rnd_a: &[u8; 16],
    rnd_b: &[u8; 16],
    expected_len: usize,
) -> AppResult<Zeroizing<Vec<u8>>> {
    let mut token = Zeroizing::new(Vec::with_capacity(32));
    token.extend_from_slice(rnd_a);
    token.extend_from_slice(&rotl1(rnd_b));
    let enc = aes_cbc_encrypt(key, &ZERO_IV, &token);
    let r = t.transmit(&wrap_native(CMD_ADDITIONAL_FRAME, &enc))?;
    let data = part2_answer(&r, expected_len)?;
    Ok(Zeroizing::new(aes_cbc_decrypt(key, &ZERO_IV, &data)))
}

/// LRP part 2: sends `RndA || MACLRP(SesAuthMACKey, RndA || RndB)`, returns the answer.
fn lrp_part2(
    t: &mut dyn Transport,
    mac: &LrpKey,
    rnd_a: &[u8; 16],
    rnd_b: &[u8; 16],
    expected_len: usize,
) -> AppResult<Zeroizing<Vec<u8>>> {
    let mut msg = Zeroizing::new(Vec::with_capacity(32));
    msg.extend_from_slice(rnd_a);
    msg.extend_from_slice(rnd_b);
    let mut body = Zeroizing::new(Vec::with_capacity(32));
    body.extend_from_slice(rnd_a);
    body.extend_from_slice(&mac.cmac(&msg));
    let r = t.transmit(&wrap_native(CMD_ADDITIONAL_FRAME, &body))?;
    part2_answer(&r, expected_len)
}

fn part2_answer(r: &Response, expected_len: usize) -> AppResult<Zeroizing<Vec<u8>>> {
    if !r.is_ok() {
        return Err(unexpected_status(r.sw(), "authentication"));
    }
    if r.data.len() != expected_len {
        return Err(AppError::protocol(format!(
            "Authentication part 2: expected {expected_len} bytes, got {}",
            r.data.len()
        )));
    }
    Ok(Zeroizing::new(r.data.clone()))
}

fn verify_rnd_a(received_rot: &[u8], rnd_a: &[u8; 16]) -> AppResult<()> {
    if !ct_eq(received_rot, &rotl1(rnd_a)) {
        return Err(AppError::protocol(
            "Authentication failed: the card's RndA' does not match",
        ));
    }
    Ok(())
}

/// The 26-byte context shared by AES and LRP session vectors:
/// `RndA[0..2] || (RndA[2..8] ⊕ RndB[0..6]) || RndB[6..16] || RndA[8..16]`.
fn sv_context(sv: &mut [u8], rnd_a: &[u8; 16], rnd_b: &[u8; 16]) {
    sv[0..2].copy_from_slice(&rnd_a[0..2]);
    for i in 0..6 {
        sv[2 + i] = rnd_a[2 + i] ^ rnd_b[i];
    }
    sv[8..18].copy_from_slice(&rnd_b[6..16]);
    sv[18..26].copy_from_slice(&rnd_a[8..16]);
}

/// `KSesAuthENC = CMAC(K, SV1)`, `KSesAuthMAC = CMAC(K, SV2)` with
/// `SVx = prefix || 00 01 00 80 || context`.
fn derive_session_keys(
    key: &Key16,
    rnd_a: &[u8; 16],
    rnd_b: &[u8; 16],
) -> (Zeroizing<Key16>, Zeroizing<Key16>) {
    let mut sv = Zeroizing::new([0u8; 32]);
    sv[2..6].copy_from_slice(&[0x00, 0x01, 0x00, 0x80]);
    sv_context(&mut sv[6..], rnd_a, rnd_b);

    sv[0] = 0xA5;
    sv[1] = 0x5A;
    let enc = Zeroizing::new(cmac(key, &sv[..]));
    sv[0] = 0x5A;
    sv[1] = 0xA5;
    let mac = Zeroizing::new(cmac(key, &sv[..]));
    (enc, mac)
}

/// LRP session keys (§9.2.7): `SV = 00 01 00 80 || context || 96 69`,
/// `SesAuthMasterKey = MACLRP(K, SV)`, then (MAC, ENC) = updated keys 0 and 1.
fn lrp_session_keys(key: &Key16, rnd_a: &[u8; 16], rnd_b: &[u8; 16]) -> (LrpKey, LrpKey) {
    let mut sv = Zeroizing::new([0u8; 32]);
    sv[0..4].copy_from_slice(&[0x00, 0x01, 0x00, 0x80]);
    sv_context(&mut sv[4..30], rnd_a, rnd_b);
    sv[30] = 0x96;
    sv[31] = 0x69;
    let master = Zeroizing::new(LrpKey::new(key, 0).cmac(&sv[..]));
    LrpKey::pair(&master)
}

/// Constant-time equality for MAC / challenge comparison.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// ---------------------------------------------------------------------------
// Secure messaging
// ---------------------------------------------------------------------------

/// Sends a command in `Plain` mode inside a session (the counter advances) and
/// returns the response data.
pub fn command_plain(
    t: &mut dyn Transport,
    session: &mut Session,
    cmd: u8,
    header: &[u8],
    data: &[u8],
) -> AppResult<Vec<u8>> {
    secure_command(t, session, CommMode::Plain, cmd, header, data, true)
}

/// Sends a command in `MAC` mode and returns the response data with its MAC
/// verified and stripped. A wrong response MAC is an error.
pub fn command_mac(
    t: &mut dyn Transport,
    session: &mut Session,
    cmd: u8,
    header: &[u8],
    data: &[u8],
) -> AppResult<Vec<u8>> {
    secure_command(t, session, CommMode::Mac, cmd, header, data, true)
}

/// Sends a command in `Full` mode: `data` is padded (always) and encrypted, the
/// header stays plain; the response MAC is verified and the response data is
/// decrypted and unpadded.
pub fn command_full(
    t: &mut dyn Transport,
    session: &mut Session,
    cmd: u8,
    header: &[u8],
    data: &[u8],
) -> AppResult<Vec<u8>> {
    secure_command(t, session, CommMode::Full, cmd, header, data, true)
}

/// `Full` mode command whose successful response carries no MAC because it
/// ends the session (`ChangeKey` of the authenticated key). Response data, if
/// any, is ignored.
pub fn command_full_session_ending(
    t: &mut dyn Transport,
    session: &mut Session,
    cmd: u8,
    header: &[u8],
    data: &[u8],
) -> AppResult<()> {
    secure_command(t, session, CommMode::Full, cmd, header, data, false).map(|_| ())
}

/// Sends a command in `mode`, with or without a session.
///
/// Without a session only [`CommMode::Plain`] is possible; `Mac`/`Full` give an
/// [`AppError::Input`] before anything is sent.
pub fn command(
    t: &mut dyn Transport,
    session: Option<&mut Session>,
    mode: CommMode,
    cmd: u8,
    header: &[u8],
    data: &[u8],
) -> AppResult<Vec<u8>> {
    match (session, mode) {
        (Some(s), mode) => secure_command(t, s, mode, cmd, header, data, true),
        (None, CommMode::Plain) => {
            let mut body = Vec::with_capacity(header.len() + data.len());
            body.extend_from_slice(header);
            body.extend_from_slice(data);
            send_native(t, cmd, &body)
        }
        (None, _) => Err(AppError::input(
            "This communication mode requires an authenticated session",
        )),
    }
}

fn secure_command(
    t: &mut dyn Transport,
    s: &mut Session,
    mode: CommMode,
    cmd: u8,
    header: &[u8],
    data: &[u8],
    response_mac: bool,
) -> AppResult<Vec<u8>> {
    secure_command_framed(t, s, mode, cmd, header, data, response_mac, MAX_APDU_DATA)
}

#[allow(clippy::too_many_arguments)]
fn secure_command_framed(
    t: &mut dyn Transport,
    s: &mut Session,
    mode: CommMode,
    cmd: u8,
    header: &[u8],
    data: &[u8],
    response_mac: bool,
    max_frame: usize,
) -> AppResult<Vec<u8>> {
    let ctr = s.cmd_ctr;
    let next = ctr
        .checked_add(1)
        .ok_or_else(|| AppError::protocol("Command counter exhausted: authenticate again"))?;

    if mode == CommMode::Plain {
        let mut body = Vec::with_capacity(header.len() + data.len());
        body.extend_from_slice(header);
        body.extend_from_slice(data);
        let resp = transceive(t, cmd, &body, max_frame)?;
        s.cmd_ctr = next;
        return Ok(resp);
    }

    // Command: [E(KSesAuthENC, IVc, pad(data))] and MAC over Cmd || CmdCtr || TI || header || payload.
    let payload: Zeroizing<Vec<u8>> = if mode == CommMode::Full && !data.is_empty() {
        let padded = Zeroizing::new(pad_m2(data));
        Zeroizing::new(s.crypt([0xA5, 0x5A], ctr, &padded, true))
    } else {
        Zeroizing::new(data.to_vec())
    };
    let mac = s.mac(cmd, ctr, &[header, &payload]);
    let mut body = Zeroizing::new(Vec::with_capacity(header.len() + payload.len() + MAC_LEN));
    body.extend_from_slice(header);
    body.extend_from_slice(&payload);
    body.extend_from_slice(&mac);

    let (resp, rc) = transceive_rc(t, cmd, &body, max_frame)?;
    // The PICC has validated the command and incremented its counter.
    s.cmd_ctr = next;

    if !response_mac {
        return Ok(Vec::new());
    }

    // Response: [RespData] || MACt(RC || CmdCtr+1 || TI || RespData). RC is 00 on
    // success (90 for Read_Sig).
    if resp.len() < MAC_LEN {
        return Err(AppError::protocol("Response MAC missing"));
    }
    let (resp_data, resp_mac) = resp.split_at(resp.len() - MAC_LEN);
    let expected = s.mac(rc, next, &[resp_data]);
    if !ct_eq(resp_mac, &expected) {
        return Err(AppError::protocol(
            "Response MAC verification failed: session dropped",
        ));
    }

    if mode == CommMode::Mac || resp_data.is_empty() {
        return Ok(resp_data.to_vec());
    }
    if resp_data.len() % 16 != 0 {
        return Err(AppError::protocol(
            "Encrypted response is not block aligned",
        ));
    }
    let plain = Zeroizing::new(s.crypt([0x5A, 0xA5], next, resp_data, false));
    unpad_m2(&plain).ok_or_else(|| AppError::protocol("Invalid padding in decrypted response"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntag::apdu::MockTransport;

    fn h(s: &str) -> Vec<u8> {
        hex::decode(s.replace(' ', "")).unwrap()
    }
    fn k(s: &str) -> Key16 {
        h(s).try_into().unwrap()
    }
    fn a16(s: &str) -> [u8; 16] {
        k(s)
    }
    fn done(m: &MockTransport) {
        assert!(m.script.is_empty(), "not all scripted APDUs were sent");
    }

    // AN12196 Table 14: AuthenticateEV2First with key 0x00.
    #[test]
    fn auth_first_an12196_key0() {
        let mut m = MockTransport::new(&[
            ("9071000002000000", "A04C124213C186F22399D33AC2A3021591AF"),
            (
                "90AF00002035C3E05A752E0144BAC0DE51C1F22C56B34408A23D8AEA266CAB947EA8E0118D00",
                "3FA64DB5446D1F34CD6EA311167F5E4985B89690C04A05F17FA7AB2F081206639100",
            ),
        ]);
        let s = authenticate_ev2_first_with_rnd_a(
            &mut m,
            0,
            &[0u8; 16],
            &a16("13C5DB8A5930439FC3DEF9A4C675360F"),
        )
        .unwrap();
        done(&m);
        assert_eq!(s.ti(), [0x9D, 0x00, 0xC4, 0xDF]);
        assert_eq!(s.cmd_ctr(), 0);
        assert_eq!(s.key_no(), 0);
        assert_eq!(s.enc_key(), &k("1309C877509E5A215007FF0ED19CA564"));
        assert_eq!(s.mac_key(), &k("4C6626F5E72EA694202139295C7A7FC7"));
    }

    // AN12321 §4 Table 2: AuthenticateLRPFirst, all-zero key. The APDU
    // carries KeyNo 00 (the table's text says 03); the key value is the same.
    #[test]
    fn auth_lrp_first_an12321() {
        let mut m = MockTransport::new(&[
            (
                "9071000008000602000000000000",
                "0156109A31977C855319CD4618C9D2AED291AF",
            ),
            (
                "90AF00002074D7DF6A2CEC0B72B412DE0D2B1117E6189B59DCEDC31A3D3F38EF8D4810B3B400",
                "F4FC209D9D60623588B299FA5D6B2D710125F8547D9FB8D572C90D2C2A14E2359100",
            ),
        ]);
        let s = auth_first_with_rnd_a(
            &mut m,
            0,
            &[0u8; 16],
            CryptoMode::Lrp,
            &a16("74D7DF6A2CEC0B72B412DE0D2B1117E6"),
        )
        .unwrap();
        done(&m);
        assert_eq!(s.mode(), CryptoMode::Lrp);
        assert_eq!(s.ti(), [0x58, 0xEE, 0x94, 0x24]);
        assert_eq!(s.cmd_ctr(), 0);
    }

    // AN12196 Table 23: AuthenticateEV2NonFirst with key 0x00 keeps TI and CmdCtr.
    #[test]
    fn auth_non_first_an12196() {
        let mut s = Session::from_parts(
            k("7A93D6571E4B180FCA6AC90C9A7488D4"),
            k("FC4AF159B62E549B5812394CAB1918CC"),
            [0x76, 0x14, 0x28, 0x1A],
            1,
            3,
        );
        let mut m = MockTransport::new(&[
            ("90770000010000", "A6A2B3C572D06C097BB8DB70463E22DC91AF"),
            (
                "90AF000020BE7D45753F2CAB85F34BC60CE58B940763FE969658A532DF6D95EA2773F6E99100",
                "B888349C24B315EAB5B589E279C8263E9100",
            ),
        ]);
        authenticate_ev2_non_first_with_rnd_a(
            &mut m,
            &mut s,
            0,
            &[0u8; 16],
            &a16("60BE759EDA560250AC57CDDC11743CF6"),
        )
        .unwrap();
        done(&m);
        assert_eq!(s.ti(), [0x76, 0x14, 0x28, 0x1A]);
        assert_eq!(s.cmd_ctr(), 1);
        assert_eq!(s.key_no(), 0);
        assert_eq!(s.enc_key(), &k("4CF3CB41A22583A61E89B158D252FC53"));
        assert_eq!(s.mac_key(), &k("5529860B2FC5FB6154B7F28361D30BF9"));
    }

    // AN12196 Table 28: GetCardUID in CommMode.Full (no command data, encrypted response).
    fn uid_session() -> Session {
        Session::from_parts(
            k("2B4D963C014DC36F24F69A50A394F875"),
            k("379D32130CE61705DD5FD8C36B95D764"),
            [0xDF, 0x05, 0x55, 0x22],
            0,
            0,
        )
    }

    #[test]
    fn wrong_response_mac_is_rejected() {
        let mut s = uid_session();
        // Last MAC byte flipped (B7 -> B6).
        let mut m = MockTransport::new(&[(
            "90510000088E2C155ADDA99BE300",
            "70756055688505B52A5E26E59E329CD6595F672298EA41B69100",
        )]);
        let err = command_full(&mut m, &mut s, 0x51, &[], &[]).unwrap_err();
        assert!(matches!(err, AppError::Protocol(_)), "{err:?}");
        assert!(err.to_string().contains("MAC"));

        // Missing MAC entirely.
        let mut s = uid_session();
        let mut m = MockTransport::new(&[("90510000088E2C155ADDA99BE300", "9100")]);
        assert!(command_full(&mut m, &mut s, 0x51, &[], &[]).is_err());
    }

    // AN12196 Table 27: SetConfiguration (option 00, enable Random ID) in CommMode.Full.
    #[test]
    fn full_mode_set_configuration_an12196() {
        let mut s = Session::from_parts(
            k("7951A705F47F3C29B596454DC1490383"),
            k("FE4EDBF46536557E304682F33E63A84F"),
            [0xD7, 0x79, 0xB1, 0xD0],
            0,
            0,
        );
        let mut m = MockTransport::new(&[(
            "905C000019008EA0138A7AF6FC8E99DF2A3A305602C43A7A3C9228C3134A00",
            "86044208CAD1676A9100",
        )]);
        let resp = command_full(&mut m, &mut s, 0x5C, &[0x00], &[0x02]).unwrap();
        done(&m);
        assert!(resp.is_empty());
        assert_eq!(s.cmd_ctr(), 1);
    }

    // A real NTAG 424 DNA answers Read_Sig with 9190 (AN12196 table 30), plain
    // and in a session, where the response MAC covers return code 90.
    #[test]
    fn read_sig_status_9190_plain_and_in_session() {
        let sig = [0xAB; 56];
        let mut m =
            MockTransport::new(&[("903C0000010000", &format!("{}9190", hex::encode_upper(sig)))]);
        assert_eq!(
            command(&mut m, None, CommMode::Plain, 0x3C, &[0x00], &[]).unwrap(),
            sig
        );
        done(&m);

        let parts = || {
            Session::from_parts(
                k("1309C877509E5A215007FF0ED19CA564"),
                k("4C6626F5E72EA694202139295C7A7FC7"),
                [0x9D, 0x00, 0xC4, 0xDF],
                0,
                0,
            )
        };
        let mut card = parts();
        let cmd_mac = card.mac(0x3C, 0, &[&[0x00]]);
        let enc = card.crypt([0x5A, 0xA5], 1, &pad_m2(&sig), true);
        let resp_mac = card.mac(0x90, 1, &[&enc]);
        let mut m = MockTransport::new(&[(
            &format!("903C000009{}{}00", "00", hex::encode_upper(cmd_mac)),
            &format!(
                "{}{}9190",
                hex::encode_upper(&enc),
                hex::encode_upper(resp_mac)
            ),
        )]);
        let mut s = parts();
        assert_eq!(
            command(&mut m, Some(&mut s), CommMode::Full, 0x3C, &[0x00], &[]).unwrap(),
            sig
        );
        assert_eq!(s.cmd_ctr(), 1);
        done(&m);
    }
}
