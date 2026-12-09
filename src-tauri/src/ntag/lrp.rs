//! Leakage Resilient Primitive (NXP AN12304 §2): secret plaintexts, updated
//! keys, LRP evaluation, LRICB encryption and CMAC-LRP, with m = 4 (nibbles).
//!
//! An [`LrpKey`] is what the datasheet calls an LRP key: the 16 secret
//! plaintexts of a base key plus one updated key. It is wiped on drop and has
//! no `Debug`.

use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use super::crypto::{BLOCK, Key16, aes_ecb_decrypt_block, aes_ecb_encrypt_block, dbl};

const UPPER: [u8; 16] = [0x55; 16];
const LOWER: [u8; 16] = [0xAA; 16];

/// Algorithm 1: the 16 secret plaintexts of `key`.
fn generate_plaintexts(key: &Key16) -> Zeroizing<[[u8; 16]; 16]> {
    let mut p = Zeroizing::new([[0u8; 16]; 16]);
    let mut h = Zeroizing::new(aes_ecb_encrypt_block(key, &UPPER));
    for pi in p.iter_mut() {
        *pi = aes_ecb_encrypt_block(&h, &LOWER);
        *h = aes_ecb_encrypt_block(&h, &UPPER);
    }
    p
}

/// Algorithm 2: updated key number `index` of `key`.
fn updated_key(key: &Key16, index: usize) -> Zeroizing<Key16> {
    let mut h = Zeroizing::new(aes_ecb_encrypt_block(key, &LOWER));
    for _ in 0..index {
        *h = aes_ecb_encrypt_block(&h, &UPPER);
    }
    Zeroizing::new(aes_ecb_encrypt_block(&h, &LOWER))
}

/// Secret plaintexts plus one updated key.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct LrpKey {
    p: [[u8; 16]; 16],
    k: Key16,
}

impl LrpKey {
    /// LRP key of `key` with updated key number `index` (0 = MAC and PICCData,
    /// 1 = encryption).
    pub fn new(key: &Key16, index: usize) -> Self {
        LrpKey {
            p: *generate_plaintexts(key),
            k: *updated_key(key, index),
        }
    }

    /// Session keys from a master key: `(MAC = updated key 0, ENC = updated key 1)`.
    pub fn pair(master: &Key16) -> (Self, Self) {
        let p = generate_plaintexts(master);
        (
            LrpKey {
                p: *p,
                k: *updated_key(master, 0),
            },
            LrpKey {
                p: *p,
                k: *updated_key(master, 1),
            },
        )
    }

    /// Algorithm 3 on a nibble string (most significant first).
    pub fn eval_nibbles(&self, nibbles: &[u8], finalize: bool) -> [u8; 16] {
        let mut y = Zeroizing::new(self.k);
        for &n in nibbles {
            *y = aes_ecb_encrypt_block(&y, &self.p[usize::from(n & 0x0F)]);
        }
        if finalize {
            *y = aes_ecb_encrypt_block(&y, &[0u8; 16]);
        }
        *y
    }

    /// Algorithm 3 on bytes, finalized.
    pub fn eval(&self, x: &[u8]) -> [u8; 16] {
        let nibbles: Zeroizing<Vec<u8>> =
            Zeroizing::new(x.iter().flat_map(|b| [b >> 4, b & 0x0F]).collect());
        self.eval_nibbles(&nibbles, true)
    }

    /// LRICB encryption (Algorithm 4) of block-aligned data; `ctr` is the
    /// big-endian counter, advanced by one per block.
    pub fn encrypt(&self, ctr: &mut [u8], data: &[u8]) -> Vec<u8> {
        self.lricb(ctr, data, true)
    }

    /// LRICB decryption (Algorithm 5); `ctr` as in [`Self::encrypt`].
    pub fn decrypt(&self, ctr: &mut [u8], data: &[u8]) -> Vec<u8> {
        self.lricb(ctr, data, false)
    }

    fn lricb(&self, ctr: &mut [u8], data: &[u8], enc: bool) -> Vec<u8> {
        assert!(
            data.len().is_multiple_of(BLOCK),
            "LRICB input must be block aligned"
        );
        let mut out = Vec::with_capacity(data.len());
        for chunk in data.chunks(BLOCK) {
            let k = Zeroizing::new(self.eval(ctr));
            let mut b = [0u8; 16];
            b.copy_from_slice(chunk);
            let r = if enc {
                aes_ecb_encrypt_block(&k, &b)
            } else {
                aes_ecb_decrypt_block(&k, &b)
            };
            out.extend_from_slice(&r);
            b.zeroize();
            increment(ctr);
        }
        out
    }

