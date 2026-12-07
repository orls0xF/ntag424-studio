//! Secure Unique NFC (SUN) messages: template builder and offline verifier.
//!
//! The template builder turns a URL with tokens into the content of the T4T
//! NDEF file (file 02) and the matching SDM settings for ChangeFileSettings.
//! The verifier takes a URL produced by the tag, rebuilds the NDEF file exactly
//! as the builder lays it out, reads the mirrored fields at the configured
//! offsets and checks them (datasheet §9.3, AN12196 §3).
//!
//! Layout of the file for a single URI record:
//!
//! ```text
//! NLEN(2) | flags | type len | payload len (1 or 4) | 'U' | prefix code | URL text…
//! ```
//!
//! so with a short record the URL text (after the abbreviated prefix such as
//! `https://`) starts at file offset 7. Only AES mode is supported (not LRP).

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::ntag::crypto::{Key16, ZERO_IV, aes_cbc_decrypt, aes_ecb_encrypt_block, cmac, cmac_t};
use crate::ntag::model::{
    ACCESS_FREE, ACCESS_NEVER, AccessRights, CommMode, FileSettingsInput, MAC_ASCII_LEN,
    MAX_KEY_NO, MAX_U24, NO_MIRROR_OFFSET, PICC_DATA_ASCII_LEN, READ_CTR_ASCII_LEN, SdmSettings,
    UID_ASCII_LEN, validate_file_settings_input,
};
use crate::ntag::ndef::{
    NDEF_FILE_SIZE, record_header_len, split_uri_prefix, t4t_wrap, uri_payload,
};

/// SV2 label and constants for the SDM MAC session key (`3C C3 00 01 00 80`).
const SV2_PREFIX: [u8; 6] = [0x3C, 0xC3, 0x00, 0x01, 0x00, 0x80];
/// SV1 label and constants for the SDM ENC session key (`C3 3C 00 01 00 80`).
const SV1_PREFIX: [u8; 6] = [0xC3, 0x3C, 0x00, 0x01, 0x00, 0x80];

// ---------------------------------------------------------------------------
// Public types (mirror src/lib/types.ts)
// ---------------------------------------------------------------------------

/// Input of the template builder.
///
/// `url_template` tokens: `{PICC}` encrypted PICCData (32 hex), `{UID}` plain
/// UID (14 hex), `{CTR}` plain read counter (6 hex), `{ENC:n}` encrypted file
/// data (n hex chars, n a multiple of 32), `{MAC}` SDMMAC (16 hex), and
/// `{MACSTART}` a zero-width marker where the MAC input starts (default: the
/// first byte of the URL text after the abbreviated URI prefix).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SunTemplateInput {
    /// URL with tokens.
    pub url_template: String,
    /// SDMMetaRead key (0-4), used when `{PICC}` is present.
    pub meta_read_key: u8,
    /// SDMFileRead key (0-4), used when `{MAC}` is present.
    pub file_read_key: u8,
    /// SDMCtrRet access condition (0-4, E, F).
    pub ctr_ret_key: u8,
    /// Optional SDMReadCtrLimit.
    pub read_ctr_limit: Option<u32>,
    /// Access rights to apply to file 02.
    pub access: AccessRights,
    /// Communication mode to apply to file 02.
    pub comm_mode: CommMode,
}

/// [`SunOffset::name`] of the URL text after the abbreviated URI prefix.
pub const OFFSET_URI_TEXT: &str = "URIText";
/// [`SunOffset::name`] of the encrypted PICCData mirror.
pub const OFFSET_PICC_DATA: &str = "PICCData";
/// [`SunOffset::name`] of the plain UID mirror.
pub const OFFSET_UID: &str = "UID";
/// [`SunOffset::name`] of the plain SDMReadCtr mirror.
pub const OFFSET_READ_CTR: &str = "SDMReadCtr";
/// [`SunOffset::name`] of the SDMENCFileData region.
pub const OFFSET_ENC_FILE_DATA: &str = "SDMENCFileData";
/// [`SunOffset::name`] of the bytes covered by SDMMAC (may be empty).
pub const OFFSET_MAC_INPUT: &str = "SDMMACInput";
/// [`SunOffset::name`] of the SDMMAC mirror.
pub const OFFSET_MAC: &str = "SDMMAC";

/// A named region of the NDEF file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SunOffset {
    /// Field name: one of the `OFFSET_*` constants (`SunOffsetName` in types.ts).
    pub name: String,
    /// Offset in the file (including NLEN).
    pub offset: u32,
    /// Length in bytes.
    pub length: u32,
}

/// Result of the template builder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SunTemplate {
    /// The URL as stored on the tag, with `0` placeholders.
    pub url_preview: String,
    /// Full T4T NDEF file content to write (NLEN + message), uppercase hex.
    pub ndef_file_hex: String,
    /// Length of the NDEF file content in bytes.
    pub file_length: u32,
    /// Settings ready for ChangeFileSettings on file 02.
    pub settings: FileSettingsInput,
    /// Positions of the mirrored fields.
    pub offsets: Vec<SunOffset>,
    /// Advice about weak or risky choices.
    pub warnings: Vec<String>,
}

/// Verification input with key bytes already resolved by the command layer
/// (the UI sends key references, see `SunVerifyInput` in types.ts).
#[derive(Debug, Clone, Copy)]
pub struct SunVerifyRequest<'a> {
    /// URL produced by the tag.
    pub url: &'a str,
    /// SDM settings as configured on the tag.
    pub sdm: &'a SdmSettings,
    /// SDMMetaRead key, needed for encrypted PICCData.
    pub meta_read_key: Option<&'a Key16>,
    /// SDMFileRead key, needed for SDMMAC and SDMENCFileData.
    pub file_read_key: Option<&'a Key16>,
    /// Last accepted counter, for the replay check.
    pub last_counter: Option<u32>,
}

/// Overall verdict of a SUN verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SunVerdict {
    /// The SDMMAC is correct and the counter (if known) is fresh.
    Valid,
    /// A check failed (bad MAC, bad PICCDataTag, malformed field).
    Invalid,
    /// The SDMMAC is correct but the counter is not greater than the last accepted one.
    Replay,
    /// Something needed is missing (key, offset, MAC) so authenticity is not established.
    Incomplete,
}

