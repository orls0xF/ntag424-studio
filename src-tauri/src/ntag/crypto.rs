//! AES-128 primitives used by NTAG 424 DNA secure messaging.
//!
//! CBC, ECB and CMAC are built directly on the `aes` block cipher so the
//! behaviour is explicit and easy to check against NXP AN12196 vectors.
//! All functions work on whole 16-byte blocks: callers pad first.

use aes::Aes128;
use aes::cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};

pub const BLOCK: usize = 16;
pub type Key16 = [u8; 16];
pub const ZERO_IV: [u8; 16] = [0u8; 16];

/// Builds the cipher from a borrowed key: no unwiped copy of the key is made
/// (the `aes` crate wipes its round keys on drop with the `zeroize` feature).
fn cipher(key: &Key16) -> Aes128 {
    Aes128::new(key.into())
}

/// AES-128 encryption of a single block.
pub fn aes_ecb_encrypt_block(key: &Key16, block: &[u8; 16]) -> [u8; 16] {
    let mut b = Array::from(*block);
    cipher(key).encrypt_block(&mut b);
    b.into()
}

/// AES-128 decryption of a single block.
pub fn aes_ecb_decrypt_block(key: &Key16, block: &[u8; 16]) -> [u8; 16] {
    let mut b = Array::from(*block);
    cipher(key).decrypt_block(&mut b);
    b.into()
}

/// AES-128-CBC encryption without padding. `data.len()` must be a multiple of 16.
pub fn aes_cbc_encrypt(key: &Key16, iv: &[u8; 16], data: &[u8]) -> Vec<u8> {
    assert!(
        data.len().is_multiple_of(BLOCK),
        "CBC input must be block aligned"
    );
    let c = cipher(key);
    let mut prev = *iv;
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(BLOCK) {
        let mut b = [0u8; 16];
        for i in 0..BLOCK {
            b[i] = chunk[i] ^ prev[i];
        }
        let mut a = Array::from(b);
        c.encrypt_block(&mut a);
        prev = a.into();
        out.extend_from_slice(&prev);
    }
    out
}

/// AES-128-CBC decryption without padding. `data.len()` must be a multiple of 16.
pub fn aes_cbc_decrypt(key: &Key16, iv: &[u8; 16], data: &[u8]) -> Vec<u8> {
    assert!(
        data.len().is_multiple_of(BLOCK),
        "CBC input must be block aligned"
    );
    let c = cipher(key);
    let mut prev = *iv;
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(BLOCK) {
        let mut cur = [0u8; 16];
        cur.copy_from_slice(chunk);
        let mut a = Array::from(cur);
        c.decrypt_block(&mut a);
        let d: [u8; 16] = a.into();
        for i in 0..BLOCK {
            out.push(d[i] ^ prev[i]);
        }
        prev = cur;
    }
    out
}

pub(crate) fn dbl(b: &[u8; 16]) -> [u8; 16] {
    let mut out = [0u8; 16];
    let mut carry = 0u8;
    for i in (0..16).rev() {
        out[i] = (b[i] << 1) | carry;
        carry = b[i] >> 7;
    }
    if b[0] & 0x80 != 0 {
        out[15] ^= 0x87;
    }
    out
}

