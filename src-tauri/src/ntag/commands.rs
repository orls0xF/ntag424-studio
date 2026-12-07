//! High-level NTAG 424 DNA commands built on [`super::session`].
//!
//! Every function takes the transport and, where secure messaging can apply,
//! the current session. Settings and other structured payloads are passed and
//! returned as raw bytes: encoding and decoding live in `model.rs`.
//!
//! Error contract (same as the session module): an [`AppError::Input`] is
//! always raised before anything is sent and leaves the session usable. Any
//! other error returned by a function that received a session means the PICC
//! is no longer authenticated, so the caller must drop the session.
//!
//! ISO 7816-4 commands (`select_*`, `iso_*`) never use secure messaging.
//! Selecting the application resets the PICC's authentication state, and the
//! datasheet does not say whether ISO commands advance `CmdCtr`, so callers
//! should drop the session after any of them.

use zeroize::Zeroizing;

use super::apdu::Transport;
use super::crypto::{Key16, crc32_nk, xor16};
use super::session::{
    self, CommMode, Session, check_status, command, command_full, command_full_session_ending,
    command_mac, send_native,
};
use crate::error::{AppError, AppResult};

/// ISO DF name (AID) of the NDEF application.
pub const NDEF_AID: [u8; 7] = [0xD2, 0x76, 0x00, 0x00, 0x85, 0x01, 0x01];

/// Native command codes.
pub mod cmd {
    /// `GetVersion`.
    pub const GET_VERSION: u8 = 0x60;
    /// `GetCardUID`.
    pub const GET_CARD_UID: u8 = 0x51;
    /// `GetFileSettings`.
    pub const GET_FILE_SETTINGS: u8 = 0xF5;
    /// `ChangeFileSettings`.
    pub const CHANGE_FILE_SETTINGS: u8 = 0x5F;
    /// `ReadData`.
    pub const READ_DATA: u8 = 0xAD;
    /// `WriteData`.
    pub const WRITE_DATA: u8 = 0x8D;
    /// `GetKeyVersion`.
    pub const GET_KEY_VERSION: u8 = 0x64;
    /// `ChangeKey`.
    pub const CHANGE_KEY: u8 = 0xC4;
    /// `SetConfiguration`.
    pub const SET_CONFIGURATION: u8 = 0x5C;
    /// `GetFileCounters`.
    pub const GET_FILE_COUNTERS: u8 = 0xF6;
    /// `Read_Sig`.
    pub const READ_SIG: u8 = 0x3C;
}

/// Minimum length of the concatenated `GetVersion` answer (7 + 7 + 14 bytes).
pub const VERSION_LEN: usize = 28;
/// Length of the NXP originality signature returned by `Read_Sig`.
pub const SIGNATURE_LEN: usize = 56;
/// Length of the 7-byte UID returned by `GetCardUID`.
pub const UID_LEN: usize = 7;

/// Largest data field of one `WriteData` command, secure messaging included (datasheet Fig. 26).
const MAX_WRITE_FIELD: usize = 248;
/// Largest response of one `ReadData` command, secure messaging included (datasheet Table 78).
const MAX_READ_FIELD: usize = 256;
/// Largest data chunk for ISO READ/UPDATE BINARY (explicit Le/Lc, short APDU).
const MAX_ISO_CHUNK: usize = 255;

/// Effect of a successful [`change_key`] on the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyChangeOutcome {
    /// A different key was changed; the session is still valid.
    SessionKept,
    /// The authenticated key itself (key 0) was changed; the PICC dropped the
    /// session and the caller must discard it.
    SessionEnded,
}

// ---------------------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------------------

fn check_file_no(file_no: u8) -> AppResult<()> {
    if file_no > 0x1F {
        return Err(AppError::input(format!(
            "File number must be 0x00..0x1F, got 0x{file_no:02X}"
        )));
    }
    Ok(())
}

fn check_key_no(key_no: u8) -> AppResult<()> {
    if key_no > 4 {
        return Err(AppError::input(format!(
            "Key number must be 0..4, got {key_no}"
        )));
    }
    Ok(())
}

fn le24(v: usize) -> [u8; 3] {
    [v as u8, (v >> 8) as u8, (v >> 16) as u8]
}