/// Result of a SUN verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SunVerifyResult {
    /// Decrypted PICCDataTag (encrypted PICCData only).
    pub picc_data_tag: Option<u8>,
    /// UID, uppercase hex.
    pub uid: Option<String>,
    /// SDMReadCtr.
    pub counter: Option<u32>,
    /// MAC input as text (`file[SDMMACInputOffset..SDMMACOffset]`).
    pub mac_input: String,
    /// SDMMAC computed here, uppercase hex.
    pub mac_expected: Option<String>,
    /// SDMMAC found in the URL.
    pub mac_received: Option<String>,
    /// Whether the two MACs match.
    pub mac_valid: Option<bool>,
    /// Decrypted SDMENCFileData, uppercase hex.
    pub enc_plain_hex: Option<String>,
    /// Whether the counter is greater than `last_counter`.
    pub counter_fresh: Option<bool>,
    /// Overall verdict.
    pub verdict: SunVerdict,
    /// Explanations, in order.
    pub notes: Vec<String>,
}

// ---------------------------------------------------------------------------
// NDEF file layout shared by builder and verifier
// ---------------------------------------------------------------------------

/// The T4T file holding one URI record, plus where the URL text starts.
struct UriFile {
    /// `NLEN || message`.
    bytes: Vec<u8>,
    /// Length of the abbreviated URI prefix in the URL string.
    prefix_len: usize,
    /// File offset of the first URL byte after the prefix.
    text_start: usize,
}

impl UriFile {
    /// File offset of the byte at `url_pos` in the full URL string.
    fn file_offset(&self, url_pos: usize) -> usize {
        self.text_start + (url_pos - self.prefix_len)
    }
}

/// Builds the T4T file for a single URI record, as written by the builder.
fn build_uri_file(url: &str) -> AppResult<UriFile> {
    let payload = uri_payload(url);
    let (_, rest) = split_uri_prefix(url);
    let prefix_len = url.len() - rest.len();
    let mut message = Vec::with_capacity(payload.len() + 6);
    let short = payload.len() <= 255;
    message.push(if short { 0xD1 } else { 0xC1 }); // MB | ME | [SR] | TNF well-known
    message.push(0x01);
    if short {
        message.push(payload.len() as u8);
    } else {
        let len = u32::try_from(payload.len()).map_err(|_| AppError::input("URL is too long"))?;
        message.extend_from_slice(&len.to_be_bytes());
    }
    message.push(b'U');
    message.extend_from_slice(&payload);
    let bytes = t4t_wrap(&message)?;
    let text_start = 2 + record_header_len(1, payload.len()) + 1;
    Ok(UriFile {
        bytes,
        prefix_len,
        text_start,
    })
}

// ---------------------------------------------------------------------------
// Template builder
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Picc,
    Uid,
    Ctr,
    Enc(u32),
    Mac,
    MacStart,
}

impl Token {
    fn placeholder_len(self) -> u32 {
        match self {
            Token::Picc => PICC_DATA_ASCII_LEN,
            Token::Uid => UID_ASCII_LEN,
            Token::Ctr => READ_CTR_ASCII_LEN,
            Token::Enc(n) => n,
            Token::Mac => MAC_ASCII_LEN,
            Token::MacStart => 0,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Token::Picc => "{PICC}",
            Token::Uid => "{UID}",
            Token::Ctr => "{CTR}",
            Token::Enc(_) => "{ENC:n}",
            Token::Mac => "{MAC}",
            Token::MacStart => "{MACSTART}",
        }
    }
}

fn parse_token(name: &str) -> AppResult<Token> {
    match name {
        "PICC" => Ok(Token::Picc),
        "UID" => Ok(Token::Uid),
        "CTR" => Ok(Token::Ctr),
        "MAC" => Ok(Token::Mac),
        "MACSTART" => Ok(Token::MacStart),
        _ => {
            if let Some(n) = name.strip_prefix("ENC:") {
                let n: u32 = n.trim().parse().map_err(|_| {
                    AppError::input(format!(
                        "{{ENC:n}} needs a number of hex characters; got {{{name}}}"
                    ))
                })?;
                if n == 0 || !n.is_multiple_of(32) {
                    return Err(AppError::input(format!(
                        "{{ENC:n}} length must be a non-zero multiple of 32 hex characters; got {n}"
                    )));
                }
                Ok(Token::Enc(n))
            } else {
                Err(AppError::input(format!(
                    "Unknown token {{{name}}}: use {{PICC}}, {{UID}}, {{CTR}}, {{ENC:n}}, {{MAC}} or {{MACSTART}}"
                )))
            }
        }
    }
}

/// Expands the template: returns the URL with `0` placeholders and each
/// token with its byte position in that URL.
fn expand_template(template: &str) -> AppResult<(String, Vec<(Token, usize)>)> {
    let mut url = String::with_capacity(template.len() + 64);
    let mut tokens: Vec<(Token, usize)> = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        url.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after
            .find('}')
            .ok_or_else(|| AppError::input("Unclosed '{' in the URL template"))?;
        let tok = parse_token(after[..close].trim())?;
        let same_kind = |t: &Token| std::mem::discriminant(t) == std::mem::discriminant(&tok);
        if tokens.iter().any(|(t, _)| same_kind(t)) {
            return Err(AppError::input(format!(
                "Token {} appears more than once",
                tok.label()
            )));
        }
        tokens.push((tok, url.len()));
        url.extend(std::iter::repeat_n('0', tok.placeholder_len() as usize));
        rest = &after[close + 1..];
    }
    url.push_str(rest);
    Ok((url, tokens))
}

fn check_key(name: &str, k: u8) -> AppResult<()> {
    if k <= MAX_KEY_NO {
        Ok(())
    } else {
        Err(AppError::input(format!(
            "{name} must be an application key number 0-4; got {k}"
        )))
    }
}

fn to_u24(v: usize) -> AppResult<u32> {
    u32::try_from(v)
        .ok()
        .filter(|&x| x <= MAX_U24)
        .ok_or_else(|| AppError::input("Offset does not fit in 3 bytes"))
}