/// AES-CMAC (RFC 4493 / NIST SP 800-38B), full 16-byte tag.
pub fn cmac(key: &Key16, msg: &[u8]) -> [u8; 16] {
    let l = aes_ecb_encrypt_block(key, &[0u8; 16]);
    let k1 = dbl(&l);
    let k2 = dbl(&k1);
    let n = if msg.is_empty() {
        1
    } else {
        msg.len().div_ceil(BLOCK)
    };
    let complete = !msg.is_empty() && msg.len().is_multiple_of(BLOCK);
    let mut last = [0u8; 16];
    let start = (n - 1) * BLOCK;
    let rem = &msg[start..];
    if complete {
        for i in 0..BLOCK {
            last[i] = rem[i] ^ k1[i];
        }
    } else {
        last[..rem.len()].copy_from_slice(rem);
        last[rem.len()] = 0x80;
        for i in 0..BLOCK {
            last[i] ^= k2[i];
        }
    }
    let c = cipher(key);
    let mut x = [0u8; 16];
    for blk in 0..n - 1 {
        let chunk = &msg[blk * BLOCK..blk * BLOCK + BLOCK];
        let mut y = [0u8; 16];
        for i in 0..BLOCK {
            y[i] = x[i] ^ chunk[i];
        }
        let mut a = Array::from(y);
        c.encrypt_block(&mut a);
        x = a.into();
    }
    let mut y = [0u8; 16];
    for i in 0..BLOCK {
        y[i] = x[i] ^ last[i];
    }
    let mut a = Array::from(y);
    c.encrypt_block(&mut a);
    a.into()
}

/// NTAG 424 truncated MAC: the 8 bytes at odd indices (1, 3, …, 15) of the full CMAC.
pub fn mac_truncate(full: &[u8; 16]) -> [u8; 8] {
    let mut o = [0u8; 8];
    for i in 0..8 {
        o[i] = full[1 + 2 * i];
    }
    o
}

/// CMAC followed by NTAG truncation.
pub fn cmac_t(key: &Key16, msg: &[u8]) -> [u8; 8] {
    mac_truncate(&cmac(key, msg))
}

/// Rotate left by one byte (RndA' / RndB').
pub fn rotl1(b: &[u8]) -> Vec<u8> {
    let mut v = b[1..].to_vec();
    v.push(b[0]);
    v
}

/// ISO/IEC 9797-1 method 2 padding: 0x80 then zeros up to a block boundary.
/// Always adds at least one byte (a full extra block if already aligned).
pub fn pad_m2(data: &[u8]) -> Vec<u8> {
    let mut v = data.to_vec();
    v.push(0x80);
    while !v.len().is_multiple_of(BLOCK) {
        v.push(0x00);
    }
    v
}

/// Remove ISO/IEC 9797-1 method 2 padding. Returns None if malformed.
pub fn unpad_m2(data: &[u8]) -> Option<Vec<u8>> {
    let pos = data.iter().rposition(|&b| b != 0x00)?;
    if data[pos] != 0x80 {
        return None;
    }
    Some(data[..pos].to_vec())
}

/// CRC32 as used for ChangeKey of keys 1..4 ("CRC32NK"): IEEE 802.3 polynomial,
/// reflected, init 0xFFFFFFFF, *without* final XOR (JAMCRC), little-endian bytes.
/// Verified against AN12196 by the session/command tests.
pub fn crc32_nk(data: &[u8]) -> [u8; 4] {
    let ieee = crc32fast::hash(data);
    (!ieee).to_le_bytes()
}

pub fn xor16(a: &Key16, b: &Key16) -> Key16 {
    let mut o = [0u8; 16];
    for i in 0..16 {
        o[i] = a[i] ^ b[i];
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> Vec<u8> {
        hex::decode(s.replace(' ', "")).unwrap()
    }
    fn k(s: &str) -> Key16 {
        h(s).try_into().unwrap()
    }

    // RFC 4493 test vectors.
    #[test]
    fn cmac_rfc4493() {
        let key = k("2b7e151628aed2a6abf7158809cf4f3c");
        assert_eq!(
            cmac(&key, &[]).to_vec(),
            h("bb1d6929e95937287fa37d129b756746")
        );
        assert_eq!(
            cmac(&key, &h("6bc1bee22e409f96e93d7e117393172a")).to_vec(),
            h("070a16b46b4d4144f79bdd9dd04a287c")
        );
        assert_eq!(
            cmac(
                &key,
                &h("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411")
            )
            .to_vec(),
            h("dfa66747de9ae63030ca32611497c827")
        );
        assert_eq!(
            cmac(&key, &h("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710")).to_vec(),
            h("51f0bebf7e3b9d92fc49741779363cfe")
        );
    }
}