fn check_range(offset: u32, length: usize) -> AppResult<()> {
    let end = offset as usize + length;
    if offset > 0xFF_FFFF || length > 0xFF_FFFF || end > 0xFF_FFFF {
        return Err(AppError::input("Offset and length must fit in 24 bits"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// ISO 7816-4 commands
// ---------------------------------------------------------------------------

/// Selects the NDEF application by DF name: `00 A4 04 00 07 D2760000850101 00`.
///
/// This resets any authentication on the PICC.
pub fn select_ndef_app(t: &mut dyn Transport) -> AppResult<()> {
    let mut apdu = vec![0x00, 0xA4, 0x04, 0x00, NDEF_AID.len() as u8];
    apdu.extend_from_slice(&NDEF_AID);
    apdu.push(0x00);
    check_status(&t.transmit(&apdu)?)
}

/// Selects an elementary file by ISO file identifier (e.g. `E104` for the NDEF
/// file): `00 A4 00 0C 02 FID 00`, as in AN12196 §5.11.
pub fn select_file(t: &mut dyn Transport, fid: u16) -> AppResult<()> {
    let [hi, lo] = fid.to_be_bytes();
    check_status(&t.transmit(&[0x00, 0xA4, 0x00, 0x0C, 0x02, hi, lo, 0x00])?)
}

/// ISO READ BINARY of `length` bytes from the currently selected file, starting
/// at `offset` (at most 0x7FFF). Long reads are split into several APDUs; the
/// result is shorter than `length` if the card returns fewer bytes (end of file).
pub fn iso_read_binary(t: &mut dyn Transport, offset: u16, length: usize) -> AppResult<Vec<u8>> {
    if length == 0 {
        return Err(AppError::input("Read length must be at least 1"));
    }
    if offset as usize + length > 0x8000 {
        return Err(AppError::input(
            "ISO READ BINARY offset must stay below 0x8000",
        ));
    }
    let mut out = Vec::with_capacity(length);
    while out.len() < length {
        let pos = offset as usize + out.len();
        let want = (length - out.len()).min(MAX_ISO_CHUNK);
        let r = t.transmit(&[0x00, 0xB0, (pos >> 8) as u8, pos as u8, want as u8])?;
        check_status(&r)?;
        if r.data.len() > want {
            return Err(AppError::protocol("Card returned more data than requested"));
        }
        let short = r.data.len() < want;
        out.extend_from_slice(&r.data);
        if short {
            break;
        }
    }
    Ok(out)
}

/// ISO UPDATE BINARY of `data` into the currently selected file at `offset`
/// (at most 0x7FFF). Long writes are split into several APDUs.
pub fn iso_update_binary(t: &mut dyn Transport, offset: u16, data: &[u8]) -> AppResult<()> {
    if data.is_empty() {
        return Err(AppError::input("Nothing to write"));
    }
    if offset as usize + data.len() > 0x8000 {
        return Err(AppError::input(
            "ISO UPDATE BINARY offset must stay below 0x8000",
        ));
    }
    for (i, chunk) in data.chunks(MAX_ISO_CHUNK).enumerate() {
        let pos = offset as usize + i * MAX_ISO_CHUNK;
        let mut apdu = vec![0x00, 0xD6, (pos >> 8) as u8, pos as u8, chunk.len() as u8];
        apdu.extend_from_slice(chunk);
        check_status(&t.transmit(&apdu)?)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Native commands
// ---------------------------------------------------------------------------

/// `GetVersion` (`60` followed by two `AF` frames). Returns the raw
/// concatenation (28 bytes on NTAG 424 DNA: hardware info, software info,
/// UID/batch/production date). With a session the command runs in MAC mode
/// (MAC over all three response parts).
pub fn get_version(t: &mut dyn Transport, session: Option<&mut Session>) -> AppResult<Vec<u8>> {
    let v = match session {
        Some(s) => command_mac(t, s, cmd::GET_VERSION, &[], &[])?,
        None => send_native(t, cmd::GET_VERSION, &[])?,
    };
    if v.len() < VERSION_LEN {
        return Err(AppError::protocol(format!(
            "GetVersion returned {} bytes, expected at least {VERSION_LEN}",
            v.len()
        )));
    }
    Ok(v)
}

/// `GetCardUID` (Full): the real 7-byte UID, even when Random ID is enabled.
pub fn get_card_uid(t: &mut dyn Transport, session: &mut Session) -> AppResult<Vec<u8>> {
    let uid = command_full(t, session, cmd::GET_CARD_UID, &[], &[])?;
    if uid.len() != UID_LEN {
        return Err(AppError::protocol(format!(
            "GetCardUID returned {} bytes, expected {UID_LEN}",
            uid.len()
        )));
    }
    Ok(uid)
}

/// `GetFileSettings`: raw settings bytes (decode with `model.rs`). Plain
/// without a session, MAC mode with one.
pub fn get_file_settings(
    t: &mut dyn Transport,
    session: Option<&mut Session>,
    file_no: u8,
) -> AppResult<Vec<u8>> {
    check_file_no(file_no)?;
    let mode = if session.is_some() {
        CommMode::Mac
    } else {
        CommMode::Plain
    };
    let raw = command(t, session, mode, cmd::GET_FILE_SETTINGS, &[file_no], &[])?;
    if raw.len() < 7 {
        return Err(AppError::protocol("GetFileSettings response too short"));
    }
    Ok(raw)
}

/// `ChangeFileSettings` with already encoded settings (`FileOption ||
/// AccessRights || [SDM fields]`). Full mode with a session; Plain without one
/// (accepted by the card only when the file's Change access is free, `E`).
///
/// Irreversibility checks (`LOCK FOREVER`) belong to the caller.
pub fn change_file_settings(
    t: &mut dyn Transport,
    session: Option<&mut Session>,
    file_no: u8,
    settings: &[u8],
) -> AppResult<()> {
    check_file_no(file_no)?;
    if settings.len() < 3 {
        return Err(AppError::input(
            "File settings must contain at least FileOption and AccessRights",
        ));
    }
    let mode = if session.is_some() {
        CommMode::Full
    } else {
        CommMode::Plain
    };
    command(
        t,
        session,
        mode,
        cmd::CHANGE_FILE_SETTINGS,
        &[file_no],
        settings,
    )?;
    Ok(())
}

/// `ReadData` of `length` bytes at `offset` from `file_no` in `mode`.
///
/// Requests are split so each response (secure messaging included) fits the
/// 256-byte limit; every part is a separate command. `length == 0` sends a
/// single command that reads to the end of the file (response chaining, if
/// the card uses it, is handled transparently).
pub fn read_data(
    t: &mut dyn Transport,
    mut session: Option<&mut Session>,
    file_no: u8,
    offset: u32,
    length: usize,
    mode: CommMode,
) -> AppResult<Vec<u8>> {
    check_file_no(file_no)?;
    check_range(offset, length)?;
    if mode != CommMode::Plain && session.is_none() {
        return Err(AppError::input(
            "MAC and Full communication modes require an authenticated session",
        ));
    }
    let max = match mode {
        CommMode::Plain => MAX_READ_FIELD,
        CommMode::Mac => MAX_READ_FIELD - 8,
        // pad(n) + 8 <= 256 with pad(n) a multiple of 16 > n  =>  n <= 239
        CommMode::Full => MAX_READ_FIELD - 8 - 8 - 1,
    };
    let read_one = |t: &mut dyn Transport, s: Option<&mut Session>, off: usize, len: usize| {
        let mut header = vec![file_no];
        header.extend_from_slice(&le24(off));
        header.extend_from_slice(&le24(len));
        command(t, s, mode, cmd::READ_DATA, &header, &[])
    };

    if length == 0 {
        return read_one(t, session, offset as usize, 0);
    }
    let mut out = Vec::with_capacity(length);
    while out.len() < length {
        let want = (length - out.len()).min(max);
        let part = read_one(t, session.as_deref_mut(), offset as usize + out.len(), want)?;
        if part.len() != want {
            return Err(AppError::protocol(format!(
                "ReadData returned {} bytes, expected {want}",
                part.len()
            )));
        }
        out.extend_from_slice(&part);
    }
    Ok(out)
}

/// `WriteData` of `data` at `offset` into `file_no` in `mode`.
///
/// The datasheet limits one `WriteData` data field to 248 bytes including
/// secure messaging, so longer writes are split into consecutive commands
/// (each one tearing-protected on its own, see datasheet §8.6).
pub fn write_data(
    t: &mut dyn Transport,
    mut session: Option<&mut Session>,
    file_no: u8,
    offset: u32,
    data: &[u8],
    mode: CommMode,
) -> AppResult<()> {
    check_file_no(file_no)?;
    if data.is_empty() {
        return Err(AppError::input("Nothing to write"));
    }
    check_range(offset, data.len())?;
    if mode != CommMode::Plain && session.is_none() {
        return Err(AppError::input(
            "MAC and Full communication modes require an authenticated session",
        ));
    }
    let max = match mode {
        CommMode::Plain => MAX_WRITE_FIELD,
        CommMode::Mac => MAX_WRITE_FIELD - 8,
        // pad(n) + 8 <= 248 with pad(n) a multiple of 16 > n  =>  n <= 239
        CommMode::Full => MAX_WRITE_FIELD - 8 - 1,
    };
    for (i, chunk) in data.chunks(max).enumerate() {
        let off = offset as usize + i * max;
        let mut header = vec![file_no];
        header.extend_from_slice(&le24(off));
        header.extend_from_slice(&le24(chunk.len()));
        let resp = command(
            t,
            session.as_deref_mut(),
            mode,
            cmd::WRITE_DATA,
            &header,
            chunk,
        )?;
        if !resp.is_empty() {
            return Err(AppError::protocol("WriteData returned unexpected data"));
        }
    }
    Ok(())
}

/// `GetKeyVersion` of `key_no` (0..4). Plain without a session, MAC mode with one.
pub fn get_key_version(
    t: &mut dyn Transport,
    session: Option<&mut Session>,
    key_no: u8,
) -> AppResult<u8> {
    check_key_no(key_no)?;
    let mode = if session.is_some() {
        CommMode::Mac
    } else {
        CommMode::Plain
    };
    let r = command(t, session, mode, cmd::GET_KEY_VERSION, &[key_no], &[])?;
    match r.as_slice() {
        [v] => Ok(*v),
        _ => Err(AppError::protocol(format!(
            "GetKeyVersion returned {} bytes, expected 1",
            r.len()
        ))),
    }
}

/// `ChangeKey` (Full, needs a session authenticated with key 0).
///
/// * Changing the authenticated key (key 0): data `NewKey || KeyVer`; the PICC
///   ends the session ([`KeyChangeOutcome::SessionEnded`]).
/// * Changing key 1..4: data `(NewKey ⊕ OldKey) || KeyVer || CRC32NK(NewKey)`;
///   `old_key` is required.
///
/// The vault save-first flow and confirmation phrases belong to the caller.
pub fn change_key(
    t: &mut dyn Transport,
    session: &mut Session,
    key_no: u8,
    new_key: &Key16,
    new_version: u8,
    old_key: Option<&Key16>,
) -> AppResult<KeyChangeOutcome> {
    check_key_no(key_no)?;
    if session.key_no() != 0 {
        return Err(AppError::input(
            "ChangeKey requires a session authenticated with key 0",
        ));
    }
    let mut data = Zeroizing::new(Vec::with_capacity(21));
    if key_no == session.key_no() {
        data.extend_from_slice(new_key);
        data.push(new_version);
        command_full_session_ending(t, session, cmd::CHANGE_KEY, &[key_no], &data)?;
        Ok(KeyChangeOutcome::SessionEnded)
    } else {
        let old = old_key
            .ok_or_else(|| AppError::input("The current key is required to change keys 1..4"))?;
        let x = Zeroizing::new(xor16(new_key, old));
        data.extend_from_slice(&x[..]);
        data.push(new_version);
        data.extend_from_slice(&crc32_nk(new_key));
        let resp = command_full(t, session, cmd::CHANGE_KEY, &[key_no], &data)?;
        if !resp.is_empty() {
            return Err(AppError::protocol("ChangeKey returned unexpected data"));
        }
        Ok(KeyChangeOutcome::SessionKept)
    }
}

/// `SetConfiguration` (Full) with `option` in the command header and the
/// option-specific `data`. Irreversibility checks belong to the caller.
pub fn set_configuration(
    t: &mut dyn Transport,
    session: &mut Session,
    option: u8,
    data: &[u8],
) -> AppResult<()> {
    if data.is_empty() {
        return Err(AppError::input("SetConfiguration needs option data"));
    }
    let resp = command_full(t, session, cmd::SET_CONFIGURATION, &[option], data)?;
    if !resp.is_empty() {
        return Err(AppError::protocol(
            "SetConfiguration returned unexpected data",
        ));
    }
    Ok(())
}

/// `GetFileCounters`: the current `SDMReadCtr` of `file_no`. Full mode with a
/// session; Plain without one (works only when SDMCtrRet access is free).
pub fn get_file_counters(
    t: &mut dyn Transport,
    session: Option<&mut Session>,
    file_no: u8,
) -> AppResult<u32> {
    check_file_no(file_no)?;
    let mode = if session.is_some() {
        CommMode::Full
    } else {
        CommMode::Plain
    };
    let r = command(t, session, mode, cmd::GET_FILE_COUNTERS, &[file_no], &[])?;
    if r.len() < 3 {
        return Err(AppError::protocol("GetFileCounters response too short"));
    }
    Ok(u32::from(r[0]) | (u32::from(r[1]) << 8) | (u32::from(r[2]) << 16))
}

/// `Read_Sig` (address `00`): the 56-byte NXP originality signature. Plain
/// without a session, Full with one (the datasheet requires encrypted secure
/// messaging while authenticated).
pub fn read_sig(t: &mut dyn Transport, session: Option<&mut Session>) -> AppResult<Vec<u8>> {
    let mode = if session.is_some() {
        CommMode::Full
    } else {
        CommMode::Plain
    };
    let sig = command(t, session, mode, cmd::READ_SIG, &[0x00], &[])?;
    if sig.len() != SIGNATURE_LEN {
        return Err(AppError::protocol(format!(
            "Read_Sig returned {} bytes, expected {SIGNATURE_LEN}",
            sig.len()
        )));
    }
    Ok(sig)
}

/// Re-export of the status word helper for callers that only import commands.
pub use session::status_message;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntag::apdu::{MockTransport, wrap_native};
    use crate::ntag::crypto::{aes_cbc_encrypt, aes_ecb_encrypt_block, cmac_t, pad_m2};
    use crate::ntag::session::authenticate_ev2_first_with_rnd_a;
    use crate::ntag::session::authenticate_ev2_non_first_with_rnd_a;

    fn h(s: &str) -> Vec<u8> {
        hex::decode(s.replace(' ', "")).unwrap()
    }
    fn k(s: &str) -> Key16 {
        h(s).try_into().unwrap()
    }
    fn done(m: &MockTransport) {
        assert!(m.script.is_empty(), "not all scripted APDUs were sent");
    }

    /// Session of AN12196 Table 14 (key 0, TI 9D00C4DF).
    fn table14(ctr: u16) -> Session {
        Session::from_parts(
            k("1309C877509E5A215007FF0ED19CA564"),
            k("4C6626F5E72EA694202139295C7A7FC7"),
            [0x9D, 0x00, 0xC4, 0xDF],
            ctr,
            0,
        )
    }

    /// AN12196 Table 16 NDEF file: NLEN || URI record header || "choose.url.com/ntag424?e=<32 zeros>&c=<16 zeros>".
    fn ndef_83() -> Vec<u8> {
        let mut v = h("0051D1014D5504");
        v.extend_from_slice(b"choose.url.com/ntag424?e=");
        v.extend_from_slice(&[b'0'; 32]);
        v.extend_from_slice(b"&c=");
        v.extend_from_slice(&[b'0'; 16]);
        v
    }

    // AN12196 Table 9 / contract: select NDEF application; Table 20: select EF E105.
    #[test]
    fn selects() {
        let mut m = MockTransport::new(&[
            ("00A4040007D276000085010100", "9000"),
            ("00A4000C02E10500", "9000"),
        ]);
        select_ndef_app(&mut m).unwrap();
        select_file(&mut m, 0xE105).unwrap();
        done(&m);

        let mut m = MockTransport::new(&[("00A4000C02E10400", "6A82")]);
        let err = select_file(&mut m, 0xE104).unwrap_err();
        assert!(matches!(err, AppError::Card { sw: 0x6A82, .. }));
    }

    // AN12196 Table 16: ISOUpdateBinary of the NDEF file (without the trailing Le).
    #[test]
    fn iso_update_and_read_binary() {
        let ndef = ndef_83();
        assert_eq!(ndef.len(), 0x53);
        let mut cmd = h("00D6000053");
        cmd.extend_from_slice(&ndef);
        let mut m = MockTransport::new(&[]);
        m.script.push_back((cmd, h("9000")));
        iso_update_binary(&mut m, 0, &ndef).unwrap();
        done(&m);

        // 300-byte read split into 255 + 45.
        let mut m = MockTransport::new(&[]);
        let mut r1 = vec![0xAA; 255];
        r1.extend_from_slice(&[0x90, 0x00]);
        let mut r2 = vec![0xBB; 45];
        r2.extend_from_slice(&[0x90, 0x00]);
        m.script.push_back((h("00B00000FF"), r1));
        m.script.push_back((h("00B000FF2D"), r2));
        let out = iso_read_binary(&mut m, 0, 300).unwrap();
        done(&m);
        assert_eq!(out.len(), 300);
        assert_eq!(out[254], 0xAA);
        assert_eq!(out[255], 0xBB);
    }

    // AN12196 Table 12: GetVersion, plain.
    #[test]
    fn get_version_plain_an12196() {
        let mut m = MockTransport::new(&[
            ("9060000000", "0404083000110591AF"),
            ("90AF000000", "0404020101110591AF"),
            ("90AF000000", "04968CAA5C5E80CD65935D4021189100"),
        ]);
        let v = get_version(&mut m, None).unwrap();
        done(&m);
        assert_eq!(v.len(), 28);
        assert_eq!(&v[14..21], &h("04968CAA5C5E80")[..]);
    }

    // AN12196 Table 10: GetFileSettings, plain.
    #[test]
    fn get_file_settings_plain_an12196() {
        let mut m =
            MockTransport::new(&[("90F50000010200", "004300E0000100C1F1212000004300009100")]);
        let raw = get_file_settings(&mut m, None, 2).unwrap();
        done(&m);
        assert_eq!(raw, h("004300E0000100C1F121200000430000"));
    }

    // AN12196 Table 7: GetFileSettings, MAC mode.
    #[test]
    fn get_file_settings_mac_an12196() {
        let mut s = Session::from_parts(
            [0; 16],
            k("8248134A386E86EB7FAF54A52E536CB6"),
            [0x7A, 0x21, 0x08, 0x5E],
            0,
            0,
        );
        let mut m = MockTransport::new(&[(
            "90F5000009026597A457C8CD442C00",
            "0040EEEE000100D1FE001F00004400004400002000006A00002A474282E7A479869100",
        )]);
        let raw = get_file_settings(&mut m, Some(&mut s), 2).unwrap();
        done(&m);
        assert_eq!(raw, h("0040EEEE000100D1FE001F00004400004400002000006A0000"));
    }

    // AN12196 Tables 14, 17, 18: auth key 0, WriteData Full (128 bytes), ChangeFileSettings Full.
    #[test]
    fn personalization_flow_an12196() {
        let mut ndef = ndef_83();
        ndef.resize(0x80, 0x00);

        let write_apdu = "908D00009F02000000800000\
            421C73A27D827658AF481FDFF20A5025B559D0E3AA21E58D347F343CFFC768BFE596C706BC00F2176781D4B0242642\
            A0FF5A42C461AAF894D9A1284B8C76BCFA658ACD40555D362E08DB15CF421B51283F9064BCBE20E96CAE545B40\
            7C9D651A3315B27373772E5DA2367D2064AE054AF996C6F1F669170FA88CE8C4E3A4A7BBBEF0FD971FF532C3A802\
            AF745660F2B4D1D9A8499661EBF300";
        let mut m = MockTransport::new(&[
            ("9071000002000000", "A04C124213C186F22399D33AC2A3021591AF"),
            (
                "90AF00002035C3E05A752E0144BAC0DE51C1F22C56B34408A23D8AEA266CAB947EA8E0118D00",
                "3FA64DB5446D1F34CD6EA311167F5E4985B89690C04A05F17FA7AB2F081206639100",
            ),
            (write_apdu, "FC222E5F7A5424529100"),
            (
                "905F0000190261B6D97903566E84C3AE5274467E89EAD799B7C1A0EF7A0400",
                "57BFF87B1241E93D9100",
            ),
        ]);
        let mut s = authenticate_ev2_first_with_rnd_a(
            &mut m,
            0,
            &[0u8; 16],
            &k("13C5DB8A5930439FC3DEF9A4C675360F"),
        )
        .unwrap();
        write_data(&mut m, Some(&mut s), 2, 0, &ndef, CommMode::Full).unwrap();
        assert_eq!(s.cmd_ctr(), 1);
        change_file_settings(
            &mut m,
            Some(&mut s),
            2,
            &h("4000E0C1F121200000430000430000"),
        )
        .unwrap();
        assert_eq!(s.cmd_ctr(), 2);
        done(&m);
    }

    // AN12196 Tables 19 and 21: auth key 3, WriteData Full of 10 bytes into file 3.
    #[test]
    fn write_proprietary_file_full_an12196() {
        let mut m = MockTransport::new(&[
            ("9071000002030000", "B875CEB0E66A6C5CD00898DC371F92D191AF"),
            (
                "90AF000020FF0306E47DFBC50087C4D8A78E88E62DE1E8BE457AA477C707E2F0874916A8B100",
                "0CC9A8094A8EEA683ECAAC5C7BF20584206D0608D477110FC6B3D5D3F65C3A6A9100",
            ),
            (
                "908D00001F030000000A00006B5E6804909962FC4E3FF5522CF0F8436C0C53315B9C73AA00",
                "C26D236E4A7C046D9100",
            ),
        ]);
        let mut s = authenticate_ev2_first_with_rnd_a(
            &mut m,
            3,
            &[0u8; 16],
            &k("B98F4C50CF1C2E084FD150E33992B048"),
        )
        .unwrap();
        write_data(
            &mut m,
            Some(&mut s),
            3,
            0,
            &h("0102030405060708090A"),
            CommMode::Full,
        )
        .unwrap();
        done(&m);
        assert_eq!(s.cmd_ctr(), 1);
    }

    // AN12196 Tables 23–26: NonFirst with key 0, plain WriteData to the CC file,
    // ChangeKey for key 2 (case 1, CRC32NK) and for key 0 (case 2, session ends).
    #[test]
    fn non_first_plain_write_and_change_keys_an12196() {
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
            (
                "908D000019010E0000120000FF0506E1050080828300000000000000000000",
                "9100",
            ),
            (
                "90C4000029022CF362B7BF4311FF3BE1DAA295E8C68DE09050560D19B9E16C2393AE9CD1FAC75D0CE20BCD1D06E600",
                "203BB55D1089D5879100",
            ),
            (
                "90C400002900C0EB4DEEFEDDF0B513A03A95A75491818580503190D4D05053FF75668A01D6FDA6610234BDED643200",
                "9100",
            ),
        ]);
        authenticate_ev2_non_first_with_rnd_a(
            &mut m,
            &mut s,
            0,
            &[0u8; 16],
            &k("60BE759EDA560250AC57CDDC11743CF6"),
        )
        .unwrap();
        assert_eq!(s.cmd_ctr(), 1);

        write_data(
            &mut m,
            Some(&mut s),
            1,
            0x0E,
            &h("FF0506E10500808283000000000000000000"),
            CommMode::Plain,
        )
        .unwrap();
        assert_eq!(s.cmd_ctr(), 2);

        let new_key2 = k("F3847D627727ED3BC9C4CC050489B966");
        let out = change_key(&mut m, &mut s, 2, &new_key2, 0x01, Some(&[0u8; 16])).unwrap();
        assert_eq!(out, KeyChangeOutcome::SessionKept);
        assert_eq!(s.cmd_ctr(), 3);

        let new_key0 = k("5004BF991F408672B1EF00F08F9E8647");
        let out = change_key(&mut m, &mut s, 0, &new_key0, 0x01, None).unwrap();
        assert_eq!(out, KeyChangeOutcome::SessionEnded);
        done(&m);
    }

    // AN12196 Table 25 step 7: CRC32 over the new key is 789DFADC (little-endian bytes as sent).
    #[test]
    fn crc32_nk_matches_an12196() {
        assert_eq!(
            crc32_nk(&k("F3847D627727ED3BC9C4CC050489B966")),
            [0x78, 0x9D, 0xFA, 0xDC]
        );
    }

    #[test]
    fn change_key_input_checks() {
        let mut m = MockTransport::new(&[]);
        let mut s = table14(0);
        assert!(matches!(
            change_key(&mut m, &mut s, 1, &[1; 16], 1, None).unwrap_err(),
            AppError::Input(_)
        ));
        assert!(matches!(
            change_key(&mut m, &mut s, 5, &[1; 16], 1, None).unwrap_err(),
            AppError::Input(_)
        ));
        let mut s3 = Session::from_parts([0; 16], [0; 16], [0; 4], 0, 3);
        assert!(matches!(
            change_key(&mut m, &mut s3, 1, &[1; 16], 1, Some(&[0; 16])).unwrap_err(),
            AppError::Input(_)
        ));
        assert_eq!(s.cmd_ctr(), 0);
    }

    // AN12196 Table 27: SetConfiguration option 00 (Random ID).
    #[test]
    fn set_configuration_an12196() {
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
        set_configuration(&mut m, &mut s, 0x00, &[0x02]).unwrap();
        done(&m);
    }

    // AN12196 Table 28: GetCardUID.
    #[test]
    fn get_card_uid_an12196() {
        let mut s = Session::from_parts(
            k("2B4D963C014DC36F24F69A50A394F875"),
            k("379D32130CE61705DD5FD8C36B95D764"),
            [0xDF, 0x05, 0x55, 0x22],
            0,
            0,
        );
        let mut m = MockTransport::new(&[(
            "90510000088E2C155ADDA99BE300",
            "70756055688505B52A5E26E59E329CD6595F672298EA41B79100",
        )]);
        assert_eq!(get_card_uid(&mut m, &mut s).unwrap(), h("04958CAA5C5E80"));
        done(&m);
    }

    /// Builds the card side of a Full-mode exchange for synthetic tests.
    fn full_response(s: &Session, ctr_after: u16, plain: &[u8]) -> Vec<u8> {
        let enc = k("1309C877509E5A215007FF0ED19CA564");
        let mac = k("4C6626F5E72EA694202139295C7A7FC7");
        let mut ivr_in = [0u8; 16];
        ivr_in[..2].copy_from_slice(&[0x5A, 0xA5]);
        ivr_in[2..6].copy_from_slice(&s.ti());
        ivr_in[6..8].copy_from_slice(&ctr_after.to_le_bytes());
        let ivr = aes_ecb_encrypt_block(&enc, &ivr_in);
        let ct = aes_cbc_encrypt(&enc, &ivr, &pad_m2(plain));
        let mut mac_in = vec![0x00];
        mac_in.extend_from_slice(&ctr_after.to_le_bytes());
        mac_in.extend_from_slice(&s.ti());
        mac_in.extend_from_slice(&ct);
        let mut r = ct;
        r.extend_from_slice(&cmac_t(&mac, &mac_in));
        r.extend_from_slice(&[0x91, 0x00]);
        r
    }

    fn full_command(s: &Session, ctr: u16, cmd: u8, header: &[u8]) -> Vec<u8> {
        let mac = k("4C6626F5E72EA694202139295C7A7FC7");
        let mut mac_in = vec![cmd];
        mac_in.extend_from_slice(&ctr.to_le_bytes());
        mac_in.extend_from_slice(&s.ti());
        mac_in.extend_from_slice(header);
        let mut body = header.to_vec();
        body.extend_from_slice(&cmac_t(&mac, &mac_in));
        wrap_native(cmd, &body)
    }

    // Synthetic: Full-mode ReadData split in 239 + 17 bytes, then GetFileCounters and Read_Sig.
    #[test]
    fn read_data_full_split_counters_and_sig() {
        let mut s = table14(4);
        let file: Vec<u8> = (0..256u32).map(|i| (i * 7) as u8).collect();
        let mut m = MockTransport::new(&[]);
        m.script.push_back((
            full_command(&s, 4, 0xAD, &h("02000000EF0000")),
            full_response(&s, 5, &file[..239]),
        ));
        m.script.push_back((
            full_command(&s, 5, 0xAD, &h("02EF0000110000")),
            full_response(&s, 6, &file[239..]),
        ));
        m.script.push_back((
            full_command(&s, 6, 0xF6, &h("02")),
            full_response(&s, 7, &h("2A01000000")),
        ));
        let sig: Vec<u8> = (0..56u8).collect();
        m.script.push_back((
            full_command(&s, 7, 0x3C, &h("00")),
            full_response(&s, 8, &sig),
        ));

        let out = read_data(&mut m, Some(&mut s), 2, 0, 256, CommMode::Full).unwrap();
        assert_eq!(out, file);
        assert_eq!(get_file_counters(&mut m, Some(&mut s), 2).unwrap(), 0x12A);
        assert_eq!(read_sig(&mut m, Some(&mut s)).unwrap(), sig);
        done(&m);
        assert_eq!(s.cmd_ctr(), 8);
    }

    // Plain ReadData / WriteData without a session, with splitting of a 256-byte write.
    #[test]
    fn plain_read_write_without_session() {
        let mut m = MockTransport::new(&[("90AD0000070200000004000000", "010203049100")]);
        assert_eq!(
            read_data(&mut m, None, 2, 0, 4, CommMode::Plain).unwrap(),
            h("01020304")
        );
        done(&m);

        let data = vec![0x55u8; 256];
        let mut m = MockTransport::new(&[]);
        let mut first = h("02000000F80000");
        first.extend_from_slice(&data[..248]);
        let mut second = h("02F80000080000");
        second.extend_from_slice(&data[248..]);
        m.script.push_back((wrap_native(0x8D, &first), h("9100")));
        m.script.push_back((wrap_native(0x8D, &second), h("9100")));
        write_data(&mut m, None, 2, 0, &data, CommMode::Plain).unwrap();
        done(&m);

        let mut m = MockTransport::new(&[]);
        assert!(matches!(
            read_data(&mut m, None, 2, 0, 4, CommMode::Full).unwrap_err(),
            AppError::Input(_)
        ));
        assert!(matches!(
            write_data(&mut m, None, 0x20, 0, &[1], CommMode::Plain).unwrap_err(),
            AppError::Input(_)
        ));
    }

    #[test]
    fn key_version_and_read_sig_plain() {
        let mut m = MockTransport::new(&[("90640000010000", "009100")]);
        assert_eq!(get_key_version(&mut m, None, 0).unwrap(), 0);
        done(&m);

        let mut resp = vec![0x11u8; 56];
        resp.extend_from_slice(&[0x91, 0x00]);
        let mut m = MockTransport::new(&[]);
        m.script.push_back((h("903C0000010000"), resp));
        assert_eq!(read_sig(&mut m, None).unwrap(), vec![0x11u8; 56]);
        done(&m);

        let mut m = MockTransport::new(&[("903C0000010000", "910B")]);
        let err = read_sig(&mut m, None).unwrap_err();
        assert!(matches!(err, AppError::Card { sw: 0x910B, .. }));
    }
}