/// Builds the NDEF file content and SDM settings for a SUN URL template.
pub fn build_template(input: &SunTemplateInput) -> AppResult<SunTemplate> {
    let template = input.url_template.trim();
    if template.is_empty() {
        return Err(AppError::input("The URL template is empty"));
    }
    let (url, tokens) = expand_template(template)?;
    let pos = |kind: fn(&Token) -> bool| tokens.iter().find(|(t, _)| kind(t)).map(|&(t, p)| (t, p));
    let picc = pos(|t| *t == Token::Picc);
    let uid = pos(|t| *t == Token::Uid);
    let ctr = pos(|t| *t == Token::Ctr);
    let enc = pos(|t| matches!(t, Token::Enc(_)));
    let mac = pos(|t| *t == Token::Mac);
    let mac_start = pos(|t| *t == Token::MacStart);

    if picc.is_some() && (uid.is_some() || ctr.is_some()) {
        return Err(AppError::input(
            "{PICC} already carries the UID and counter (encrypted): do not combine it with {UID} or {CTR}",
        ));
    }
    if enc.is_some() && mac.is_none() {
        return Err(AppError::input(
            "{ENC:n} needs {MAC}: encrypted file data is always MACed",
        ));
    }
    if enc.is_some() && picc.is_none() && !(uid.is_some() && ctr.is_some()) {
        return Err(AppError::input(
            "{ENC:n} needs the UID and the counter: add {PICC} (or both {UID} and {CTR})",
        ));
    }
    if mac_start.is_some() && mac.is_none() {
        return Err(AppError::input("{MACSTART} needs {MAC}"));
    }
    if picc.is_some() {
        check_key("SDMMetaRead key", input.meta_read_key)?;
    }
    if mac.is_some() {
        check_key("SDMFileRead key", input.file_read_key)?;
    }
    input.access.validate()?;
    if let Some(limit) = input.read_ctr_limit
        && limit > MAX_U24
    {
        return Err(AppError::input(format!(
            "SDMReadCtrLimit must be at most 16777215; got {limit}"
        )));
    }

    let file = build_uri_file(&url)?;
    if let Some(&(t, _)) = tokens.iter().find(|(_, p)| *p < file.prefix_len) {
        return Err(AppError::input(format!(
            "Token {} is inside the URI prefix: put tokens after the scheme and host start",
            t.label()
        )));
    }
    let off = |p: usize| to_u24(file.file_offset(p));

    let mut offsets: Vec<SunOffset> = Vec::new();
    let mut add = |name: &str, offset: u32, length: u32| {
        offsets.push(SunOffset {
            name: name.to_string(),
            offset,
            length,
        });
    };

    let text_len = u32::try_from(file.bytes.len() - file.text_start)
        .map_err(|_| AppError::input("URL is too long"))?;
    add(OFFSET_URI_TEXT, to_u24(file.text_start)?, text_len);

    let meta_read = if picc.is_some() {
        input.meta_read_key
    } else if uid.is_some() || ctr.is_some() {
        ACCESS_FREE
    } else {
        ACCESS_NEVER
    };
    let read_ctr_mirror = picc.is_some() || ctr.is_some();
    // Datasheet Table 71: SDMCtrRet must be F while SDMReadCtr is disabled.
    let ctr_ret = if read_ctr_mirror {
        input.ctr_ret_key
    } else {
        ACCESS_NEVER
    };
    let mut sdm = SdmSettings {
        uid_mirror: picc.is_some() || uid.is_some(),
        read_ctr_mirror,
        read_ctr_limit_enabled: input.read_ctr_limit.is_some(),
        enc_file_data: enc.is_some(),
        ascii_encoding: true,
        meta_read,
        file_read: if mac.is_some() {
            input.file_read_key
        } else {
            ACCESS_NEVER
        },
        ctr_ret,
        uid_offset: None,
        read_ctr_offset: None,
        picc_data_offset: None,
        mac_input_offset: None,
        enc_offset: None,
        enc_length: None,
        mac_offset: None,
        read_ctr_limit: input.read_ctr_limit,
    };

    if let Some((_, p)) = picc {
        let o = off(p)?;
        sdm.picc_data_offset = Some(o);
        add(OFFSET_PICC_DATA, o, PICC_DATA_ASCII_LEN);
    }
    if let Some((_, p)) = uid {
        let o = off(p)?;
        sdm.uid_offset = Some(o);
        add(OFFSET_UID, o, UID_ASCII_LEN);
    }
    if let Some((_, p)) = ctr {
        let o = off(p)?;
        sdm.read_ctr_offset = Some(o);
        add(OFFSET_READ_CTR, o, READ_CTR_ASCII_LEN);
    }
    let mut mac_input_len = None;
    if let Some((_, mac_pos)) = mac {
        let mac_off = off(mac_pos)?;
        let input_off = match mac_start {
            Some((_, p)) => off(p)?,
            None => to_u24(file.text_start)?,
        };
        if input_off > mac_off {
            return Err(AppError::input("{MACSTART} must come before {MAC}"));
        }
        if let Some((Token::Enc(n), p)) = enc {
            let enc_off = off(p)?;
            if enc_off < input_off {
                return Err(AppError::input(
                    "{MACSTART} must come before {ENC:n}: the MAC must cover the encrypted data",
                ));
            }
            if enc_off + n > mac_off {
                return Err(AppError::input("{ENC:n} must come before {MAC}"));
            }
            sdm.enc_offset = Some(enc_off);
            sdm.enc_length = Some(n);
            add(OFFSET_ENC_FILE_DATA, enc_off, n);
        }
        sdm.mac_input_offset = Some(input_off);
        sdm.mac_offset = Some(mac_off);
        add(OFFSET_MAC_INPUT, input_off, mac_off - input_off);
        add(OFFSET_MAC, mac_off, MAC_ASCII_LEN);
        mac_input_len = Some(mac_off - input_off);
    }
    offsets.sort_by_key(|o| (o.offset, o.length));

    let settings = FileSettingsInput {
        comm_mode: input.comm_mode,
        access: input.access,
        sdm_enabled: true,
        sdm: Some(sdm),
    };
    validate_file_settings_input(2, &settings, None)?;

    let mut warnings = Vec::new();
    let file_length = file.bytes.len();
    if file_length > NDEF_FILE_SIZE {
        warnings.push(format!(
            "The NDEF file is {file_length} bytes but file 02 holds only {NDEF_FILE_SIZE} bytes: shorten the URL."
        ));
    }
    if mac.is_none() {
        warnings.push("No {MAC}: the link is not authenticated, anyone can forge it.".to_string());
    }
    if !read_ctr_mirror && input.ctr_ret_key != ACCESS_NEVER {
        warnings.push(
            "No counter in the template ({PICC} or {CTR}): SDMReadCtr stays disabled, so SDMCtrRet is set to Never (F) as the tag requires."
                .to_string(),
        );
    }
    if mac_input_len == Some(0) {
        warnings.push(
            "The MAC input is empty: the SDMMAC protects the UID and counter but not the URL text, which can be altered without detection."
                .to_string(),
        );
    }
    if mac.is_some() && picc.is_none() && ctr.is_none() {
        warnings.push(
            "No counter in the link ({PICC} or {CTR}): the SDMMAC is the same on every tap and can be replayed."
                .to_string(),
        );
    }
    if picc.is_some() && input.meta_read_key == 0 {
        warnings.push(
            "Key 0 (the application master key) is used as SDMMetaRead key: whoever verifies links can also reconfigure the tag. Use a dedicated key 1-4."
                .to_string(),
        );
    }
    if mac.is_some() && input.file_read_key == 0 {
        warnings.push(
            "Key 0 (the application master key) is used as SDMFileRead key: whoever verifies links can also reconfigure the tag. Use a dedicated key 1-4."
                .to_string(),
        );
    }
    if uid.is_some() {
        warnings.push(
            "The UID is mirrored in plain text: anyone who sees the link can track the tag. Use {PICC} to encrypt it."
                .to_string(),
        );
    }
    if let Some((Token::Enc(n), p)) = enc {
        warnings.push(format!(
            "The {{ENC:{n}}} placeholder at file offset {} contains '0' characters: write the {} bytes of plaintext there (the second half of the placeholder is ignored).",
            file.file_offset(p),
            n / 2
        ));
    }
    if input.access.read != ACCESS_FREE {
        warnings.push(
            "Read access is not free (E): phones cannot read the NDEF file, so the link is never shown.".to_string(),
        );
    }
    if input.access.write == ACCESS_FREE || input.access.read_write == ACCESS_FREE {
        warnings.push("Write access is free (E): anyone can overwrite the NDEF file.".to_string());
    }
    if input.access.change == ACCESS_NEVER {
        warnings.push(
            "Change access is F (never): these file settings can never be modified again."
                .to_string(),
        );
    }
    if input.read_ctr_limit.is_some() && picc.is_none() && ctr.is_none() {
        warnings.push(
            "SDMReadCtrLimit is set but the read counter is not enabled ({PICC} or {CTR})."
                .to_string(),
        );
    }

    Ok(SunTemplate {
        url_preview: url,
        ndef_file_hex: hex::encode_upper(&file.bytes),
        file_length: u32::try_from(file_length).map_err(|_| AppError::input("URL is too long"))?,
        settings,
        offsets,
        warnings,
    })
}

