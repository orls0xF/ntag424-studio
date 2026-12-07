//! EV2 authentication and AES secure messaging for NTAG 424 DNA.
//!
//! This module implements:
//!
//! * `AuthenticateEV2First` (`71`) and `AuthenticateEV2NonFirst` (`77`) with
//!   session key derivation (datasheet NT4H2421Gx §9.1.7, AN12196 §5.6).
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
    Key16, ZERO_IV, aes_cbc_decrypt, aes_cbc_encrypt, aes_ecb_encrypt_block, cmac, cmac_t, pad_m2,
    rotl1, unpad_m2,
};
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
pub use super::model::CommMode;

/// An active EV2 secure-messaging session (AES mode).
///
/// The session keys are held in [`Zeroizing`] buffers and wiped on drop. The
/// [`fmt::Debug`] implementation never prints them.
pub struct Session {
    enc_key: Zeroizing<Key16>,
    mac_key: Zeroizing<Key16>,
    ti: [u8; 4],
    cmd_ctr: u16,
    key_no: u8,
}

impl Session {
    /// Key number used by the most recent successful authentication.
    pub fn key_no(&self) -> u8 {
        self.key_no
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
            enc_key: Zeroizing::new(enc_key),
            mac_key: Zeroizing::new(mac_key),
            ti,
            cmd_ctr,
            key_no,
        }
    }

    /// Session encryption key (test assertions only).
    #[cfg(test)]
    pub(crate) fn enc_key(&self) -> &Key16 {
        &self.enc_key
    }

    /// Session MAC key (test assertions only).
    #[cfg(test)]
    pub(crate) fn mac_key(&self) -> &Key16 {
        &self.mac_key
    }

    /// `E(KSesAuthENC, prefix || TI || ctr(LE) || 00×8)`: the command (`A5 5A`)
    /// or response (`5A A5`) IV for `Full` mode.
    fn iv(&self, prefix: [u8; 2], ctr: u16) -> [u8; 16] {
        let mut b = [0u8; 16];
        b[..2].copy_from_slice(&prefix);
        b[2..6].copy_from_slice(&self.ti);
        b[6..8].copy_from_slice(&ctr.to_le_bytes());
        aes_ecb_encrypt_block(&self.enc_key, &b)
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
        cmac_t(&self.mac_key, &input)
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("key_no", &self.key_no)
            .field("ti", &hex::encode_upper(self.ti))
            .field("cmd_ctr", &self.cmd_ctr)
            .field("enc_key", &"<redacted>")
            .field("mac_key", &"<redacted>")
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
fn transceive(t: &mut dyn Transport, cmd: u8, body: &[u8], max_frame: usize) -> AppResult<Vec<u8>> {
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
    check_status(&r)?;
    Ok(data)
}

// ---------------------------------------------------------------------------
// Authentication
// ---------------------------------------------------------------------------

/// Runs `AuthenticateEV2First` with `key` in slot `key_no` and returns a new
/// session (`CmdCtr = 0`, fresh TI and session keys).
///
/// The NDEF application must be selected for application keys 0..4; at PICC
/// level the card answers `9140` / `919D`.
pub fn authenticate_ev2_first(
    t: &mut dyn Transport,
    key_no: u8,
    key: &Key16,
) -> AppResult<Session> {
    let rnd_a = random_rnd_a();
    auth_first_with_rnd_a(t, key_no, key, &rnd_a)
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
    auth_first_with_rnd_a(t, key_no, key, rnd_a)
}

/// Runs `AuthenticateEV2NonFirst` inside an existing session: on success the
/// session keys and key number are replaced, TI and `CmdCtr` are kept.
///
/// On error the PICC is no longer authenticated and the session must be dropped.
pub fn authenticate_ev2_non_first(
    t: &mut dyn Transport,
    session: &mut Session,
    key_no: u8,
    key: &Key16,
) -> AppResult<()> {
    let rnd_a = random_rnd_a();
    auth_non_first_with_rnd_a(t, session, key_no, key, &rnd_a)
}

/// `AuthenticateEV2NonFirst` with a caller-supplied RndA (tests only).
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

fn auth_first_with_rnd_a(
    t: &mut dyn Transport,
    key_no: u8,
    key: &Key16,
    rnd_a: &[u8; 16],
) -> AppResult<Session> {
    check_key_no(key_no)?;
    let rnd_b = auth_part1(t, CMD_AUTH_EV2_FIRST, &[key_no, 0x00], key)?;
    let plain = auth_part2(t, key, rnd_a, &rnd_b, 32)?;
    // TI || RndA' || PDcap2 || PCDcap2
    verify_rnd_a(&plain[4..20], rnd_a)?;
    let mut ti = [0u8; 4];
    ti.copy_from_slice(&plain[..4]);
    let (enc_key, mac_key) = derive_session_keys(key, rnd_a, &rnd_b);
    Ok(Session {
        enc_key,
        mac_key,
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
    let rnd_b = auth_part1(t, CMD_AUTH_EV2_NON_FIRST, &[key_no], key)?;
    let plain = auth_part2(t, key, rnd_a, &rnd_b, 16)?;
    verify_rnd_a(&plain[..16], rnd_a)?;
    let (enc_key, mac_key) = derive_session_keys(key, rnd_a, &rnd_b);
    session.enc_key = enc_key;
    session.mac_key = mac_key;
    session.key_no = key_no;
    Ok(())
}

/// Part 1: sends the auth command, returns the decrypted RndB.
fn auth_part1(
    t: &mut dyn Transport,
    cmd: u8,
    data: &[u8],
    key: &Key16,
) -> AppResult<Zeroizing<[u8; 16]>> {
    let r = t.transmit(&wrap_native(cmd, data))?;
    if !r.is_more() {
        return Err(lrp_hint(unexpected_status(r.sw(), "authentication")));
    }
    // A 17-byte answer starting with AuthMode 01h only comes back when the PCD
    // asks for LRP (PCDCap2.1 = 02h), which this app never does: an LRP tag
    // rejects the AES request instead (see `lrp_hint`).
    if r.data.len() != 16 {
        return Err(AppError::protocol(format!(
            "Authentication part 1: expected 16 bytes, got {}",
            r.data.len()
        )));
    }
    let mut rnd_b = Zeroizing::new([0u8; 16]);
    rnd_b.copy_from_slice(&aes_cbc_decrypt(key, &ZERO_IV, &r.data));
    Ok(rnd_b)
}

/// Adds a hint to a part-1 card error that may come from a tag switched to
/// LRP mode. Such a tag rejects AES authentication requests (datasheet §9:
/// PERMISSION_DENIED when PDCap2.1 bit 1 is set) and the status alone does
/// not say why. Wrong-key, delay and missing-key statuses are left alone.
fn lrp_hint(e: AppError) -> AppError {
    match e {
        AppError::Card { sw, message } if !matches!(sw, 0x91AE | 0x91AD | 0x9140) => {
            AppError::Card {
                sw,
                message: format!(
                    "{message}. If LRP mode was enabled on this tag, it refuses AES authentication: this app supports AES secure messaging only"
                ),
            }
        }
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
    if !r.is_ok() {
        return Err(unexpected_status(r.sw(), "authentication"));
    }
    if r.data.len() != expected_len {
        return Err(AppError::protocol(format!(
            "Authentication part 2: expected {expected_len} bytes, got {}",
            r.data.len()
        )));
    }
    Ok(Zeroizing::new(aes_cbc_decrypt(key, &ZERO_IV, &r.data)))
}

fn verify_rnd_a(received_rot: &[u8], rnd_a: &[u8; 16]) -> AppResult<()> {
    if !ct_eq(received_rot, &rotl1(rnd_a)) {
        return Err(AppError::protocol(
            "Authentication failed: the card's RndA' does not match",
        ));
    }
    Ok(())
}

/// `KSesAuthENC = CMAC(K, SV1)`, `KSesAuthMAC = CMAC(K, SV2)` with
/// `SVx = prefix || 00 01 00 80 || RndA[0..2] || (RndA[2..8] ⊕ RndB[0..6]) || RndB[6..16] || RndA[8..16]`.
fn derive_session_keys(
    key: &Key16,
    rnd_a: &[u8; 16],
    rnd_b: &[u8; 16],
) -> (Zeroizing<Key16>, Zeroizing<Key16>) {
    let mut sv = Zeroizing::new([0u8; 32]);
    sv[2..6].copy_from_slice(&[0x00, 0x01, 0x00, 0x80]);
    sv[6..8].copy_from_slice(&rnd_a[0..2]);
    for i in 0..6 {
        sv[8 + i] = rnd_a[2 + i] ^ rnd_b[i];
    }
    sv[14..24].copy_from_slice(&rnd_b[6..16]);
    sv[24..32].copy_from_slice(&rnd_a[8..16]);

    sv[0] = 0xA5;
    sv[1] = 0x5A;
    let enc = Zeroizing::new(cmac(key, &sv[..]));
    sv[0] = 0x5A;
    sv[1] = 0xA5;
    let mac = Zeroizing::new(cmac(key, &sv[..]));
    (enc, mac)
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
        Zeroizing::new(aes_cbc_encrypt(
            &s.enc_key,
            &s.iv([0xA5, 0x5A], ctr),
            &padded,
        ))
    } else {
        Zeroizing::new(data.to_vec())
    };
    let mac = s.mac(cmd, ctr, &[header, &payload]);
    let mut body = Zeroizing::new(Vec::with_capacity(header.len() + payload.len() + MAC_LEN));
    body.extend_from_slice(header);
    body.extend_from_slice(&payload);
    body.extend_from_slice(&mac);

    let resp = transceive(t, cmd, &body, max_frame)?;
    // The PICC has validated the command and incremented its counter.
    s.cmd_ctr = next;

    if !response_mac {
        return Ok(Vec::new());
    }

    // Response: [RespData] || MACt(RC || CmdCtr+1 || TI || RespData). RC is 00 on success.
    if resp.len() < MAC_LEN {
        return Err(AppError::protocol("Response MAC missing"));
    }
    let (resp_data, resp_mac) = resp.split_at(resp.len() - MAC_LEN);
    let expected = s.mac(0x00, next, &[resp_data]);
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
    let plain = Zeroizing::new(aes_cbc_decrypt(
        &s.enc_key,
        &s.iv([0x5A, 0xA5], next),
        resp_data,
    ));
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

    // AN12196 Table 19: AuthenticateEV2First with key 0x03.
    #[test]
    fn auth_first_an12196_key3() {
        let mut m = MockTransport::new(&[
            ("9071000002030000", "B875CEB0E66A6C5CD00898DC371F92D191AF"),
            (
                "90AF000020FF0306E47DFBC50087C4D8A78E88E62DE1E8BE457AA477C707E2F0874916A8B100",
                "0CC9A8094A8EEA683ECAAC5C7BF20584206D0608D477110FC6B3D5D3F65C3A6A9100",
            ),
        ]);
        let s = authenticate_ev2_first_with_rnd_a(
            &mut m,
            3,
            &[0u8; 16],
            &a16("B98F4C50CF1C2E084FD150E33992B048"),
        )
        .unwrap();
        done(&m);
        assert_eq!(s.ti(), [0x76, 0x14, 0x28, 0x1A]);
        assert_eq!(s.key_no(), 3);
        assert_eq!(s.enc_key(), &k("7A93D6571E4B180FCA6AC90C9A7488D4"));
        assert_eq!(s.mac_key(), &k("FC4AF159B62E549B5812394CAB1918CC"));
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

    #[test]
    fn auth_wrong_key_is_rejected_by_card() {
        let mut m =
            MockTransport::new(&[("9071000002000000", "A04C124213C186F22399D33AC2A3021591AF")]);
        m.strict = false;
        m.script.push_back((vec![], h("91AE")));
        let err = authenticate_ev2_first_with_rnd_a(&mut m, 0, &[1u8; 16], &[0u8; 16]).unwrap_err();
        assert!(matches!(err, AppError::Card { sw: 0x91AE, .. }), "{err:?}");
    }

    #[test]
    fn auth_rejects_wrong_rnd_a_echo() {
        // Card answers part 2 with a cryptogram that does not contain RndA'.
        let key = [0u8; 16];
        let mut resp = aes_cbc_encrypt(&key, &ZERO_IV, &[0x42u8; 32]);
        resp.extend_from_slice(&[0x91, 0x00]);
        let mut m =
            MockTransport::new(&[("9071000002000000", "A04C124213C186F22399D33AC2A3021591AF")]);
        m.strict = false;
        m.script.push_back((vec![], resp));
        let err = authenticate_ev2_first_with_rnd_a(&mut m, 0, &key, &[7u8; 16]).unwrap_err();
        assert!(matches!(err, AppError::Protocol(_)), "{err:?}");
    }

    #[test]
    fn auth_reports_lrp_and_card_errors() {
        // An LRP tag rejects the AES request (PERMISSION_DENIED): the error says why.
        let mut m = MockTransport::new(&[("9071000002000000", "919D")]);
        let err = authenticate_ev2_first_with_rnd_a(&mut m, 0, &[0u8; 16], &[0u8; 16]).unwrap_err();
        match &err {
            AppError::Card { sw, message } => {
                assert_eq!(*sw, 0x919D);
                assert!(message.contains("LRP"), "{message}");
            }
            other => panic!("unexpected {other:?}"),
        }
        // A wrong key (91AE) gets no LRP hint.
        let mut m = MockTransport::new(&[("9071000002000000", "91AE")]);
        let err = authenticate_ev2_first_with_rnd_a(&mut m, 0, &[0u8; 16], &[0u8; 16]).unwrap_err();
        assert!(!err.to_string().contains("LRP"));
        // A malformed part-1 answer is a protocol error.
        let mut m =
            MockTransport::new(&[("9071000002000000", "0100112233445566778899AABBCCDDEEFF91AF")]);
        let err = authenticate_ev2_first_with_rnd_a(&mut m, 0, &[0u8; 16], &[0u8; 16]).unwrap_err();
        assert!(matches!(err, AppError::Protocol(_)), "{err:?}");

        let mut m = MockTransport::new(&[("9071000002010000", "9140")]);
        let err = authenticate_ev2_first_with_rnd_a(&mut m, 1, &[0u8; 16], &[0u8; 16]).unwrap_err();
        match err {
            AppError::Card { sw, message } => {
                assert_eq!(sw, 0x9140);
                assert_eq!(message, "No such key");
            }
            other => panic!("unexpected {other:?}"),
        }

        let mut m = MockTransport::new(&[]);
        let err = authenticate_ev2_first_with_rnd_a(&mut m, 5, &[0u8; 16], &[0u8; 16]).unwrap_err();
        assert!(matches!(err, AppError::Input(_)));
    }

    // AN12196 Table 7: GetFileSettings in CommMode.MAC.
    #[test]
    fn mac_mode_get_file_settings_an12196() {
        let mut s = Session::from_parts(
            [0u8; 16], // ENC key not given in the note and not used in MAC mode
            k("8248134A386E86EB7FAF54A52E536CB6"),
            [0x7A, 0x21, 0x08, 0x5E],
            0,
            0,
        );
        let mut m = MockTransport::new(&[(
            "90F5000009026597A457C8CD442C00",
            "0040EEEE000100D1FE001F00004400004400002000006A00002A474282E7A479869100",
        )]);
        let data = command_mac(&mut m, &mut s, 0xF5, &[0x02], &[]).unwrap();
        done(&m);
        assert_eq!(
            data,
            h("0040EEEE000100D1FE001F00004400004400002000006A0000")
        );
        assert_eq!(s.cmd_ctr(), 1);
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
    fn full_mode_get_card_uid_an12196() {
        let mut s = uid_session();
        let mut m = MockTransport::new(&[(
            "90510000088E2C155ADDA99BE300",
            "70756055688505B52A5E26E59E329CD6595F672298EA41B79100",
        )]);
        let uid = command_full(&mut m, &mut s, 0x51, &[], &[]).unwrap();
        done(&m);
        assert_eq!(uid, h("04958CAA5C5E80"));
        assert_eq!(s.cmd_ctr(), 1);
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

    #[test]
    fn card_error_inside_secure_messaging() {
        let mut s = uid_session();
        let mut m = MockTransport::new(&[("90510000088E2C155ADDA99BE300", "919D")]);
        match command_full(&mut m, &mut s, 0x51, &[], &[]).unwrap_err() {
            AppError::Card { sw, message } => {
                assert_eq!(sw, 0x919D);
                assert_eq!(message, "Permission denied");
            }
            other => panic!("unexpected {other:?}"),
        }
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

    // AN12196 Table 12: GetVersion, plain, three frames via response chaining.
    #[test]
    fn response_chaining_get_version_an12196() {
        let mut m = MockTransport::new(&[
            ("9060000000", "0404083000110591AF"),
            ("90AF000000", "0404020101110591AF"),
            ("90AF000000", "04968CAA5C5E80CD65935D4021189100"),
        ]);
        let v = send_native(&mut m, 0x60, &[]).unwrap();
        done(&m);
        assert_eq!(
            v,
            h("04040830001105 04040201011105 04968CAA5C5E80CD65935D402118")
        );
    }

    // Synthetic: MAC-mode response split over two frames, MAC over the concatenation.
    #[test]
    fn response_chaining_with_mac() {
        let mut s = uid_session();
        let resp_data = h("00112233445566778899AABBCCDDEEFF0102030405");
        let cmd_mac = s.mac(0x60, 0, &[]);
        let resp_mac = s.mac(0x00, 1, &[&resp_data]);
        let mut c1 = vec![0x90, 0x60, 0x00, 0x00, 0x08];
        c1.extend_from_slice(&cmd_mac);
        c1.push(0x00);
        let mut r1 = resp_data[..10].to_vec();
        r1.extend_from_slice(&[0x91, 0xAF]);
        let mut r2 = resp_data[10..].to_vec();
        r2.extend_from_slice(&resp_mac);
        r2.extend_from_slice(&[0x91, 0x00]);
        let mut m = MockTransport::new(&[]);
        m.script.push_back((c1, r1));
        m.script.push_back((h("90AF000000"), r2));
        let out = command_mac(&mut m, &mut s, 0x60, &[], &[]).unwrap();
        done(&m);
        assert_eq!(out, resp_data);
        assert_eq!(s.cmd_ctr(), 1);
    }

    // Synthetic: a Full-mode command whose body exceeds one short APDU is sent with
    // AF continuation frames; IV, encryption and MAC cover the whole command.
    #[test]
    fn command_chaining_full_mode() {
        let enc = k("1309C877509E5A215007FF0ED19CA564");
        let mac = k("4C6626F5E72EA694202139295C7A7FC7");
        let ti = [0x9D, 0x00, 0xC4, 0xDF];
        let mut s = Session::from_parts(enc, mac, ti, 5, 0);

        let header = h("02000000300100"); // file 2, offset 0, length 0x130
        let data: Vec<u8> = (0..0x130u32).map(|i| i as u8).collect();

        // Independent computation of the expected body.
        let mut ivc_in = [0u8; 16];
        ivc_in[..2].copy_from_slice(&[0xA5, 0x5A]);
        ivc_in[2..6].copy_from_slice(&ti);
        ivc_in[6..8].copy_from_slice(&5u16.to_le_bytes());
        let ivc = aes_ecb_encrypt_block(&enc, &ivc_in);
        let ct = aes_cbc_encrypt(&enc, &ivc, &pad_m2(&data));
        let mut mac_in = vec![0x8D, 0x05, 0x00];
        mac_in.extend_from_slice(&ti);
        mac_in.extend_from_slice(&header);
        mac_in.extend_from_slice(&ct);
        let mut body = header.clone();
        body.extend_from_slice(&ct);
        body.extend_from_slice(&cmac_t(&mac, &mac_in));
        assert!(body.len() > MAX_APDU_DATA);

        let mut rmac_in = vec![0x00, 0x06, 0x00];
        rmac_in.extend_from_slice(&ti);
        let mut last_resp = cmac_t(&mac, &rmac_in).to_vec();
        last_resp.extend_from_slice(&[0x91, 0x00]);

        let mut m = MockTransport::new(&[]);
        m.script
            .push_back((wrap_native(0x8D, &body[..MAX_APDU_DATA]), h("91AF")));
        m.script
            .push_back((wrap_native(0xAF, &body[MAX_APDU_DATA..]), last_resp));
        let out = command_full(&mut m, &mut s, 0x8D, &header, &data).unwrap();
        done(&m);
        assert!(out.is_empty());
        assert_eq!(s.cmd_ctr(), 6);
    }

    // Synthetic: chaining with small frames, and the card refusing mid-chain.
    #[test]
    fn command_chaining_small_frames_and_abort() {
        let body = h("0102030405060708090A");
        let mut m = MockTransport::new(&[
            ("908D0000040102030400", "91AF"),
            ("90AF0000040506070800", "91AF"),
            ("90AF000002090A00", "1122339100"),
        ]);
        assert_eq!(transceive(&mut m, 0x8D, &body, 4).unwrap(), h("112233"));
        done(&m);

        let mut m = MockTransport::new(&[("908D0000040102030400", "917E")]);
        let err = transceive(&mut m, 0x8D, &body, 4).unwrap_err();
        assert!(matches!(err, AppError::Card { sw: 0x917E, .. }));

        let mut m = MockTransport::new(&[("908D0000040102030400", "9100")]);
        assert!(matches!(
            transceive(&mut m, 0x8D, &body, 4).unwrap_err(),
            AppError::Protocol(_)
        ));
    }

    #[test]
    fn plain_under_session_advances_counter() {
        let mut s = uid_session();
        let mut m = MockTransport::new(&[("90F50000010200", "00000000009100")]);
        let out = command(&mut m, Some(&mut s), CommMode::Plain, 0xF5, &[0x02], &[]).unwrap();
        assert_eq!(out, h("0000000000"));
        assert_eq!(s.cmd_ctr(), 1);

        let mut m = MockTransport::new(&[]);
        assert!(matches!(
            command(&mut m, None, CommMode::Full, 0x51, &[], &[]).unwrap_err(),
            AppError::Input(_)
        ));
    }

    #[test]
    fn counter_exhaustion_is_reported() {
        let mut s = uid_session();
        s.cmd_ctr = u16::MAX;
        let mut m = MockTransport::new(&[]);
        assert!(command_mac(&mut m, &mut s, 0xF5, &[0x02], &[]).is_err());
    }

    #[test]
    fn debug_never_prints_keys() {
        let s = Session::from_parts([0xAB; 16], [0xCD; 16], [1, 2, 3, 4], 7, 2);
        let d = format!("{s:?}");
        assert!(d.contains("01020304"));
        assert!(!d.to_uppercase().contains("ABAB"));
        assert!(!d.to_uppercase().contains("CDCD"));
        assert!(d.contains("redacted"));
    }

    #[test]
    fn status_messages() {
        assert_eq!(status_message(0x919D), "Permission denied");
        assert!(status_message(0x91AE).starts_with("Authentication error"));
        assert_eq!(status_message(0x917E), "Length error");
        assert!(status_message(0x911E).starts_with("Integrity error"));
        assert_eq!(status_message(0x9140), "No such key");
        assert!(status_message(0x91AD).starts_with("Authentication delay"));
        assert!(status_message(0x91BE).starts_with("Boundary error"));
        assert_eq!(status_message(0x91F0), "File not found");
        assert_eq!(status_message(0x91EE), "Memory error");
        assert!(status_message(0x91CA).starts_with("Command aborted"));
        assert_eq!(status_message(0x1234), "Unexpected status word");
        let e = card_error(0x91F0);
        assert_eq!(e.to_string(), "File not found (SW 91F0)");
    }
}
