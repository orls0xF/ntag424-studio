//! Data model of the NTAG 424 DNA: communication modes, access rights, file
//! settings with Secure Dynamic Messaging (SDM), and the GetVersion response.
//!
//! Everything here is pure: bytes in, structs out (and back). The layouts follow
//! the NT4H2421Gx datasheet Rev 3.0: Table 69 (ChangeFileSettings), Table 73
//! (GetFileSettings) and Tables 54/56/58 (GetVersion).
//!
//! Errors on data coming from the card are [`AppError::Protocol`]; errors on
//! data coming from the user are [`AppError::Input`].

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Access condition value meaning "free access" (no authentication needed).
pub const ACCESS_FREE: u8 = 0xE;
/// Access condition value meaning "never" (no access at all).
pub const ACCESS_NEVER: u8 = 0xF;
/// Highest application key number on the NTAG 424 DNA (keys 0..4).
pub const MAX_KEY_NO: u8 = 4;
/// Largest value of a 3-byte (24-bit) field such as an offset or a counter.
pub const MAX_U24: u32 = 0xFF_FFFF;
/// `SDMReadCtrOffset` value meaning "SDMReadCtr enabled but not mirrored".
pub const NO_MIRROR_OFFSET: u32 = MAX_U24;

/// Length in the file of the ASCII-mirrored UID (7 bytes as 14 hex characters).
pub const UID_ASCII_LEN: u32 = 14;
/// Length in the file of the ASCII-mirrored SDMReadCtr (3 bytes as 6 hex characters).
pub const READ_CTR_ASCII_LEN: u32 = 6;
/// Length in the file of the ASCII-mirrored encrypted PICCData (16 bytes, AES mode).
pub const PICC_DATA_ASCII_LEN: u32 = 32;
/// Length in the file of the ASCII-mirrored PICCData in LRP mode
/// (`PICCRand(8) || 16 encrypted bytes` as 48 hex characters).
pub const PICC_DATA_ASCII_LEN_LRP: u32 = 48;
/// Length in the file of the ASCII-mirrored SDMMAC (8 bytes).
pub const MAC_ASCII_LEN: u32 = 16;

/// FileOption bit 6: Secure Dynamic Messaging and mirroring enabled.
const FILE_OPTION_SDM: u8 = 0x40;
/// SDMOptions bit 7: UID mirroring.
const SDM_OPT_UID: u8 = 0x80;
/// SDMOptions bit 6: SDMReadCtr.
const SDM_OPT_READ_CTR: u8 = 0x40;
/// SDMOptions bit 5: SDMReadCtrLimit.
const SDM_OPT_READ_CTR_LIMIT: u8 = 0x20;
/// SDMOptions bit 4: SDMENCFileData.
const SDM_OPT_ENC_FILE_DATA: u8 = 0x10;
/// SDMOptions bit 3: TTStatus mirroring (NT4H2421Tx only, RFU on NT4H2421Gx).
const SDM_OPT_TT_STATUS: u8 = 0x08;
/// SDMOptions bit 0: ASCII encoding.
const SDM_OPT_ASCII: u8 = 0x01;
/// Length in the file of the mirrored TTStatus (`TTPermStatus || TTCurrStatus`,
/// already ASCII, NT4H2421Tx §9.3.5).
pub const TT_STATUS_LEN: u32 = 2;

// ---------------------------------------------------------------------------
// Communication mode
// ---------------------------------------------------------------------------

/// Secure-messaging mode of the tag (datasheet §9, PDCap2.1 bit 1): AES
/// (factory) or LRP (enabled for good with SetConfiguration option 05).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CryptoMode {
    #[default]
    Aes,
    Lrp,
}

/// Communication mode of a file (datasheet Table 22 "CommunicationModes").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommMode {
    /// Plain data, no protection (`X0b`).
    Plain,
    /// Plain data protected by a MAC (`01b`).
    Mac,
    /// Encrypted and MACed data (`11b`).
    Full,
}

impl CommMode {
    /// Decodes the two low bits of a FileOption byte (`00b`/`10b` = Plain).
    pub fn from_bits(bits: u8) -> Self {
        match bits & 0x03 {
            0x01 => CommMode::Mac,
            0x03 => CommMode::Full,
            _ => CommMode::Plain,
        }
    }

    /// Two-bit encoding used in FileOption.
    pub fn bits(self) -> u8 {
        match self {
            CommMode::Plain => 0x00,
            CommMode::Mac => 0x01,
            CommMode::Full => 0x03,
        }
    }
}

// ---------------------------------------------------------------------------
// Access rights
// ---------------------------------------------------------------------------