// ---------------------------------------------------------------------------
// Verifier
// ---------------------------------------------------------------------------

/// Accumulates the outcome of the individual checks.
#[derive(Default)]
struct Outcome {
    notes: Vec<String>,
    invalid: bool,
    incomplete: bool,
}

impl Outcome {
    fn fail(&mut self, m: impl Into<String>) {
        self.invalid = true;
        self.notes.push(m.into());
    }
    fn missing(&mut self, m: impl Into<String>) {
        self.incomplete = true;
        self.notes.push(m.into());
    }
    fn note(&mut self, m: impl Into<String>) {
        self.notes.push(m.into());
    }
}

/// Returns `len` bytes at `offset` in the file, or records why it is not possible.
fn field<'f>(
    file: &'f [u8],
    offset: Option<u32>,
    len: usize,
    name: &str,
    out: &mut Outcome,
) -> Option<&'f [u8]> {
    let Some(o) = offset else {
        out.missing(format!("The SDM settings have no {name} offset."));
        return None;
    };
    let start = o as usize;
    match file.get(start..start.saturating_add(len)) {
        Some(s) => Some(s),
        None => {
            out.fail(format!(
                "{name} (offset {o}, {len} bytes) is outside the NDEF file rebuilt from the URL ({} bytes): the URL does not match the SDM settings.",
                file.len()
            ));
            None
        }
    }
}

