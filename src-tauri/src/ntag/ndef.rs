//! NDEF messages for the Type 4 Tag NDEF file (file 02).
//!
//! The T4T NDEF file is `NLEN (2 bytes, big endian) || NDEF message`. This
//! module encodes and decodes URI (`U`) and Text (`T`) well-known records,
//! keeps any other record as raw TNF/type/payload, and supports short and
//! long records and multi-record messages. Chunked records are rejected.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Size of the NDEF file (file 02) of the NTAG 424 DNA, in bytes.
pub const NDEF_FILE_SIZE: usize = 256;

/// TNF value of NFC Forum well-known types.
pub const TNF_WELL_KNOWN: u8 = 0x01;

const FLAG_MB: u8 = 0x80;
const FLAG_ME: u8 = 0x40;
const FLAG_CF: u8 = 0x20;
const FLAG_SR: u8 = 0x10;
const FLAG_IL: u8 = 0x08;

/// URI identifier codes of the NFC Forum URI Record Type Definition (Table 3).
/// The index is the code; code `0x00` means "no prefix".
pub const URI_PREFIXES: [&str; 36] = [
    "",
    "http://www.",
    "https://www.",
    "http://",
    "https://",
    "tel:",
    "mailto:",
    "ftp://anonymous:anonymous@",
    "ftp://ftp.",
    "ftps://",
    "sftp://",
    "smb://",
    "nfs://",
    "ftp://",
    "dav://",
    "news:",
    "telnet://",
    "imap:",
    "rtsp://",
    "urn:",
    "pop:",
    "sip:",
    "sips:",
    "tftp:",
    "btspp://",
    "btl2cap://",
    "btgoep://",
    "tcpobex://",
    "irdaobex://",
    "file://",
    "urn:epc:id:",
    "urn:epc:tag:",
    "urn:epc:pat:",
    "urn:epc:raw:",
    "urn:epc:",
    "urn:nfc:",
];

/// A record to write, as sent by the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum NdefRecordInput {
    /// URI record; the longest matching URI prefix is abbreviated.
    Uri {
        /// Full URI, e.g. `https://example.com/`.
        uri: String,
    },
    /// Text record, UTF-8.
    Text {
        /// The text.
        text: String,
        /// IANA language code, e.g. `en`.
        lang: String,
    },
    /// Any record, given as TNF, type and payload.
    #[serde(rename_all = "camelCase")]
    Raw {
        /// Type Name Format (0-7).
        tnf: u8,
        /// Record type, hex.
        type_hex: String,
        /// Payload, hex.
        payload_hex: String,
    },
}

/// A decoded record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NdefRecord {
    /// Type Name Format.
    pub tnf: u8,
    /// Record type, uppercase hex.
    pub type_hex: String,
    /// Payload, uppercase hex.
    pub payload_hex: String,
    /// Full URI when this is a well-known URI record.
    pub uri: Option<String>,
    /// Text when this is a well-known Text record.
    pub text: Option<String>,
}

/// Content of the T4T NDEF file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NdefInfo {
    /// NLEN: length of the NDEF message.
    pub nlen: u16,
    /// `NLEN || message`, uppercase hex.
    pub file_hex: String,
    /// Decoded records.
    pub records: Vec<NdefRecord>,
}

/// Splits a URI into the longest matching NFC Forum prefix code and the rest.
pub fn split_uri_prefix(uri: &str) -> (u8, &str) {
    let mut best = (0u8, uri);
    let mut best_len = 0usize;
    for (code, prefix) in URI_PREFIXES.iter().enumerate().skip(1) {
        if prefix.len() > best_len && uri.starts_with(prefix) {
            // The table has 36 entries, so the index always fits in a u8.
            best = (code as u8, &uri[prefix.len()..]);
            best_len = prefix.len();
        }
    }
    best
}

/// Payload of a URI record: prefix code followed by the rest of the URI.
pub fn uri_payload(uri: &str) -> Vec<u8> {
    let (code, rest) = split_uri_prefix(uri);
    let mut p = Vec::with_capacity(1 + rest.len());
    p.push(code);
    p.extend_from_slice(rest.as_bytes());
    p
}

/// Payload of a Text record: status byte (UTF-8, language length), language, text.
fn text_payload(text: &str, lang: &str) -> AppResult<Vec<u8>> {
    if lang.is_empty() || lang.len() > 63 || !lang.is_ascii() {
        return Err(AppError::input(
            "Text record language must be an ASCII language code of 1-63 characters (e.g. \"en\")",
        ));
    }
    let mut p = Vec::with_capacity(1 + lang.len() + text.len());
    p.push(lang.len() as u8);
    p.extend_from_slice(lang.as_bytes());
    p.extend_from_slice(text.as_bytes());
    Ok(p)
}