/// Access conditions of a file. Each value is a key number `0..=4`,
/// [`ACCESS_FREE`] (`0xE`) or [`ACCESS_NEVER`] (`0xF`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessRights {
    /// Read access condition.
    pub read: u8,
    /// Write access condition.
    pub write: u8,
    /// Combined read and write access condition.
    pub read_write: u8,
    /// Access condition for ChangeFileSettings.
    pub change: u8,
}

impl AccessRights {
    /// Decodes the 16-bit value `Read<<12 | Write<<8 | ReadWrite<<4 | Change`.
    pub fn from_u16(v: u16) -> Self {
        AccessRights {
            read: ((v >> 12) & 0xF) as u8,
            write: ((v >> 8) & 0xF) as u8,
            read_write: ((v >> 4) & 0xF) as u8,
            change: (v & 0xF) as u8,
        }
    }

    /// Encodes to the 16-bit value `Read<<12 | Write<<8 | ReadWrite<<4 | Change`.
    /// Only the low nibble of each field is used: validate first.
    pub fn to_u16(&self) -> u16 {
        (u16::from(self.read & 0xF) << 12)
            | (u16::from(self.write & 0xF) << 8)
            | (u16::from(self.read_write & 0xF) << 4)
            | u16::from(self.change & 0xF)
    }

    /// Decodes the 2-byte field as sent on the wire (LSB first).
    pub fn from_bytes(b: [u8; 2]) -> Self {
        Self::from_u16(u16::from_le_bytes(b))
    }

    /// Encodes to the 2-byte wire field (LSB first).
    pub fn to_bytes(&self) -> [u8; 2] {
        self.to_u16().to_le_bytes()
    }

    /// Checks that every condition is a key number `0..=4`, `E` or `F`.
    pub fn validate(&self) -> AppResult<()> {
        validate_access_cond("Read", self.read, true)?;
        validate_access_cond("Write", self.write, true)?;
        validate_access_cond("ReadWrite", self.read_write, true)?;
        validate_access_cond("Change", self.change, true)
    }
}

/// Human-readable form of an access condition: `key 0`..`key 4`, `free`, `never`.
pub fn describe_access_cond(c: u8) -> String {
    match c {
        0..=MAX_KEY_NO => format!("key {c}"),
        ACCESS_FREE => "free".to_string(),
        ACCESS_NEVER => "never".to_string(),
        other => format!("RFU value {other:X}"),
    }
}

/// Checks a single access condition. `allow_free` controls whether `E` is accepted.
fn validate_access_cond(name: &str, value: u8, allow_free: bool) -> AppResult<()> {
    let ok = value <= MAX_KEY_NO || value == ACCESS_NEVER || (allow_free && value == ACCESS_FREE);
    if ok {
        Ok(())
    } else if allow_free {
        Err(AppError::input(format!(
            "{name} access condition must be a key number 0-4, 14 (E, free) or 15 (F, never); got {value}"
        )))
    } else {
        Err(AppError::input(format!(
            "{name} access condition must be a key number 0-4 or 15 (F, never); got {value}"
        )))
    }
}

// ---------------------------------------------------------------------------
// SDM settings and file settings
// ---------------------------------------------------------------------------

/// Secure Dynamic Messaging configuration of a file (datasheet Table 69).
///
/// Offsets are byte positions in the file (the T4T NDEF file includes the
/// 2-byte NLEN). An offset is `Some` only when the datasheet says the field is
/// present for the given options and access rights; extra values are ignored
/// when encoding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SdmSettings {
    /// SDMOptions bit 7: UID mirroring.
    pub uid_mirror: bool,
    /// SDMOptions bit 6: SDMReadCtr enabled (and mirrored).
    pub read_ctr_mirror: bool,
    /// SDMOptions bit 5: SDMReadCtrLimit enabled.
    pub read_ctr_limit_enabled: bool,
    /// SDMOptions bit 4: SDMENCFileData enabled.
    pub enc_file_data: bool,
    /// SDMOptions bit 0: ASCII encoding (the only encoding of the NTAG 424 DNA).
    pub ascii_encoding: bool,
    /// SDMOptions bit 3: TTStatus mirroring (NTAG 424 DNA TagTamper only).
    #[serde(default)]
    pub tt_status: bool,
    /// SDMMetaRead: `0..4` encrypted PICCData, `E` plain UID/counter, `F` none.
    pub meta_read: u8,
    /// SDMFileRead: `0..4` key for SDMMAC/SDMENCFileData, `F` no SDM for reading.
    pub file_read: u8,
    /// SDMCtrRet: access condition for GetFileCounters.
    pub ctr_ret: u8,
    /// Mirror position of the plain UID (MetaRead = E and UID mirroring).
    pub uid_offset: Option<u32>,
    /// Mirror position of the plain SDMReadCtr (MetaRead = E and SDMReadCtr);
    /// `0xFFFFFF` = counter enabled but not mirrored.
    pub read_ctr_offset: Option<u32>,
    /// Mirror position of the encrypted PICCData (MetaRead = 0..4).
    pub picc_data_offset: Option<u32>,
    /// Mirror position of TTStatus (2 bytes), present when `tt_status`.
    /// Inside the plaintext half of SDMENCFileData it is mirrored encrypted.
    #[serde(default)]
    pub tt_status_offset: Option<u32>,
    /// Start of the SDMMAC input (FileRead != F).
    pub mac_input_offset: Option<u32>,
    /// Position of SDMENCFileData (FileRead != F and SDMENCFileData).
    pub enc_offset: Option<u32>,
    /// Length of SDMENCFileData in the file, a multiple of 32.
    pub enc_length: Option<u32>,
    /// Mirror position of the SDMMAC (FileRead != F).
    pub mac_offset: Option<u32>,
    /// SDMReadCtrLimit value (when enabled).
    pub read_ctr_limit: Option<u32>,
}