    /// CMAC-LRP (Algorithm 6), full 16 bytes.
    pub fn cmac(&self, msg: &[u8]) -> [u8; 16] {
        let k1 = Zeroizing::new(dbl(&self.eval(&[0u8; 16])));
        let k2 = Zeroizing::new(dbl(&k1));
        let n = msg.len().div_ceil(BLOCK).max(1);
        let complete = !msg.is_empty() && msg.len().is_multiple_of(BLOCK);
        let mut x = Zeroizing::new([0u8; 16]);
        for (i, chunk) in msg
            .chunks(BLOCK)
            .chain(msg.is_empty().then_some(&[][..]))
            .enumerate()
        {
            let mut y = [0u8; 16];
            y[..chunk.len()].copy_from_slice(chunk);
            if i == n - 1 {
                let sub = if complete {
                    &k1
                } else {
                    y[chunk.len()] = 0x80;
                    &k2
                };
                for j in 0..BLOCK {
                    y[j] ^= sub[j];
                }
            }
            for j in 0..BLOCK {
                y[j] ^= x[j];
            }
            *x = self.eval(&y);
            y.zeroize();
        }
        *x
    }
}

/// Big-endian increment modulo 2^(8·len).
fn increment(ctr: &mut [u8]) {
    for b in ctr.iter_mut().rev() {
        *b = b.wrapping_add(1);
        if *b != 0 {
            break;
        }
    }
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

    // AN12304 §3.1 (plaintexts and updated keys) and §3.2 (LRP Eval).
    #[test]
    fn an12304_plaintexts_updated_keys_eval() {
        let base = k("567826B8DA8E768432A9548DBE4AA3A0");
        let p = generate_plaintexts(&base);
        assert_eq!(p[0].to_vec(), h("AC20D39F5341FE98DFCA21DA86BA7914"));
        assert_eq!(p[15].to_vec(), h("71B444AF257A93215311D758DD333247"));
        assert_eq!(
            updated_key(&base, 0).to_vec(),
            h("163D14ED24ED935373568EC521E96CF4")
        );
        assert_eq!(
            updated_key(&base, 2).to_vec(),
            h("FE30AB50467E61783BFE6B5E0560160E")
        );
        for (key, iv, fin, uk, res) in [
            (
                "567826B8DA8E768432A9548DBE4AA3A0",
                "1359",
                true,
                2,
                "1BA2C0C578996BC497DD181C6885A9DD",
            ),
            (
                "B65557CE0E9B4C5886F232200113562B",
                "BB4FCF27C94076F756AB030D",
                false,
                1,
                "6FDFA8D2A6AA8476BF94E71F25637F96",
            ),
            (
                "C48A8E8B16571645A1557825AA66AC91",
                "1F0B7C0DB12889CA436CABB78BE42F9",
                true,
                3,
                "51296B5E6D3B8DB8A1A7399760A19189",
            ),
        ] {
            let nibbles: Vec<u8> = iv.chars().map(|c| c.to_digit(16).unwrap() as u8).collect();
            let r = LrpKey::new(&k(key), uk).eval_nibbles(&nibbles, fin);
            assert_eq!(r.to_vec(), h(res), "{iv}");
        }
    }

    // AN12304 §3.3 (LRICB, k0), including padding and counter wrap.
    #[test]
    fn an12304_lricb() {
        for (key, iv, pt, ct) in [
            (
                "E0C4935FF0C254CD2CEF8FDDC32460CF",
                "C3315DBF",
                "012D7F1653CAF6503C6AB0C1010E8CB080000000000000000000000000000000",
                "FCBBACAA4F29182464F99DE41085266F480E863E487BAAF687B43ED1ECE0D623",
            ),
            (
                "EFA5B7429CD153BF0086DEF900C0F235",
                "9036FFFF",
                "E7F61E012F4F3255312BA68B1D2FDABF",
                "EA6E09AC2FB97E102D8CA64C1CBC0C0C",
            ),
            (
                "9D813134CFDEE9D58755DEACD4AF72A7",
                "FFFFFFFF",
                "27800000000000000000000000000000",
                "F5833FC397356EA3D9ECADBB9F6FE440",
            ),
        ] {
            let lk = LrpKey::new(&k(key), 0);
            let mut c = h(iv);
            assert_eq!(lk.encrypt(&mut c, &h(pt)), h(ct));
            let mut c = h(iv);
            assert_eq!(lk.decrypt(&mut c, &h(ct)), h(pt));
        }
    }

    // AN12304 §3.4 (CMAC-LRP, k0).
    #[test]
    fn an12304_cmac() {
        for (key, msg, mac) in [
            (
                "63A0169B4D9FE42C72B2784C806EAC21",
                "",
                "0E07C601970814A4176FDA633C6FC3DE",
            ),
            (
                "8195088CE6C393708EBBE6C7914ECB0B",
                "BBD5B85772C7",
                "AD8595E0B49C5C0DB18E77355F5AAFF6",
            ),
            (
                "7860B864632C6C8BC9A4C06D49D7E2AE",
                "DC7F",
                "59D3D3A4307A3BBD8E8E5F4B8E75510D",
            ),
        ] {
            assert_eq!(LrpKey::new(&k(key), 0).cmac(&h(msg)).to_vec(), h(mac));
        }
    }
}