fn parse_hex(field: &str, s: &str) -> AppResult<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    hex::decode(&clean).map_err(|_| AppError::input(format!("{field} is not valid hex")))
}

/// Header byte and length of the record header (flags, type length, payload
/// length) for a record with the given payload length.
pub fn record_header_len(type_len: usize, payload_len: usize) -> usize {
    let plen = if payload_len <= 255 { 1 } else { 4 };
    1 + 1 + plen + type_len
}

fn push_record(
    out: &mut Vec<u8>,
    tnf: u8,
    typ: &[u8],
    payload: &[u8],
    first: bool,
    last: bool,
) -> AppResult<()> {
    if tnf > 7 {
        return Err(AppError::input(format!("TNF must be 0-7; got {tnf}")));
    }
    if typ.len() > 255 {
        return Err(AppError::input("Record type is longer than 255 bytes"));
    }
    if tnf == 0 && !(typ.is_empty() && payload.is_empty()) {
        return Err(AppError::input(
            "An empty record (TNF 0) must have no type and no payload",
        ));
    }
    if (tnf == 5 || tnf == 6) && !typ.is_empty() {
        return Err(AppError::input(
            "Records with TNF 5 (unknown) or 6 (unchanged) must have no type",
        ));
    }
    let short = payload.len() <= 255;
    let mut flags = tnf;
    if first {
        flags |= FLAG_MB;
    }
    if last {
        flags |= FLAG_ME;
    }
    if short {
        flags |= FLAG_SR;
    }
    out.push(flags);
    out.push(typ.len() as u8);
    if short {
        out.push(payload.len() as u8);
    } else {
        let len = u32::try_from(payload.len())
            .map_err(|_| AppError::input("Record payload is too long"))?;
        out.extend_from_slice(&len.to_be_bytes());
    }
    out.extend_from_slice(typ);
    out.extend_from_slice(payload);
    Ok(())
}

/// Encodes an NDEF message. An empty list gives a single empty record
/// (`D0 00 00`), the canonical "empty NDEF message".
pub fn encode_message(records: &[NdefRecordInput]) -> AppResult<Vec<u8>> {
    let mut out = Vec::new();
    if records.is_empty() {
        push_record(&mut out, 0, &[], &[], true, true)?;
        return Ok(out);
    }
    let n = records.len();
    for (i, r) in records.iter().enumerate() {
        let (first, last) = (i == 0, i + 1 == n);
        match r {
            NdefRecordInput::Uri { uri } => push_record(
                &mut out,
                TNF_WELL_KNOWN,
                b"U",
                &uri_payload(uri),
                first,
                last,
            )?,
            NdefRecordInput::Text { text, lang } => push_record(
                &mut out,
                TNF_WELL_KNOWN,
                b"T",
                &text_payload(text, lang)?,
                first,
                last,
            )?,
            NdefRecordInput::Raw {
                tnf,
                type_hex,
                payload_hex,
            } => {
                let typ = parse_hex("Record type", type_hex)?;
                let payload = parse_hex("Record payload", payload_hex)?;
                push_record(&mut out, *tnf, &typ, &payload, first, last)?
            }
        }
    }
    Ok(out)
}

/// Encodes the T4T NDEF file content: `NLEN (big endian) || message`.
/// The caller checks the result against the real file size.
pub fn encode_t4t_file(records: &[NdefRecordInput]) -> AppResult<Vec<u8>> {
    t4t_wrap(&encode_message(records)?)
}

/// Prepends NLEN to an NDEF message.
pub fn t4t_wrap(message: &[u8]) -> AppResult<Vec<u8>> {
    let nlen = u16::try_from(message.len())
        .map_err(|_| AppError::input("NDEF message is longer than 65535 bytes"))?;
    let mut out = Vec::with_capacity(2 + message.len());
    out.extend_from_slice(&nlen.to_be_bytes());
    out.extend_from_slice(message);
    Ok(out)
}

/// Decodes the URI of a URI record payload.
fn decode_uri(payload: &[u8]) -> Option<String> {
    let (&code, rest) = payload.split_first()?;
    let prefix = URI_PREFIXES.get(usize::from(code)).copied().unwrap_or("");
    Some(format!("{prefix}{}", String::from_utf8_lossy(rest)))
}