impl SdmSettings {
    /// SDMOptions byte.
    pub fn options_byte(&self) -> u8 {
        let mut o = 0u8;
        if self.uid_mirror {
            o |= SDM_OPT_UID;
        }
        if self.read_ctr_mirror {
            o |= SDM_OPT_READ_CTR;
        }
        if self.read_ctr_limit_enabled {
            o |= SDM_OPT_READ_CTR_LIMIT;
        }
        if self.enc_file_data {
            o |= SDM_OPT_ENC_FILE_DATA;
        }
        if self.tt_status {
            o |= SDM_OPT_TT_STATUS;
        }
        if self.ascii_encoding {
            o |= SDM_OPT_ASCII;
        }
        o
    }

    /// SDMAccessRights as a 16-bit value: `MetaRead<<12 | FileRead<<8 | F<<4 | CtrRet`.
    pub fn access_u16(&self) -> u16 {
        (u16::from(self.meta_read & 0xF) << 12)
            | (u16::from(self.file_read & 0xF) << 8)
            | 0x00F0
            | u16::from(self.ctr_ret & 0xF)
    }

    /// True when the UID offset is part of the settings (UID mirroring with MetaRead = E).
    pub fn has_uid_offset(&self) -> bool {
        self.uid_mirror && self.meta_read == ACCESS_FREE
    }
    /// True when the SDMReadCtr offset is part of the settings (counter with MetaRead = E).
    pub fn has_read_ctr_offset(&self) -> bool {
        self.read_ctr_mirror && self.meta_read == ACCESS_FREE
    }
    /// True when the PICCData offset is part of the settings (MetaRead = 0..4).
    pub fn has_picc_data_offset(&self) -> bool {
        self.meta_read <= MAX_KEY_NO
    }
    /// True when SDMMACInputOffset and SDMMACOffset are part of the settings (FileRead != F).
    pub fn has_mac(&self) -> bool {
        self.file_read != ACCESS_NEVER
    }
    /// True when SDMENCOffset and SDMENCLength are part of the settings.
    pub fn has_enc(&self) -> bool {
        self.has_mac() && self.enc_file_data
    }
}

/// Settings of a file as returned by GetFileSettings, decoded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSettings {
    /// File number (1 = CC, 2 = NDEF, 3 = proprietary).
    pub file_no: u8,
    /// File type (`0x00` = StandardData).
    pub file_type: u8,
    /// Communication mode.
    pub comm_mode: CommMode,
    /// Access rights.
    pub access: AccessRights,
    /// File size in bytes.
    pub size: u32,
    /// True when Secure Dynamic Messaging is enabled (FileOption bit 6).
    pub sdm_enabled: bool,
    /// SDM settings, present when `sdm_enabled`.
    pub sdm: Option<SdmSettings>,
    /// Raw GetFileSettings response, uppercase hex.
    pub raw: String,
}

impl FileSettings {
    /// The writable part of these settings, e.g. to start editing them.
    pub fn to_input(&self) -> FileSettingsInput {
        FileSettingsInput {
            comm_mode: self.comm_mode,
            access: self.access,
            sdm_enabled: self.sdm_enabled,
            sdm: self.sdm.clone(),
        }
    }
}

/// New settings for ChangeFileSettings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSettingsInput {
    /// Communication mode.
    pub comm_mode: CommMode,
    /// Access rights.
    pub access: AccessRights,
    /// Enables Secure Dynamic Messaging.
    pub sdm_enabled: bool,
    /// SDM settings, required when `sdm_enabled`.
    pub sdm: Option<SdmSettings>,
}

