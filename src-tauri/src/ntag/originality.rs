//! NXP originality signature check (Read_Sig).
//!
//! The NTAG 424 DNA stores a 56-byte ECDSA signature `r || s` over its 7-byte
//! UID, made with NXP's private key on curve secp224r1. Per the datasheet
//! (NT4H2421Gx Rev 3.0, §10.10.1): "No hash is computed: M is directly used as
//! H." The verification therefore uses the ECDSA prehash API with the UID as
//! the "hash", left-padded with zeros to the 28-byte field size (which gives
//! the same integer `e` as using the 56-bit UID directly, since it is shorter
//! than the curve order).

use p224::ecdsa::signature::hazmat::PrehashVerifier;
use p224::ecdsa::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// NXP originality public key for NTAG 424 DNA (uncompressed SEC1 point).
///
/// Source: NXP AN12196 Rev 2.0, §7.2 "Asymmetric check", "NTAG public key:
/// 048A9B380AF2EE1B98DC417FECC263F8449C7625CECE82D9B916C992DA209D68
/// 422B81EC20B65A66B5102A61596AF3379200599316A00A1410" (also Table 30, rows 8-9).
pub const NXP_NTAG424_PUBLIC_KEY: [u8; 57] = [
    0x04, 0x8A, 0x9B, 0x38, 0x0A, 0xF2, 0xEE, 0x1B, 0x98, 0xDC, 0x41, 0x7F, 0xEC, 0xC2, 0x63, 0xF8,
    0x44, 0x9C, 0x76, 0x25, 0xCE, 0xCE, 0x82, 0xD9, 0xB9, 0x16, 0xC9, 0x92, 0xDA, 0x20, 0x9D, 0x68,
    0x42, 0x2B, 0x81, 0xEC, 0x20, 0xB6, 0x5A, 0x66, 0xB5, 0x10, 0x2A, 0x61, 0x59, 0x6A, 0xF3, 0x37,
    0x92, 0x00, 0x59, 0x93, 0x16, 0xA0, 0x0A, 0x14, 0x10,
];

/// Length of the Read_Sig signature (`r || s`, 28 bytes each).
pub const SIGNATURE_LEN: usize = 56;
/// Length of the UID signed by NXP.
pub const UID_LEN: usize = 7;
/// Field size of secp224r1 in bytes.
const FIELD_LEN: usize = 28;

/// Result of the originality check, as shown in the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginalityResult {
    /// UID used for the check, uppercase hex.
    pub uid: String,
    /// Signature read from the tag, uppercase hex; `None` if it could not be read.
    pub signature: Option<String>,
    /// `Some(true)` genuine, `Some(false)` not genuine, `None` not checked.
    pub valid: Option<bool>,
    /// Explanation for the user.
    pub message: String,
}

/// Verifies a Read_Sig signature over `uid` with the NXP NTAG 424 DNA public key.
///
/// Returns `Ok(false)` for a well-formed signature that does not verify and
/// an [`AppError::Input`] if the UID or signature has the wrong length.
pub fn verify_signature(uid: &[u8], signature: &[u8]) -> AppResult<bool> {
    verify_with_key(&NXP_NTAG424_PUBLIC_KEY, uid, signature)
}

/// Verifies a Read_Sig-style signature with an explicit SEC1 public key.
pub fn verify_with_key(public_key: &[u8], uid: &[u8], signature: &[u8]) -> AppResult<bool> {
    if uid.len() != UID_LEN {
        return Err(AppError::input(format!(
            "The originality signature covers a {UID_LEN}-byte UID; got {} bytes",
            uid.len()
        )));
    }
    if signature.len() != SIGNATURE_LEN {
        return Err(AppError::input(format!(
            "The originality signature must be {SIGNATURE_LEN} bytes; got {}",
            signature.len()
        )));
    }
    let key = VerifyingKey::from_sec1_bytes(public_key)
        .map_err(|_| AppError::input("Invalid secp224r1 public key"))?;
    // r or s equal to zero or not below the curve order: not a valid signature.
    let Ok(sig) = Signature::from_slice(signature) else {
        return Ok(false);
    };
    let mut prehash = [0u8; FIELD_LEN];
    prehash[FIELD_LEN - UID_LEN..].copy_from_slice(uid);
    Ok(key.verify_prehash(&prehash, &sig).is_ok())
}

/// Builds the UI result from a UID and the signature (if it could be read).
pub fn check(uid: &[u8], signature: Option<&[u8]>) -> OriginalityResult {
    let uid_hex = hex::encode_upper(uid);
    let Some(sig) = signature else {
        return OriginalityResult {
            uid: uid_hex,
            signature: None,
            valid: None,
            message:
                "The signature could not be read (with Random ID enabled, authenticate first)."
                    .to_string(),
        };
    };
    let sig_hex = Some(hex::encode_upper(sig));
    match verify_signature(uid, sig) {
        Ok(true) => OriginalityResult {
            uid: uid_hex,
            signature: sig_hex,
            valid: Some(true),
            message: "Valid NXP originality signature: this is a genuine NXP NTAG 424 DNA.".to_string(),
        },
        Ok(false) => OriginalityResult {
            uid: uid_hex,
            signature: sig_hex,
            valid: Some(false),
            message: "The originality signature does not match the NXP public key: the tag may not be genuine."
                .to_string(),
        },
        Err(e) => OriginalityResult { uid: uid_hex, signature: sig_hex, valid: None, message: e.to_string() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // AN12196 Rev 2.0, §7.2 Table 30: Read_Sig of UID 04518DFAA96180.
    const UID: &str = "04518DFAA96180";
    const SIG: &str = "D1940D17CFEDA4BFF80359AB975F9F6514313E8F90C1D3CAAF5941AD\
                       744A1CDF9A83F883CAFE0FE95D1939B1B7E47113993324473B785D21";

    fn h(s: &str) -> Vec<u8> {
        hex::decode(s.replace(' ', "")).unwrap()
    }

    #[test]
    fn an12196_signature_is_valid() {
        assert!(verify_signature(&h(UID), &h(SIG)).unwrap());
        let r = check(&h(UID), Some(&h(SIG)));
        assert_eq!(r.valid, Some(true));
        assert_eq!(r.uid, UID);
    }

    #[test]
    fn altered_uid_or_signature_fails() {
        let mut uid = h(UID);
        uid[6] ^= 1;
        assert!(!verify_signature(&uid, &h(SIG)).unwrap());
        let mut sig = h(SIG);
        sig[40] ^= 0x80;
        assert!(!verify_signature(&h(UID), &sig).unwrap());
        assert!(!verify_signature(&h(UID), &[0u8; 56]).unwrap());
        assert_eq!(check(&uid, Some(&h(SIG))).valid, Some(false));
    }

    #[test]
    fn bad_lengths_and_missing_signature() {
        assert_eq!(
            verify_signature(&h(UID)[..4], &h(SIG)).unwrap_err().code(),
            "input"
        );
        assert!(verify_signature(&h(UID), &h(SIG)[..55]).is_err());
        let r = check(&h(UID), None);
        assert_eq!(r.valid, None);
        assert!(r.signature.is_none());
        assert_eq!(check(&h(UID), Some(&[1, 2, 3])).valid, None);
    }
}