/// Decodes the text of a Text record payload (UTF-8 or UTF-16 with optional BOM).
fn decode_text(payload: &[u8]) -> Option<String> {
    let (&status, rest) = payload.split_first()?;
    let lang_len = usize::from(status & 0x3F);
    let body = rest.get(lang_len..)?;
    if status & 0x80 == 0 {
        return Some(String::from_utf8_lossy(body).into_owned());
    }
    let (le, body) = match body {
        [0xFF, 0xFE, r @ ..] => (true, r),
        [0xFE, 0xFF, r @ ..] => (false, r),
        _ => (false, body),
    };
    let (pairs, _odd_trailing_byte) = body.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|&c| {
            if le {
                u16::from_le_bytes(c)
            } else {
                u16::from_be_bytes(c)
            }
        })
        .collect();
    Some(String::from_utf16_lossy(&units))
}

/// Decodes an NDEF message. Stops at the record flagged ME; trailing bytes
/// after it are ignored.
pub fn decode_message(msg: &[u8]) -> AppResult<Vec<NdefRecord>> {
    let err = |m: &str| AppError::protocol(format!("Malformed NDEF message: {m}"));
    let mut records = Vec::new();
    let mut pos = 0usize;
    loop {
        let flags = *msg.get(pos).ok_or_else(|| err("missing record header"))?;
        if flags & FLAG_CF != 0 {
            return Err(AppError::protocol("Chunked NDEF records are not supported"));
        }
        let tnf = flags & 0x07;
        let type_len = usize::from(*msg.get(pos + 1).ok_or_else(|| err("missing type length"))?);
        pos += 2;
        let payload_len = if flags & FLAG_SR != 0 {
            let l = usize::from(*msg.get(pos).ok_or_else(|| err("missing payload length"))?);
            pos += 1;
            l
        } else {
            let b = msg
                .get(pos..pos + 4)
                .ok_or_else(|| err("missing payload length"))?;
            pos += 4;
            u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize
        };
        let id_len = if flags & FLAG_IL != 0 {
            let l = usize::from(*msg.get(pos).ok_or_else(|| err("missing ID length"))?);
            pos += 1;
            l
        } else {
            0
        };
        let typ = msg
            .get(pos..pos + type_len)
            .ok_or_else(|| err("type is truncated"))?;
        pos += type_len + id_len;
        let end = pos
            .checked_add(payload_len)
            .ok_or_else(|| err("payload length overflows"))?;
        let payload = msg
            .get(pos..end)
            .ok_or_else(|| err("payload is truncated"))?;
        pos = end;

        let well_known = tnf == TNF_WELL_KNOWN;
        records.push(NdefRecord {
            tnf,
            type_hex: hex::encode_upper(typ),
            payload_hex: hex::encode_upper(payload),
            uri: if well_known && typ == b"U" {
                decode_uri(payload)
            } else {
                None
            },
            text: if well_known && typ == b"T" {
                decode_text(payload)
            } else {
                None
            },
        });
        if flags & FLAG_ME != 0 {
            return Ok(records);
        }
        if pos >= msg.len() {
            return Err(err("last record is not flagged as message end"));
        }
    }
}

/// Decodes the T4T NDEF file content (`NLEN || message`, possibly followed by
/// unused bytes up to the file size). NLEN = 0 means an empty file.
pub fn decode_t4t_file(file: &[u8]) -> AppResult<NdefInfo> {
    if file.len() < 2 {
        return Err(AppError::protocol(
            "NDEF file is shorter than the 2-byte NLEN",
        ));
    }
    let nlen = u16::from_be_bytes([file[0], file[1]]);
    let end = 2 + usize::from(nlen);
    let msg = file.get(2..end).ok_or_else(|| {
        AppError::protocol(format!(
            "NLEN ({nlen}) is larger than the data read ({} bytes after NLEN)",
            file.len() - 2
        ))
    })?;
    let records = if nlen == 0 {
        Vec::new()
    } else {
        decode_message(msg)?
    };
    Ok(NdefInfo {
        nlen,
        file_hex: hex::encode_upper(&file[..end]),
        records,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri(u: &str) -> NdefRecordInput {
        NdefRecordInput::Uri { uri: u.into() }
    }

    #[test]
    fn uri_t4t_file_layout() {
        let f = encode_t4t_file(&[uri("https://google.it/?p=0")]).unwrap();
        // NLEN 0013, D1 01 0F 55 04 "google.it/?p=0"
        assert_eq!(
            hex::encode_upper(&f),
            "0013D1010F5504676F6F676C652E69742F3F703D30"
        );
        let info = decode_t4t_file(&f).unwrap();
        assert_eq!(info.nlen, 0x13);
        assert_eq!(info.records.len(), 1);
        assert_eq!(
            info.records[0].uri.as_deref(),
            Some("https://google.it/?p=0")
        );
        assert_eq!(info.records[0].type_hex, "55");
        assert_eq!(info.records[0].tnf, 1);
    }
}