/// Small cursor over card data that reports truncation as a protocol error.
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    what: &'static str,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], what: &'static str) -> Self {
        Reader { data, pos: 0, what }
    }

    fn take(&mut self, n: usize, field: &str) -> AppResult<&'a [u8]> {
        let end = self.pos + n;
        if end > self.data.len() {
            return Err(AppError::protocol(format!(
                "{} is truncated: missing {field} at byte {}",
                self.what, self.pos
            )));
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self, field: &str) -> AppResult<u8> {
        Ok(self.take(1, field)?[0])
    }

    fn u16le(&mut self, field: &str) -> AppResult<u16> {
        let b = self.take(2, field)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u24le(&mut self, field: &str) -> AppResult<u32> {
        let b = self.take(3, field)?;
        Ok(u32::from(b[0]) | (u32::from(b[1]) << 8) | (u32::from(b[2]) << 16))
    }

    fn opt_u24(&mut self, present: bool, field: &str) -> AppResult<Option<u32>> {
        if present {
            self.u24le(field).map(Some)
        } else {
            Ok(None)
        }
    }
}

fn push_u24(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes()[..3]);
}

/// Decodes a GetFileSettings response (datasheet Table 73) for file `file_no`.
///
/// Trailing bytes after the last field are tolerated (they are kept in `raw`).
pub fn decode_file_settings(file_no: u8, raw: &[u8]) -> AppResult<FileSettings> {
    let mut r = Reader::new(raw, "GetFileSettings response");
    let file_type = r.u8("FileType")?;
    let option = r.u8("FileOption")?;
    let access = AccessRights::from_u16(r.u16le("AccessRights")?);
    let size = r.u24le("FileSize")?;
    let sdm_enabled = option & FILE_OPTION_SDM != 0;

    let sdm = if sdm_enabled {
        let opts = r.u8("SDMOptions")?;
        let sar = r.u16le("SDMAccessRights")?;
        let mut s = SdmSettings {
            uid_mirror: opts & SDM_OPT_UID != 0,
            read_ctr_mirror: opts & SDM_OPT_READ_CTR != 0,
            read_ctr_limit_enabled: opts & SDM_OPT_READ_CTR_LIMIT != 0,
            enc_file_data: opts & SDM_OPT_ENC_FILE_DATA != 0,
            ascii_encoding: opts & SDM_OPT_ASCII != 0,
            tt_status: opts & SDM_OPT_TT_STATUS != 0,
            meta_read: ((sar >> 12) & 0xF) as u8,
            file_read: ((sar >> 8) & 0xF) as u8,
            ctr_ret: (sar & 0xF) as u8,
            uid_offset: None,
            read_ctr_offset: None,
            picc_data_offset: None,
            tt_status_offset: None,
            mac_input_offset: None,
            enc_offset: None,
            enc_length: None,
            mac_offset: None,
            read_ctr_limit: None,
        };
        s.uid_offset = r.opt_u24(s.has_uid_offset(), "UIDOffset")?;
        s.read_ctr_offset = r.opt_u24(s.has_read_ctr_offset(), "SDMReadCtrOffset")?;
        s.picc_data_offset = r.opt_u24(s.has_picc_data_offset(), "PICCDataOffset")?;
        s.tt_status_offset = r.opt_u24(s.tt_status, "TTStatusOffset")?;
        s.mac_input_offset = r.opt_u24(s.has_mac(), "SDMMACInputOffset")?;
        s.enc_offset = r.opt_u24(s.has_enc(), "SDMENCOffset")?;
        s.enc_length = r.opt_u24(s.has_enc(), "SDMENCLength")?;
        s.mac_offset = r.opt_u24(s.has_mac(), "SDMMACOffset")?;
        s.read_ctr_limit = r.opt_u24(s.read_ctr_limit_enabled, "SDMReadCtrLimit")?;
        Some(s)
    } else {
        None
    };

    Ok(FileSettings {
        file_no,
        file_type,
        comm_mode: CommMode::from_bits(option),
        access,
        size,
        sdm_enabled,
        sdm,
        raw: hex::encode_upper(raw),
    })
}