/// Decodes an ASCII hex field taken from the file.
fn hex_field(bytes: &[u8], name: &str, out: &mut Outcome) -> Option<Vec<u8>> {
    match hex::decode(bytes) {
        Ok(v) => Some(v),
        Err(_) => {
            out.fail(format!(
                "{name} is not hex (\"{}\"): the URL does not match the SDM offsets.",
                String::from_utf8_lossy(bytes)
            ));
            None
        }
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn ctr_le(c: u32) -> [u8; 3] {
    let b = c.to_le_bytes();
    [b[0], b[1], b[2]]
}

/// Verifies a SUN URL offline (AES mode).
pub fn verify(req: &SunVerifyRequest<'_>) -> SunVerifyResult {
    let sdm = req.sdm;
    let mut out = Outcome::default();
    let mut res = SunVerifyResult {
        picc_data_tag: None,
        uid: None,
        counter: None,
        mac_input: String::new(),
        mac_expected: None,
        mac_received: None,
        mac_valid: None,
        enc_plain_hex: None,
        counter_fresh: None,
        verdict: SunVerdict::Incomplete,
        notes: Vec::new(),
    };

    let file = match build_uri_file(req.url.trim()) {
        Ok(f) => f.bytes,
        Err(e) => {
            out.fail(format!("Cannot rebuild the NDEF file from the URL: {e}"));
            return finish(res, out);
        }
    };

    // --- PICCData: UID and counter -------------------------------------------------
    let mut uid: Option<[u8; 7]> = None;
    let mut ctr: Option<u32> = None;
    // Whether UID / counter are mirrored and therefore part of SV2.
    let (mut uid_in_sv, mut ctr_in_sv) = (false, false);

    if sdm.meta_read <= MAX_KEY_NO {
        uid_in_sv = sdm.uid_mirror;
        ctr_in_sv = sdm.read_ctr_mirror;
        let enc = field(
            &file,
            sdm.picc_data_offset,
            PICC_DATA_ASCII_LEN as usize,
            "PICCData",
            &mut out,
        )
        .and_then(|b| hex_field(b, "PICCData", &mut out));
        match (enc, req.meta_read_key) {
            (Some(_), None) => {
                out.missing("No SDMMetaRead key given: PICCData cannot be decrypted.")
            }
            (Some(ct), Some(key)) => {
                let pt = aes_cbc_decrypt(key, &ZERO_IV, &ct);
                let tag = pt[0];
                res.picc_data_tag = Some(tag);
                let has_uid = tag & 0x80 != 0;
                let has_ctr = tag & 0x40 != 0;
                let uid_len = tag & 0x0F;
                let well_formed = tag & 0x30 == 0 && uid_len == if has_uid { 7 } else { 0 };
                if !well_formed {
                    out.fail(format!(
                        "PICCDataTag {tag:02X} is not valid: wrong SDMMetaRead key or tampered PICCData."
                    ));
                } else if has_uid != sdm.uid_mirror || has_ctr != sdm.read_ctr_mirror {
                    out.fail(format!(
                        "PICCDataTag {tag:02X} does not match the SDM options (UID mirroring {}, counter {}): wrong key or wrong settings.",
                        sdm.uid_mirror, sdm.read_ctr_mirror
                    ));
                } else {
                    let mut p = 1usize;
                    if has_uid {
                        let mut u = [0u8; 7];
                        u.copy_from_slice(&pt[p..p + 7]);
                        uid = Some(u);
                        p += 7;
                    }
                    if has_ctr {
                        ctr = Some(
                            u32::from(pt[p])
                                | (u32::from(pt[p + 1]) << 8)
                                | (u32::from(pt[p + 2]) << 16),
                        );
                    }
                    uid_in_sv = has_uid;
                    ctr_in_sv = has_ctr;
                    out.note(format!("PICCData decrypted (PICCDataTag {tag:02X})."));
                }
            }
            (None, _) => {}
        }
    } else if sdm.meta_read == ACCESS_FREE {
        if sdm.uid_mirror {
            uid_in_sv = true;
            if let Some(v) = field(
                &file,
                sdm.uid_offset,
                UID_ASCII_LEN as usize,
                "UID",
                &mut out,
            )
            .and_then(|b| hex_field(b, "UID", &mut out))
            {
                let mut u = [0u8; 7];
                u.copy_from_slice(&v);
                uid = Some(u);
            }
        }
        if sdm.read_ctr_mirror {
            if sdm.read_ctr_offset == Some(NO_MIRROR_OFFSET) {
                out.note("The read counter is enabled but not mirrored: it is not part of the MAC session key.");
            } else {
                ctr_in_sv = true;
                if let Some(v) = field(
                    &file,
                    sdm.read_ctr_offset,
                    READ_CTR_ASCII_LEN as usize,
                    "SDMReadCtr",
                    &mut out,
                )
                .and_then(|b| hex_field(b, "SDMReadCtr", &mut out))
                {
                    // Plain ASCII counter is mirrored MSB first.
                    ctr = Some((u32::from(v[0]) << 16) | (u32::from(v[1]) << 8) | u32::from(v[2]));
                }
            }
        }
    } else {
        out.note("No PICCData is mirrored (SDMMetaRead = F).");
    }
    res.uid = uid.map(hex::encode_upper);
    res.counter = ctr;

    // --- SDMMAC ----------------------------------------------------------------------
    if sdm.has_mac() {
        let input_range = match (sdm.mac_input_offset, sdm.mac_offset) {
            (Some(i), Some(m)) if i <= m => file.get(i as usize..m as usize),
            (Some(_), Some(_)) => {
                out.fail("SDMMACInputOffset is after SDMMACOffset in the SDM settings.");
                None
            }
            _ => {
                out.missing("The SDM settings have no SDMMACInputOffset or SDMMACOffset.");
                None
            }
        };
        let received = field(
            &file,
            sdm.mac_offset,
            MAC_ASCII_LEN as usize,
            "SDMMAC",
            &mut out,
        );
        if let Some(input) = input_range {
            res.mac_input = String::from_utf8_lossy(input).into_owned();
        } else if sdm.mac_input_offset.is_some() && sdm.mac_offset.is_some() && !out.invalid {
            out.fail("The MAC input range is outside the NDEF file rebuilt from the URL.");
        }
        if let Some(r) = received {
            res.mac_received = Some(String::from_utf8_lossy(r).to_ascii_uppercase());
        }
        let sv_ready = (!uid_in_sv || uid.is_some()) && (!ctr_in_sv || ctr.is_some());
        match (req.file_read_key, input_range, received) {
            (None, _, _) => out.missing("No SDMFileRead key given: the SDMMAC cannot be checked."),
            (Some(_), Some(_), Some(_)) if !sv_ready => {
                out.missing("UID or counter unknown: the SDMMAC session key cannot be derived.")
            }
            (Some(key), Some(input), Some(recv)) => {
                let mut sv2 = SV2_PREFIX.to_vec();
                if uid_in_sv && let Some(u) = uid {
                    sv2.extend_from_slice(&u);
                }
                if ctr_in_sv && let Some(c) = ctr {
                    sv2.extend_from_slice(&ctr_le(c));
                }
                while !sv2.len().is_multiple_of(16) {
                    sv2.push(0);
                }
                let ses_mac = cmac(key, &sv2);
                let expected = cmac_t(&ses_mac, input);
                let expected_hex = hex::encode_upper(expected);
                let ok = ct_eq(expected_hex.as_bytes(), &recv.to_ascii_uppercase());
                res.mac_expected = Some(expected_hex);
                res.mac_valid = Some(ok);
                if ok {
                    out.note("SDMMAC is valid.");
                } else {
                    out.fail("SDMMAC does not match: wrong SDMFileRead key, wrong settings or tampered link.");
                }
            }
            _ => {}
        }
        if input_range.is_some_and(|i| i.is_empty()) {
            out.note("The MAC input is empty: the URL text is not protected by the SDMMAC.");
        }
    } else {
        out.note("No SDMMAC is configured (SDMFileRead = F): the link is not authenticated.");
    }

    // --- SDMENCFileData ----------------------------------------------------------------
    if sdm.has_enc() {
        let len = sdm.enc_length.unwrap_or(0) as usize;
        let ct = field(&file, sdm.enc_offset, len, "SDMENCFileData", &mut out)
            .and_then(|b| hex_field(b, "SDMENCFileData", &mut out));
        match (ct, req.file_read_key, uid, ctr) {
            (Some(ct), _, _, _) if ct.is_empty() || !ct.len().is_multiple_of(16) => {
                out.fail("SDMENCFileData length is not a multiple of 16 bytes.")
            }
            (Some(ct), Some(key), Some(u), Some(c)) => {
                let mut sv1 = SV1_PREFIX.to_vec();
                sv1.extend_from_slice(&u);
                sv1.extend_from_slice(&ctr_le(c));
                let ses_enc = cmac(key, &sv1);
                let mut ivin = [0u8; 16];
                ivin[..3].copy_from_slice(&ctr_le(c));
                let iv = aes_ecb_encrypt_block(&ses_enc, &ivin);
                res.enc_plain_hex = Some(hex::encode_upper(aes_cbc_decrypt(&ses_enc, &iv, &ct)));
                if res.mac_valid != Some(true) {
                    out.note(
                        "SDMENCFileData was decrypted but is not authenticated by a valid SDMMAC.",
                    );
                }
            }
            (Some(_), None, _, _) => {
                out.missing("No SDMFileRead key given: SDMENCFileData cannot be decrypted.")
            }
            (Some(_), _, _, _) => {
                out.missing("UID or counter unknown: SDMENCFileData cannot be decrypted.")
            }
            (None, _, _, _) => {}
        }
    }

    // --- Replay check ----------------------------------------------------------------
    match (ctr, req.last_counter) {
        (Some(c), Some(last)) => {
            let fresh = c > last;
            res.counter_fresh = Some(fresh);
            if !fresh {
                out.note(format!(
                    "Counter {c} is not greater than the last accepted counter {last}: possible replay."
                ));
            }
        }
        (None, _) if sdm.has_mac() => {
            out.note("No counter in the link: replays cannot be detected.");
        }
        _ => {}
    }

    finish(res, out)
}

fn finish(mut res: SunVerifyResult, out: Outcome) -> SunVerifyResult {
    res.verdict = if out.invalid {
        SunVerdict::Invalid
    } else if out.incomplete || res.mac_valid != Some(true) {
        SunVerdict::Incomplete
    } else if res.counter_fresh == Some(false) {
        SunVerdict::Replay
    } else {
        SunVerdict::Valid
    };
    res.notes = out.notes;
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntag::model::decode_file_settings;

    const ZERO: Key16 = [0u8; 16];

    fn input(template: &str, meta: u8, file: u8) -> SunTemplateInput {
        SunTemplateInput {
            url_template: template.to_string(),
            meta_read_key: meta,
            file_read_key: file,
            ctr_ret_key: ACCESS_FREE,
            read_ctr_limit: None,
            access: AccessRights {
                read: 0xE,
                write: 0,
                read_write: 0,
                change: 0,
            },
            comm_mode: CommMode::Plain,
        }
    }

    fn sdm_of(t: &SunTemplate) -> SdmSettings {
        t.settings.sdm.clone().unwrap()
    }

    fn verify_with(
        url: &str,
        sdm: &SdmSettings,
        key: &Key16,
        last: Option<u32>,
    ) -> SunVerifyResult {
        verify(&SunVerifyRequest {
            url,
            sdm,
            meta_read_key: Some(key),
            file_read_key: Some(key),
            last_counter: last,
        })
    }

    /// The UI (SunBuilder.vue, `SunOffsetName` in types.ts) looks offsets up
    /// by these exact names: keep them in sync.
    #[test]
    fn offset_names_are_pinned() {
        let t = build_template(&input(
            "https://example.com/?u={UID}&c={CTR}&e={MACSTART}{ENC:32}&m={MAC}",
            0,
            2,
        ))
        .unwrap();
        let names: Vec<_> = t.offsets.iter().map(|o| o.name.as_str()).collect();
        for n in [
            "URIText",
            "UID",
            "SDMReadCtr",
            "SDMENCFileData",
            "SDMMACInput",
            "SDMMAC",
        ] {
            assert!(names.contains(&n), "missing {n} in {names:?}");
        }
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(v["offsets"][0]["name"], "URIText");
        let t = build_template(&input("https://example.com/?p={PICC}&m={MAC}", 1, 2)).unwrap();
        assert!(t.offsets.iter().any(|o| o.name == OFFSET_PICC_DATA));
    }

    /// Table 71: SDMCtrRet must be F while SDMReadCtr is disabled, whatever
    /// the UI sends (its default is key 1).
    #[test]
    fn no_counter_forces_ctr_ret_never() {
        let mut i = input("https://a.example/t?u={UID}&m={MAC}", 0, 2);
        i.ctr_ret_key = 1;
        let t = build_template(&i).unwrap();
        let s = sdm_of(&t);
        assert!(!s.read_ctr_mirror);
        assert_eq!(s.ctr_ret, ACCESS_NEVER);
        assert!(t.warnings.iter().any(|w| w.contains("SDMCtrRet")));
        let data = crate::ntag::model::encode_change_file_settings(&t.settings).unwrap();
        // SDMAccessRights = MetaRead E, FileRead 2, RFU F, CtrRet F.
        assert_eq!(&data[4..6], &[0xFF, 0xE2]);

        let mut i = input("https://a.example/t?m={MAC}", 0, 2);
        i.ctr_ret_key = 1;
        let s = sdm_of(&build_template(&i).unwrap());
        assert_eq!((s.meta_read, s.ctr_ret), (ACCESS_NEVER, ACCESS_NEVER));

        // With a counter the requested CtrRet is kept.
        let mut i = input("https://a.example/t?p={PICC}&m={MAC}", 1, 2);
        i.ctr_ret_key = 1;
        assert_eq!(sdm_of(&build_template(&i).unwrap()).ctr_ret, 1);
    }

    /// Real tag (all-zero keys): PICC 20, MACInput 55, MAC 55 (see crypto.rs test).
    #[test]
    fn real_tag_template_matches_card_settings() {
        let t = build_template(&input(
            "https://google.it/?p={PICC}&c={MACSTART}{MAC}",
            0,
            1,
        ))
        .unwrap();
        let card = decode_file_settings(
            2,
            &hex::decode("0040E0EE000100C1FE01140000370000370000").unwrap(),
        )
        .unwrap();
        assert_eq!(t.settings.sdm, card.sdm);
        assert_eq!(
            t.url_preview,
            format!(
                "https://google.it/?p={}&c={}",
                "0".repeat(32),
                "0".repeat(16)
            )
        );
        assert_eq!(t.file_length, 71);
        assert!(t.ndef_file_hex.starts_with("0045D101415504676F6F676C65"));
        let names: Vec<_> = t
            .offsets
            .iter()
            .map(|o| (o.name.as_str(), o.offset, o.length))
            .collect();
        assert_eq!(
            names,
            vec![
                ("URIText", 7, 64),
                ("PICCData", 20, 32),
                ("SDMMACInput", 55, 0),
                ("SDMMAC", 55, 16)
            ]
        );
        assert!(t.warnings.iter().any(|w| w.contains("MAC input is empty")));
        assert!(t.warnings.iter().any(|w| w.contains("SDMMetaRead key")));
        assert!(!t.warnings.iter().any(|w| w.contains("SDMFileRead key")));
    }

    #[test]
    fn real_tag_links_verify() {
        let card = decode_file_settings(
            2,
            &hex::decode("0040E0EE000100C1FE01140000370000370000").unwrap(),
        )
        .unwrap();
        let sdm = card.sdm.unwrap();

        let r = verify_with(
            "https://google.it/?p=E643FDAD1F1C52E979E11B6E10CE3D53&c=6B9BA51667F4497E",
            &sdm,
            &ZERO,
            None,
        );
        assert_eq!(r.verdict, SunVerdict::Valid, "{:?}", r.notes);
        assert_eq!(r.picc_data_tag, Some(0xC7));
        assert_eq!(r.uid.as_deref(), Some("04AB374AB41790"));
        assert_eq!(r.counter, Some(72));
        assert_eq!(r.mac_input, "");
        assert_eq!(r.mac_expected.as_deref(), Some("6B9BA51667F4497E"));
        assert_eq!(r.mac_valid, Some(true));
        assert_eq!(r.counter_fresh, None);

        let url2 = "https://google.it/?p=AE7CEF65931DF10DAA434A9220CB8964&c=84D92CEF3092359C";
        let r = verify_with(url2, &sdm, &ZERO, Some(72));
        assert_eq!(r.verdict, SunVerdict::Valid, "{:?}", r.notes);
        assert_eq!(r.counter, Some(73));
        assert_eq!(r.uid.as_deref(), Some("04AB374AB41790"));
        assert_eq!(r.counter_fresh, Some(true));

        let r = verify_with(url2, &sdm, &ZERO, Some(73));
        assert_eq!(r.verdict, SunVerdict::Replay);
        assert_eq!(r.counter_fresh, Some(false));

        // Lowercase MAC from a hand-typed link is still accepted.
        let r = verify_with(
            &url2.replace("84D92CEF3092359C", "84d92cef3092359c"),
            &sdm,
            &ZERO,
            None,
        );
        assert_eq!(r.mac_valid, Some(true));

        // Tampered MAC.
        let r = verify_with(
            &url2.replace("84D92CEF3092359C", "84D92CEF3092359D"),
            &sdm,
            &ZERO,
            None,
        );
        assert_eq!(r.verdict, SunVerdict::Invalid);
        assert_eq!(r.mac_valid, Some(false));

        // Wrong key: PICCDataTag check fails.
        let r = verify_with(url2, &sdm, &[1u8; 16], None);
        assert_eq!(r.verdict, SunVerdict::Invalid);

        // Missing keys.
        let r = verify(&SunVerifyRequest {
            url: url2,
            sdm: &sdm,
            meta_read_key: None,
            file_read_key: None,
            last_counter: None,
        });
        assert_eq!(r.verdict, SunVerdict::Incomplete);

        // URL that does not match the offsets.
        let r = verify_with("https://google.it/?p=1", &sdm, &ZERO, None);
        assert_eq!(r.verdict, SunVerdict::Invalid);
    }

    // AN12196 §3.4.2 / §3.4.4.2.1: encrypted PICCData, MAC over empty input.
    #[test]
    fn an12196_picc_and_empty_mac_input() {
        let t = build_template(&input(
            "https://ntag.nxp.com/424?e={PICC}&c={MACSTART}{MAC}",
            0,
            0,
        ))
        .unwrap();
        let r = verify_with(
            "https://ntag.nxp.com/424?e=EF963FF7828658A599F3041510671E88&c=94EED9EE65337086",
            &sdm_of(&t),
            &ZERO,
            Some(60),
        );
        assert_eq!(r.verdict, SunVerdict::Valid, "{:?}", r.notes);
        assert_eq!(r.picc_data_tag, Some(0xC7));
        assert_eq!(r.uid.as_deref(), Some("04DE5F1EACC040"));
        assert_eq!(r.counter, Some(0x3D));
        assert_eq!(r.mac_expected.as_deref(), Some("94EED9EE65337086"));
    }

    // AN12196 §3.4.4.2.2 (Table 5): PICCData + SDMENCFileData + MAC over "<enc>&cmac=".
    #[test]
    fn an12196_enc_file_data_and_mac_input() {
        let t = build_template(&input(
            "https://www.my424dna.com/?picc_data={PICC}&enc={MACSTART}{ENC:32}&cmac={MAC}",
            0,
            0,
        ))
        .unwrap();
        let sdm = sdm_of(&t);
        // Offsets given in AN12196 Table 5.
        assert_eq!(sdm.picc_data_offset, Some(0x1F));
        assert_eq!(sdm.mac_input_offset, Some(0x44));
        assert_eq!(sdm.enc_offset, Some(0x44));
        assert_eq!(sdm.enc_length, Some(0x20));
        assert_eq!(sdm.mac_offset, Some(0x6A));
        assert!(sdm.enc_file_data);
        assert!(
            t.warnings
                .iter()
                .any(|w| w.contains("{ENC:32}") && w.contains("offset 68"))
        );

        let r = verify_with(
            "https://www.my424dna.com/?picc_data=FD91EC264309878BE6345CBE53BADF40&enc=CEE9A53E3E463EF1F459635736738962&cmac=ECC1E7F6C6C73BF6",
            &sdm,
            &ZERO,
            None,
        );
        assert_eq!(r.verdict, SunVerdict::Valid, "{:?}", r.notes);
        assert_eq!(r.uid.as_deref(), Some("04958CAA5C5E80"));
        assert_eq!(r.counter, Some(8));
        assert_eq!(r.mac_input, "CEE9A53E3E463EF1F459635736738962&cmac=");
        assert_eq!(r.mac_expected.as_deref(), Some("ECC1E7F6C6C73BF6"));
        assert!(r.enc_plain_hex.is_some());
    }

    // AN12196 §3.4.3.2 (Table 3): SDMENCFileData decrypts to 16 x 'x'.
    #[test]
    fn an12196_enc_file_data_decryption() {
        let t = build_template(&input(
            "https://my424dna.com/?picc_data={PICC}&enc={MACSTART}{ENC:32}&cmac={MAC}",
            0,
            0,
        ))
        .unwrap();
        let r = verify_with(
            "https://my424dna.com/?picc_data=FDE4AFA99B5C820A2C1BB0F1C792D0EB&enc=94592FDE69FA06E8E3B6CA686A22842B&cmac=C48B89C17A233B2C",
            &sdm_of(&t),
            &ZERO,
            None,
        );
        assert_eq!(r.uid.as_deref(), Some("04958CAA5C5E80"));
        assert_eq!(r.counter, Some(1));
        assert_eq!(
            r.enc_plain_hex.as_deref(),
            Some("78787878787878787878787878787878")
        );
        assert_eq!(r.verdict, SunVerdict::Valid, "{:?}", r.notes);
    }

    #[test]
    fn plain_uid_and_counter_round_trip() {
        // Build a link the way the tag would, with a non-zero key, and verify it.
        let key: Key16 = core::array::from_fn(|i| i as u8);
        let mut inp = input("https://example.com/t?u={UID}x{CTR}&m={MAC}", 0, 2);
        inp.read_ctr_limit = Some(1000);
        let t = build_template(&inp).unwrap();
        let sdm = sdm_of(&t);
        assert_eq!(sdm.meta_read, ACCESS_FREE);
        assert_eq!(sdm.picc_data_offset, None);
        assert!(sdm.read_ctr_limit_enabled);
        assert_eq!(sdm.mac_input_offset, Some(7)); // default: start of the URL text
        assert!(t.warnings.iter().any(|w| w.contains("plain text")));

        let uid = "04112233445566";
        let ctr: u32 = 0x00012A;
        let mut url = t.url_preview.replacen(&"0".repeat(14), uid, 1).replacen(
            "x000000",
            &format!("x{ctr:06X}"),
            1,
        );
        let file = build_uri_file(&url).unwrap().bytes;
        let mi = sdm.mac_input_offset.unwrap() as usize;
        let mo = sdm.mac_offset.unwrap() as usize;
        let mut sv2 = SV2_PREFIX.to_vec();
        sv2.extend_from_slice(&hex::decode(uid).unwrap());
        sv2.extend_from_slice(&ctr_le(ctr));
        let mac = hex::encode_upper(cmac_t(&cmac(&key, &sv2), &file[mi..mo]));
        url = url.replacen(&"0".repeat(16), &mac, 1);

        let r = verify(&SunVerifyRequest {
            url: &url,
            sdm: &sdm,
            meta_read_key: None,
            file_read_key: Some(&key),
            last_counter: Some(0x129),
        });
        assert_eq!(r.verdict, SunVerdict::Valid, "{:?}", r.notes);
        assert_eq!(r.uid.as_deref(), Some(uid));
        assert_eq!(r.counter, Some(ctr));
        assert!(
            r.mac_input
                .starts_with("example.com/t?u=04112233445566x00012A&m=")
        );
    }

    #[test]
    fn template_errors() {
        let bad = |t: &str| build_template(&input(t, 1, 2)).unwrap_err().code();
        assert_eq!(bad("https://a.b/?p={PICC}&u={UID}&c={MAC}"), "input");
        assert_eq!(bad("https://a.b/?e={ENC:32}"), "input"); // ENC needs MAC
        assert_eq!(bad("https://a.b/?u={UID}&e={ENC:32}&c={MAC}"), "input"); // needs CTR too
        assert_eq!(bad("https://a.b/?p={PICC}&e={ENC:48}&c={MAC}"), "input");
        assert_eq!(bad("https://a.b/?p={PICC}&c={MAC}{MACSTART}"), "input");
        assert_eq!(bad("https://a.b/?p={PICC}&c={MAC}&e={ENC:32}"), "input");
        assert_eq!(
            bad("https://a.b/?p={PICC}&e={ENC:32}{MACSTART}&c={MAC}"),
            "input"
        );
        assert_eq!(bad("https://a.b/?p={PICC}&p={PICC}"), "input");
        assert_eq!(bad("https://a.b/?p={FOO}"), "input");
        assert_eq!(bad("https://a.b/?p={PICC"), "input");
        assert_eq!(bad("   "), "input");
        assert!(build_template(&input("https://a.b/?p={PICC}&c={MAC}", 5, 2)).is_err());
        assert!(build_template(&input("https://a.b/?p={PICC}&c={MAC}", 1, 0xE)).is_err());
    }

    #[test]
    fn template_warnings() {
        let mut inp = input("https://a.b/?p={PICC}", 1, 2);
        inp.access.change = ACCESS_NEVER;
        inp.access.write = ACCESS_FREE;
        inp.access.read = 3;
        let t = build_template(&inp).unwrap();
        assert_eq!(sdm_of(&t).file_read, ACCESS_NEVER);
        let all = t.warnings.join("\n");
        assert!(all.contains("No {MAC}"));
        assert!(all.contains("never be modified"));
        assert!(all.contains("Write access is free"));
        assert!(all.contains("Read access is not free"));

        let long = format!(
            "https://example.com/{}?p={{PICC}}&c={{MAC}}",
            "a".repeat(250)
        );
        let t = build_template(&input(&long, 1, 2)).unwrap();
        assert!(t.file_length > 256);
        assert!(
            t.warnings
                .iter()
                .any(|w| w.contains("holds only 256 bytes"))
        );
        // Long record: URL text starts at 2 + 1 + 1 + 4 + 1 + 1 = 10.
        assert_eq!(
            t.offsets
                .iter()
                .find(|o| o.name == "SDMMACInput")
                .unwrap()
                .offset,
            10
        );

        let t = build_template(&input("https://a.b/?c={MAC}", 1, 2)).unwrap();
        assert!(t.warnings.iter().any(|w| w.contains("replayed")));
        assert_eq!(sdm_of(&t).meta_read, ACCESS_NEVER);
    }

    #[test]
    fn long_record_template_verifies() {
        let key: Key16 = [7u8; 16];
        let long = format!(
            "https://example.com/{}?p={{PICC}}&c={{MAC}}",
            "a".repeat(250)
        );
        let t = build_template(&input(&long, 1, 1)).unwrap();
        let sdm = sdm_of(&t);
        // Encrypt a PICCData as the tag would, then compute the MAC.
        let mut pt = [0u8; 16];
        pt[0] = 0xC7;
        pt[1..8].copy_from_slice(&hex::decode("04A1B2C3D4E5F6").unwrap());
        pt[8..11].copy_from_slice(&ctr_le(5));
        let enc = hex::encode_upper(crate::ntag::crypto::aes_cbc_encrypt(&key, &ZERO_IV, &pt));
        let mut url = t.url_preview.replacen(&"0".repeat(32), &enc, 1);
        let file = build_uri_file(&url).unwrap().bytes;
        let (mi, mo) = (
            sdm.mac_input_offset.unwrap() as usize,
            sdm.mac_offset.unwrap() as usize,
        );
        let mut sv2 = SV2_PREFIX.to_vec();
        sv2.extend_from_slice(&pt[1..11]);
        let mac = hex::encode_upper(cmac_t(&cmac(&key, &sv2), &file[mi..mo]));
        url = format!("{}{}", &url[..url.len() - 16], mac);
        let r = verify_with(&url, &sdm, &key, None);
        assert_eq!(r.verdict, SunVerdict::Valid, "{:?}", r.notes);
        assert_eq!(r.counter, Some(5));
    }

    #[test]
    fn result_json_shape() {
        let r = finish(
            SunVerifyResult {
                picc_data_tag: None,
                uid: None,
                counter: None,
                mac_input: String::new(),
                mac_expected: None,
                mac_received: None,
                mac_valid: None,
                enc_plain_hex: None,
                counter_fresh: None,
                verdict: SunVerdict::Valid,
                notes: vec![],
            },
            Outcome::default(),
        );
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["verdict"], "incomplete");
        assert!(v.get("piccDataTag").is_some() && v.get("encPlainHex").is_some());
        let inp: SunTemplateInput = serde_json::from_str(
            r#"{"urlTemplate":"https://a.b/?p={PICC}","metaReadKey":1,"fileReadKey":2,"ctrRetKey":14,
                "readCtrLimit":null,"access":{"read":14,"write":0,"readWrite":0,"change":0},"commMode":"plain"}"#,
        )
        .unwrap();
        assert_eq!(inp.ctr_ret_key, 14);
    }
}
