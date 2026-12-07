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
/// SDMOptions bit 0: ASCII encoding.
const SDM_OPT_ASCII: u8 = 0x01;

// ---------------------------------------------------------------------------
// Communication mode
// ---------------------------------------------------------------------------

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
            meta_read: ((sar >> 12) & 0xF) as u8,
            file_read: ((sar >> 8) & 0xF) as u8,
            ctr_ret: (sar & 0xF) as u8,
            uid_offset: None,
            read_ctr_offset: None,
            picc_data_offset: None,
            mac_input_offset: None,
            enc_offset: None,
            enc_length: None,
            mac_offset: None,
            read_ctr_limit: None,
        };
        s.uid_offset = r.opt_u24(s.has_uid_offset(), "UIDOffset")?;
        s.read_ctr_offset = r.opt_u24(s.has_read_ctr_offset(), "SDMReadCtrOffset")?;
        s.picc_data_offset = r.opt_u24(s.has_picc_data_offset(), "PICCDataOffset")?;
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
    fn decode_real_file2_settings() {
        let fs = decode_file_settings(2, &h(REAL_FILE2)).unwrap();
        assert_eq!(fs.file_no, 2);
        assert_eq!(fs.file_type, 0);
        assert_eq!(fs.comm_mode, CommMode::Plain);
        assert_eq!(fs.access.to_u16(), 0xEEE0);
        assert_eq!(
            fs.access,
            AccessRights {
                read: 0xE,
                write: 0xE,
                read_write: 0xE,
                change: 0
            }
        );
        assert_eq!(fs.size, 256);
        assert!(fs.sdm_enabled);
        let s = fs.sdm.as_ref().unwrap();
        assert_eq!(s.options_byte(), 0xC1);
        assert!(s.uid_mirror && s.read_ctr_mirror && s.ascii_encoding);
        assert!(!s.enc_file_data && !s.read_ctr_limit_enabled);
        assert_eq!((s.meta_read, s.file_read, s.ctr_ret), (0, 1, 0xE));
        assert_eq!(s.uid_offset, None);
        assert_eq!(s.read_ctr_offset, None);
        assert_eq!(s.picc_data_offset, Some(20));
        assert_eq!(s.mac_input_offset, Some(55));
        assert_eq!(s.mac_offset, Some(55));
        assert_eq!(s.enc_offset, None);
        assert_eq!(fs.raw, REAL_FILE2);
        validate_file_settings_input(2, &fs.to_input(), Some(fs.size)).unwrap();
    }

    #[test]
    fn encode_real_file2_round_trip() {
        let fs = decode_file_settings(2, &h(REAL_FILE2)).unwrap();
        let data = encode_change_file_settings(&fs.to_input()).unwrap();
        // ChangeFileSettings data = GetFileSettings without FileType and FileSize.
        assert_eq!(hex::encode_upper(&data), "40E0EEC1FE01140000370000370000");
    }

    #[test]
    fn json_shape_matches_types_ts() {
        let fs = decode_file_settings(2, &h(REAL_FILE2)).unwrap();
        let v = serde_json::to_value(&fs).unwrap();
        assert_eq!(v["commMode"], "plain");
        assert_eq!(v["access"]["readWrite"], 14);
        assert_eq!(v["sdmEnabled"], true);
        assert_eq!(v["sdm"]["piccDataOffset"], 20);
        assert_eq!(v["sdm"]["macInputOffset"], 55);
        assert!(v["sdm"]["uidOffset"].is_null());
        let back: FileSettings = serde_json::from_value(v).unwrap();
        assert_eq!(back, fs);
        let m: CommMode = serde_json::from_str("\"full\"").unwrap();
        assert_eq!(m, CommMode::Full);
    }

    #[test]
    fn plain_file_without_sdm() {
        // File 03 default: Full, Read 2, Write 3, ReadWrite 3, Change 0, 128 bytes.
        let fs = decode_file_settings(3, &h("00033023800000")).unwrap();
        assert_eq!(fs.comm_mode, CommMode::Full);
        assert_eq!(
            fs.access,
            AccessRights {
                read: 2,
                write: 3,
                read_write: 3,
                change: 0
            }
        );
        assert_eq!(fs.size, 128);
        assert!(!fs.sdm_enabled && fs.sdm.is_none());
        assert_eq!(
            hex::encode_upper(encode_change_file_settings(&fs.to_input()).unwrap()),
            "033023"
        );
    }

    fn full_sdm() -> SdmSettings {
        SdmSettings {
            uid_mirror: true,
            read_ctr_mirror: true,
            read_ctr_limit_enabled: true,
            enc_file_data: true,
            ascii_encoding: true,
            meta_read: 0xE,
            file_read: 3,
            ctr_ret: 1,
            uid_offset: Some(10),
            read_ctr_offset: Some(25),
            picc_data_offset: None,
            mac_input_offset: Some(10),
            enc_offset: Some(40),
            enc_length: Some(64),
            mac_offset: Some(110),
            read_ctr_limit: Some(0x123456),
        }
    }

    #[test]
    fn round_trip_all_optional_fields() {
        let input = FileSettingsInput {
            comm_mode: CommMode::Mac,
            access: AccessRights {
                read: 0xE,
                write: 1,
                read_write: 2,
                change: 0,
            },
            sdm_enabled: true,
            sdm: Some(full_sdm()),
        };
        let data = encode_change_file_settings(&input).unwrap();
        assert_eq!(
            hex::encode_upper(&data),
            "4120E1F1F1E30A0000190000 0A0000 280000 400000 6E0000 563412".replace(' ', "")
        );
        // GetFileSettings = FileType || FileOption || AR || FileSize || SDM part.
        let mut resp = vec![0x00];
        resp.extend_from_slice(&data[..3]);
        resp.extend_from_slice(&[0x00, 0x01, 0x00]);
        resp.extend_from_slice(&data[3..]);
        let fs = decode_file_settings(2, &resp).unwrap();
        assert_eq!(fs.to_input(), input);
    }

    #[test]
    fn truncated_settings_are_protocol_errors() {
        let e = decode_file_settings(2, &h("0040E0EE000100C1FE011400003700")).unwrap_err();
        assert_eq!(e.code(), "protocol");
        assert!(e.to_string().contains("SDMMACInputOffset"));
        assert!(decode_file_settings(2, &h("0040E0")).is_err());
    }

    #[test]
    fn validation_rules() {
        let base = || FileSettingsInput {
            comm_mode: CommMode::Plain,
            access: AccessRights {
                read: 0xE,
                write: 0,
                read_write: 0,
                change: 0,
            },
            sdm_enabled: true,
            sdm: Some(full_sdm()),
        };
        validate_file_settings_input(2, &base(), Some(256)).unwrap();
        assert!(validate_file_settings_input(3, &base(), None).is_err());
        assert!(validate_file_settings_input(2, &base(), Some(100)).is_err());

        let with = |f: &dyn Fn(&mut SdmSettings)| {
            let mut i = base();
            f(i.sdm.as_mut().unwrap());
            validate_file_settings_input(2, &i, Some(256))
        };
        assert!(with(&|s| s.enc_length = Some(48)).is_err());
        assert!(with(&|s| s.mac_input_offset = Some(120)).is_err());
        assert!(with(&|s| s.mac_input_offset = Some(41)).is_err()); // after ENC start
        assert!(with(&|s| s.mac_offset = Some(100)).is_err()); // before ENC end
        assert!(with(&|s| s.read_ctr_offset = Some(20)).is_err()); // overlaps UID
        assert!(with(&|s| s.read_ctr_offset = Some(NO_MIRROR_OFFSET)).is_ok());
        assert!(with(&|s| s.uid_offset = None).is_err());
        assert!(with(&|s| s.file_read = 0xE).is_err());
        assert!(with(&|s| s.meta_read = 7).is_err());
        assert!(with(&|s| s.ascii_encoding = false).is_err());
        assert!(with(&|s| s.read_ctr_limit = None).is_err());
        assert!(with(&|s| s.uid_mirror = false).is_err()); // ENC needs UID and counter
        assert!(with(&|s| s.read_ctr_limit = Some(0x0100_0000)).is_err());

        let mut i = base();
        i.access.write = 9;
        assert_eq!(
            validate_file_settings_input(2, &i, None)
                .unwrap_err()
                .code(),
            "input"
        );
        let mut i = base();
        i.sdm = None;
        assert!(encode_change_file_settings(&i).is_err());
    }

    /// Datasheet Table 71 (ChangeFileSettings, PARAMETER_ERROR 9Eh).
    #[test]
    fn table71_meta_read_and_ctr_ret_rules() {
        let input = |s: SdmSettings| FileSettingsInput {
            comm_mode: CommMode::Plain,
            access: AccessRights {
                read: 0xE,
                write: 0,
                read_write: 0,
                change: 0,
            },
            sdm_enabled: true,
            sdm: Some(s),
        };
        // MAC-only template: no UID, no counter.
        let mac_only = SdmSettings {
            uid_mirror: false,
            read_ctr_mirror: false,
            read_ctr_limit_enabled: false,
            enc_file_data: false,
            ascii_encoding: true,
            meta_read: 0xF,
            file_read: 2,
            ctr_ret: 0xF,
            uid_offset: None,
            read_ctr_offset: None,
            picc_data_offset: None,
            mac_input_offset: Some(7),
            enc_offset: None,
            enc_length: None,
            mac_offset: Some(30),
            read_ctr_limit: None,
        };
        validate_file_settings_input(2, &input(mac_only.clone()), Some(256)).unwrap();

        // SDMMetaRead != F while both UID and SDMReadCtr mirroring are disabled.
        let s = SdmSettings {
            meta_read: 1,
            ..mac_only.clone()
        };
        let e = validate_file_settings_input(2, &input(s), Some(256)).unwrap_err();
        assert_eq!(e.code(), "input");
        assert!(e.to_string().contains("SDMMetaRead"));

        // SDMMetaRead = F while enabling UID mirroring.
        let s = SdmSettings {
            uid_mirror: true,
            ..mac_only.clone()
        };
        let e = validate_file_settings_input(2, &input(s), Some(256)).unwrap_err();
        assert!(e.to_string().contains("UID mirroring"));

        // SDMCtrRet != F while SDMReadCtr is disabled (UID-only, plain).
        let s = SdmSettings {
            uid_mirror: true,
            meta_read: 0xE,
            ctr_ret: 0xE,
            uid_offset: Some(60),
            ..mac_only.clone()
        };
        let e = validate_file_settings_input(2, &input(s.clone()), Some(256)).unwrap_err();
        assert!(e.to_string().contains("SDMCtrRet"));
        let s = SdmSettings { ctr_ret: 0xF, ..s };
        validate_file_settings_input(2, &input(s), Some(256)).unwrap();
    }

    #[test]
    fn free_change_access_is_dangerous() {
        let mut i = FileSettingsInput {
            comm_mode: CommMode::Plain,
            access: AccessRights {
                read: 0xE,
                write: 0,
                read_write: 0,
                change: 0,
            },
            sdm_enabled: false,
            sdm: None,
        };
        assert!(!opens_change_access(&i));
        i.access.change = ACCESS_FREE;
        assert!(opens_change_access(&i));
        assert!(!is_irreversible(&i));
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

    #[test]
    fn access_rights_bytes() {
        let ar = AccessRights::from_bytes([0xE0, 0xEE]);
        assert_eq!(
            ar,
            AccessRights {
                read: 0xE,
                write: 0xE,
                read_write: 0xE,
                change: 0
            }
        );
        assert_eq!(ar.to_bytes(), [0xE0, 0xEE]);
        assert_eq!(describe_access_cond(3), "key 3");
        assert_eq!(describe_access_cond(0xE), "free");
        assert_eq!(describe_access_cond(0xF), "never");
    }

    // AN12196 Rev 2.0 §5.5, Table 12/13: GetVersion of a sample tag.
    #[test]
    fn decode_version_an12196() {
        let raw = h("04040830001105 04040201011105 04968CAA5C5E80 CD65935D40 21 18");
        let v = decode_version(&raw).unwrap();
        assert_eq!((v.vendor_id, v.hw_type, v.hw_sub_type), (4, 4, 8));
        assert_eq!(
            (v.hw_major, v.hw_minor, v.hw_storage_size, v.hw_protocol),
            (0x30, 0, 0x11, 5)
        );
        assert_eq!(
            (v.sw_type, v.sw_sub_type, v.sw_major, v.sw_minor),
            (4, 2, 1, 1)
        );
        assert_eq!(v.uid.as_deref(), Some("04968CAA5C5E80"));
        assert_eq!(v.batch_no, "CD65935D40");
        assert_eq!(v.fab_key, 0);
        assert_eq!(v.production_week, 21);
        assert_eq!(v.production_year, 2018);
        assert_eq!(v.product_name, "NTAG 424 DNA TagTamper");
        assert_eq!(v.raw.len(), 56);
    }

    #[test]
    fn decode_version_random_id_and_names() {
        let raw = h("04040230001105 04040201021105 00000000000000 1122334455 52 23 1F");
        let v = decode_version(&raw).unwrap();
        assert_eq!(v.uid, None);
        assert_eq!(v.product_name, "NTAG 424 DNA");
        assert_eq!(v.batch_no, "1122334450");
        assert_eq!(v.fab_key, 0x0A);
        assert_eq!(v.production_week, 52);
        assert_eq!(v.production_year, 2023);
        assert_eq!(product_name(0x04, 0x05), "Unknown");
        assert_eq!(product_name(0x01, 0x02), "Unknown");
        assert!(decode_version(&raw[..27]).is_err());
    }
}