/// Builds the command data of ChangeFileSettings (datasheet Table 69), without
/// the FileNo header byte: `FileOption || AccessRights || [SDMOptions ||
/// SDMAccessRights || offsets…]`, where each optional field is present
/// according to the datasheet rules.
///
/// The input is validated first ([`validate_file_settings_input`] without a
/// file number or size, so the size-dependent checks are left to the caller).
pub fn encode_change_file_settings(input: &FileSettingsInput) -> AppResult<Vec<u8>> {
    validate_settings_structure(input, None)?;
    let mut out = Vec::with_capacity(32);
    let mut option = input.comm_mode.bits();
    if input.sdm_enabled {
        option |= FILE_OPTION_SDM;
    }
    out.push(option);
    out.extend_from_slice(&input.access.to_bytes());

    if let (true, Some(s)) = (input.sdm_enabled, input.sdm.as_ref()) {
        out.push(s.options_byte());
        out.extend_from_slice(&s.access_u16().to_le_bytes());
        // Validation guarantees every required field is Some; `required` keeps
        // this free of unwrap anyway.
        if s.has_uid_offset() {
            push_u24(&mut out, required(s.uid_offset, "UIDOffset")?);
        }
        if s.has_read_ctr_offset() {
            push_u24(&mut out, required(s.read_ctr_offset, "SDMReadCtrOffset")?);
        }
        if s.has_picc_data_offset() {
            push_u24(&mut out, required(s.picc_data_offset, "PICCDataOffset")?);
        }
        if s.tt_status {
            push_u24(&mut out, required(s.tt_status_offset, "TTStatusOffset")?);
        }
        if s.has_mac() {
            push_u24(&mut out, required(s.mac_input_offset, "SDMMACInputOffset")?);
        }
        if s.has_enc() {
            push_u24(&mut out, required(s.enc_offset, "SDMENCOffset")?);
            push_u24(&mut out, required(s.enc_length, "SDMENCLength")?);
        }
        if s.has_mac() {
            push_u24(&mut out, required(s.mac_offset, "SDMMACOffset")?);
        }
        if s.read_ctr_limit_enabled {
            push_u24(&mut out, required(s.read_ctr_limit, "SDMReadCtrLimit")?);
        }
    }
    Ok(out)
}

fn required(v: Option<u32>, name: &str) -> AppResult<u32> {
    v.ok_or_else(|| AppError::input(format!("{name} is required by the selected SDM options")))
}

/// True when applying `input` is irreversible: the Change access condition
/// becomes `F` (never), so the file settings can never be modified again.
/// The command layer must then require the `LOCK FOREVER` confirmation.
pub fn is_irreversible(input: &FileSettingsInput) -> bool {
    input.access.change == ACCESS_NEVER
}

/// True when applying `input` makes the Change access condition free (`E`).
/// Anyone with a phone can then send ChangeFileSettings without
/// authentication, alter or disable SDM, or set Change to `F` and lock the
/// file settings forever. The command layer requires the `FREE CHANGE`
/// confirmation.
pub fn opens_change_access(input: &FileSettingsInput) -> bool {
    input.access.change == ACCESS_FREE
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

/// Validates new file settings before ChangeFileSettings.
///
/// * `file_no`: SDM can only be enabled on file 02.
/// * `file_size`: when known, every mirrored field must lie inside the file.
pub fn validate_file_settings_input(
    file_no: u8,
    input: &FileSettingsInput,
    file_size: Option<u32>,
) -> AppResult<()> {
    if file_no > 0x1F {
        return Err(AppError::input(format!(
            "File number must be 0-31; got {file_no}"
        )));
    }
    if input.sdm_enabled && file_no != 2 {
        return Err(AppError::input(format!(
            "Secure Dynamic Messaging can only be enabled on file 02 (NDEF file), not on file {file_no:02}"
        )));
    }
    validate_settings_structure(input, file_size)
}

fn validate_settings_structure(input: &FileSettingsInput, file_size: Option<u32>) -> AppResult<()> {
    input.access.validate()?;
    if input.sdm_enabled {
        let sdm = input
            .sdm
            .as_ref()
            .ok_or_else(|| AppError::input("SDM is enabled but no SDM settings were given"))?;
        validate_sdm(sdm, file_size)?;
    }
    Ok(())
}

/// A mirrored region of the file, used for overlap and bounds checks.
struct Region {
    name: &'static str,
    start: u32,
    len: u32,
}

impl Region {
    fn end(&self) -> u64 {
        u64::from(self.start) + u64::from(self.len)
    }
}

/// Validates SDM settings against the datasheet rules (Tables 69, 71 and §9.3):
/// access conditions, the PARAMETER_ERROR combinations of SDMMetaRead and
/// SDMCtrRet with the mirroring options, presence of required offsets, 24-bit ranges,
/// `SDMMACInputOffset <= SDMENCOffset`, `SDMENCOffset + SDMENCLength <= SDMMACOffset`,
/// `SDMMACInputOffset <= SDMMACOffset`, SDMENCLength a multiple of 32, no
/// overlap between mirrors and, when `file_size` is known, everything inside
/// the file.
pub fn validate_sdm(s: &SdmSettings, file_size: Option<u32>) -> AppResult<()> {
    validate_access_cond("SDMMetaRead", s.meta_read, true)?;
    validate_access_cond("SDMFileRead", s.file_read, false)?;
    validate_access_cond("SDMCtrRet", s.ctr_ret, true)?;
    if !s.ascii_encoding {
        return Err(AppError::input(
            "The NTAG 424 DNA supports only ASCII encoding for SDM: enable ASCII encoding",
        ));
    }
    // Table 71, PARAMETER_ERROR: the tag refuses these combinations, and the
    // error would also end the authenticated session.
    if s.meta_read != ACCESS_NEVER && !s.uid_mirror && !s.read_ctr_mirror {
        return Err(AppError::input(
            "SDMMetaRead must be Never (F) when neither UID nor SDMReadCtr mirroring is enabled",
        ));
    }
    if s.meta_read == ACCESS_NEVER && s.uid_mirror {
        return Err(AppError::input(
            "UID mirroring needs SDMMetaRead set to Free (E, plain UID) or a key 0-4 (encrypted PICCData), not Never (F)",
        ));
    }
    if s.ctr_ret != ACCESS_NEVER && !s.read_ctr_mirror {
        return Err(AppError::input(
            "SDMCtrRet must be Never (F) when SDMReadCtr is disabled",
        ));
    }

    let check24 = |v: Option<u32>, name: &str| -> AppResult<()> {
        match v {
            Some(x) if x > MAX_U24 => Err(AppError::input(format!(
                "{name} must fit in 3 bytes (0-16777215); got {x}"
            ))),
            _ => Ok(()),
        }
    };
    check24(s.uid_offset, "UIDOffset")?;
    check24(s.read_ctr_offset, "SDMReadCtrOffset")?;
    check24(s.picc_data_offset, "PICCDataOffset")?;
    check24(s.tt_status_offset, "TTStatusOffset")?;
    check24(s.mac_input_offset, "SDMMACInputOffset")?;
    check24(s.enc_offset, "SDMENCOffset")?;
    check24(s.enc_length, "SDMENCLength")?;
    check24(s.mac_offset, "SDMMACOffset")?;
    check24(s.read_ctr_limit, "SDMReadCtrLimit")?;

    let mut regions: Vec<Region> = Vec::new();

    if s.has_uid_offset() {
        let o = required(s.uid_offset, "UIDOffset")?;
        regions.push(Region {
            name: "UID mirror",
            start: o,
            len: UID_ASCII_LEN,
        });
    }
    if s.has_read_ctr_offset() {
        let o = required(s.read_ctr_offset, "SDMReadCtrOffset")?;
        if o != NO_MIRROR_OFFSET {
            regions.push(Region {
                name: "SDMReadCtr mirror",
                start: o,
                len: READ_CTR_ASCII_LEN,
            });
        }
    }
    if s.has_picc_data_offset() {
        let o = required(s.picc_data_offset, "PICCDataOffset")?;
        regions.push(Region {
            name: "PICCData mirror",
            start: o,
            len: PICC_DATA_ASCII_LEN,
        });
    }

    // NT4H2421Tx Table 71: TTStatus may not overlap UID, SDMReadCtr, PICCData
    // or SDMMAC; inside SDMENCFileData both bytes must be in the plaintext half.
    let tt = if s.tt_status {
        Some(required(s.tt_status_offset, "TTStatusOffset")?)
    } else {
        None
    };
    if let Some(o) = tt {
        regions.push(Region {
            name: "TTStatus mirror",
            start: o,
            len: TT_STATUS_LEN,
        });
    }

    if s.enc_file_data && !s.has_mac() {
        return Err(AppError::input(
            "SDMENCFileData needs an SDMFileRead key (0-4): encrypted file data is always MACed",
        ));
    }
    if s.enc_file_data && !(s.uid_mirror && s.read_ctr_mirror && s.meta_read != ACCESS_NEVER) {
        return Err(AppError::input(
            "SDMENCFileData requires both UID and SDMReadCtr mirroring (plain or inside PICCData)",
        ));
    }

    if s.has_mac() {
        let mac_input = required(s.mac_input_offset, "SDMMACInputOffset")?;
        let mac = required(s.mac_offset, "SDMMACOffset")?;
        if mac_input > mac {
            return Err(AppError::input(format!(
                "SDMMACInputOffset ({mac_input}) must be less than or equal to SDMMACOffset ({mac})"
            )));
        }
        if s.has_enc() {
            let enc = required(s.enc_offset, "SDMENCOffset")?;
            let len = required(s.enc_length, "SDMENCLength")?;
            if len < 32 || !len.is_multiple_of(32) {
                return Err(AppError::input(format!(
                    "SDMENCLength must be a non-zero multiple of 32; got {len}"
                )));
            }
            if enc < mac_input {
                return Err(AppError::input(format!(
                    "SDMENCOffset ({enc}) must not be before SDMMACInputOffset ({mac_input}): the MAC must cover the encrypted data"
                )));
            }
            if u64::from(enc) + u64::from(len) > u64::from(mac) {
                return Err(AppError::input(format!(
                    "SDMENCOffset + SDMENCLength ({}) must not be after SDMMACOffset ({mac})",
                    u64::from(enc) + u64::from(len)
                )));
            }
            if let Some(o) = tt {
                let (o, enc, len) = (u64::from(o), u64::from(enc), u64::from(len));
                let overlaps = o + u64::from(TT_STATUS_LEN) > enc && o < enc + len;
                if overlaps && !(o >= enc && o + u64::from(TT_STATUS_LEN) <= enc + len / 2) {
                    return Err(AppError::input(format!(
                        "TTStatusOffset ({o}) must be outside SDMENCFileData or with both bytes in its plaintext half ({enc}..{})",
                        enc + len / 2
                    )));
                }
                // Encrypted TTStatus is part of SDMENCFileData, not a separate region.
                if overlaps {
                    regions.retain(|r| r.name != "TTStatus mirror");
                }
            }
            regions.push(Region {
                name: "SDMENCFileData",
                start: enc,
                len,
            });
        }
        regions.push(Region {
            name: "SDMMAC mirror",
            start: mac,
            len: MAC_ASCII_LEN,
        });
        if let Some(size) = file_size
            && mac_input > size
        {
            return Err(AppError::input(format!(
                "SDMMACInputOffset ({mac_input}) is outside the file ({size} bytes)"
            )));
        }
    }

    if s.read_ctr_limit_enabled {
        required(s.read_ctr_limit, "SDMReadCtrLimit")?;
    }

    for (i, a) in regions.iter().enumerate() {
        for b in &regions[i + 1..] {
            let disjoint = a.end() <= u64::from(b.start) || b.end() <= u64::from(a.start);
            if !disjoint {
                return Err(AppError::input(format!(
                    "{} (offset {}, {} bytes) overlaps {} (offset {}, {} bytes)",
                    a.name, a.start, a.len, b.name, b.start, b.len
                )));
            }
        }
        if let Some(size) = file_size
            && a.end() > u64::from(size)
        {
            return Err(AppError::input(format!(
                "{} (offset {}, {} bytes) does not fit in the file ({size} bytes)",
                a.name, a.start, a.len
            )));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tag Tamper (NT4H2421Tx)
// ---------------------------------------------------------------------------

/// One Tag Tamper status byte (NT4H2421Tx §10.2): ASCII `C`, `O` or `I`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TtState {
    /// `43h` 'C': the loop is (was) closed.
    Close,
    /// `4Fh` 'O': the loop is (was) open.
    Open,
    /// `49h` 'I': the feature is not enabled, no measurement.
    Invalid,
    /// Any other byte (e.g. a link edited by hand).
    Unknown,
}

impl TtState {
    pub fn from_byte(b: u8) -> Self {
        match b {
            b'C' => TtState::Close,
            b'O' => TtState::Open,
            b'I' => TtState::Invalid,
            _ => TtState::Unknown,
        }
    }
}

/// `TTPermStatus || TTCurrStatus`, from GetTTStatus or a SUN mirror.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TtStatus {
    /// Permanent status: `Open` once the loop was ever seen open.
    pub perm: TtState,
    /// Status measured now.
    pub curr: TtState,
    /// The two bytes, uppercase hex.
    pub raw: String,
}

impl TtStatus {
    pub fn from_bytes(b: [u8; 2]) -> Self {
        TtStatus {
            perm: TtState::from_byte(b[0]),
            curr: TtState::from_byte(b[1]),
            raw: hex::encode_upper(b),
        }
    }
}

// ---------------------------------------------------------------------------
// GetVersion
// ---------------------------------------------------------------------------

/// Decoded GetVersion response (datasheet Tables 54, 56, 58).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    /// Hardware vendor ID (`0x04` = NXP).
    pub vendor_id: u8,
    /// Hardware type (`0x04` = NTAG).
    pub hw_type: u8,
    /// Hardware subtype.
    pub hw_sub_type: u8,
    /// Hardware major version.
    pub hw_major: u8,
    /// Hardware minor version.
    pub hw_minor: u8,
    /// Hardware storage size code.
    pub hw_storage_size: u8,
    /// Hardware protocol type (`0x05` = ISO/IEC 14443-4).
    pub hw_protocol: u8,
    /// Software type.
    pub sw_type: u8,
    /// Software subtype.
    pub sw_sub_type: u8,
    /// Software major version.
    pub sw_major: u8,
    /// Software minor version.
    pub sw_minor: u8,
    /// Software storage size code.
    pub sw_storage_size: u8,
    /// Software protocol type.
    pub sw_protocol: u8,
    /// UID, `None` when all zero (Random ID enabled).
    pub uid: Option<String>,
    /// Production batch number: 4 bytes plus the high nibble of the fifth
    /// (the low nibble, part of FabKey, is cleared), uppercase hex.
    pub batch_no: String,
    /// FabKey (5 bits).
    pub fab_key: u8,
    /// Calendar week of production, decoded from BCD.
    pub production_week: u8,
    /// Year of production, full year (e.g. 2023), decoded from BCD.
    pub production_year: u16,
    /// Product name derived from HW type and subtype.
    pub product_name: String,
    /// Raw concatenated response (28 or 29 bytes), uppercase hex.
    pub raw: String,
}

/// Decodes a BCD byte; falls back to the binary value if a nibble is not a digit.
fn bcd(b: u8) -> u8 {
    let (hi, lo) = (b >> 4, b & 0x0F);
    if hi <= 9 && lo <= 9 { hi * 10 + lo } else { b }
}

/// Product name from the hardware type and subtype.
pub fn product_name(hw_type: u8, hw_sub_type: u8) -> &'static str {
    if hw_type != 0x04 {
        return "Unknown";
    }
    match hw_sub_type & 0x0F {
        0x02 => "NTAG 424 DNA",
        0x08 => "NTAG 424 DNA TagTamper",
        _ => "Unknown",
    }
}

/// Decodes the concatenated three GetVersion frames (28 bytes, or 29 with the
/// optional FabKeyID).
pub fn decode_version(raw: &[u8]) -> AppResult<VersionInfo> {
    if raw.len() < 28 {
        return Err(AppError::protocol(format!(
            "GetVersion response must be at least 28 bytes; got {}",
            raw.len()
        )));
    }
    let uid = &raw[14..21];
    let fab_key = ((raw[25] & 0x0F) << 1) | (raw[26] >> 7);
    let mut batch = raw[21..26].to_vec();
    batch[4] &= 0xF0;
    Ok(VersionInfo {
        vendor_id: raw[0],
        hw_type: raw[1],
        hw_sub_type: raw[2],
        hw_major: raw[3],
        hw_minor: raw[4],
        hw_storage_size: raw[5],
        hw_protocol: raw[6],
        sw_type: raw[8],
        sw_sub_type: raw[9],
        sw_major: raw[10],
        sw_minor: raw[11],
        sw_storage_size: raw[12],
        sw_protocol: raw[13],
        uid: if uid.iter().all(|&b| b == 0) {
            None
        } else {
            Some(hex::encode_upper(uid))
        },
        batch_no: hex::encode_upper(&batch),
        fab_key,
        production_week: bcd(raw[26] & 0x7F),
        production_year: 2000 + u16::from(bcd(raw[27])),
        product_name: product_name(raw[1], raw[2]).to_string(),
        raw: hex::encode_upper(raw),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> Vec<u8> {
        hex::decode(s.replace(' ', "")).unwrap()
    }

    /// GetFileSettings of file 02 read from a real tag configured for SUN.
    const REAL_FILE2: &str = "0040E0EE000100C1FE01140000370000370000";

    #[test]
    fn encode_real_file2_round_trip() {
        let fs = decode_file_settings(2, &h(REAL_FILE2)).unwrap();
        let data = encode_change_file_settings(&fs.to_input()).unwrap();
        // ChangeFileSettings data = GetFileSettings without FileType and FileSize.
        assert_eq!(hex::encode_upper(&data), "40E0EEC1FE01140000370000370000");
    }

    #[test]
    fn irreversible_when_change_is_never() {
        let mut i = FileSettingsInput {
            comm_mode: CommMode::Plain,
            access: AccessRights {
                read: 0xE,
                write: 0xE,
                read_write: 0xE,
                change: 0,
            },
            sdm_enabled: false,
            sdm: None,
        };
        assert!(!is_irreversible(&i));
        i.access.read = 0xF;
        assert!(!is_irreversible(&i));
        i.access.change = 0xF;
        assert!(is_irreversible(&i));
    }
}
