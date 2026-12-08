//! APDU transport abstraction. The protocol code never talks to PC/SC directly,
//! so it can be unit-tested with scripted responses.

use crate::error::AppError;

/// Raw response: data bytes plus status word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub data: Vec<u8>,
    pub sw1: u8,
    pub sw2: u8,
}

impl Response {
    pub fn sw(&self) -> u16 {
        ((self.sw1 as u16) << 8) | self.sw2 as u16
    }
    pub fn is_ok(&self) -> bool {
        matches!(self.sw(), 0x9000 | 0x9100)
    }
    pub fn is_more(&self) -> bool {
        self.sw() == 0x91AF
    }
    pub fn from_raw(raw: &[u8]) -> Result<Self, AppError> {
        if raw.len() < 2 {
            return Err(AppError::protocol("response shorter than status word"));
        }
        let n = raw.len();
        Ok(Response {
            data: raw[..n - 2].to_vec(),
            sw1: raw[n - 2],
            sw2: raw[n - 1],
        })
    }
}

/// Anything that can exchange one APDU with the card.
pub trait Transport {
    fn transmit(&mut self, apdu: &[u8]) -> Result<Response, AppError>;
}

/// Build a native NTAG/DESFire command wrapped in ISO 7816-4: 90 CMD 00 00 Lc DATA 00.
pub fn wrap_native(cmd: u8, data: &[u8]) -> Vec<u8> {
    let mut v = vec![0x90, cmd, 0x00, 0x00];
    if !data.is_empty() {
        v.push(data.len() as u8);
        v.extend_from_slice(data);
    }
    v.push(0x00);
    v
}

/// Scripted transport for tests: checks each command and returns the paired response.
#[cfg(test)]
pub struct MockTransport {
    pub script: std::collections::VecDeque<(Vec<u8>, Vec<u8>)>,
    pub strict: bool,
}

#[cfg(test)]
impl MockTransport {
    pub fn new(pairs: &[(&str, &str)]) -> Self {
        let script = pairs
            .iter()
            .map(|(c, r)| {
                (
                    hex::decode(c.replace(' ', "")).unwrap(),
                    hex::decode(r.replace(' ', "")).unwrap(),
                )
            })
            .collect();
        MockTransport {
            script,
            strict: true,
        }
    }
}

#[cfg(test)]
impl Transport for MockTransport {
    fn transmit(&mut self, apdu: &[u8]) -> Result<Response, AppError> {
        let (expect, resp) = self.script.pop_front().expect("unexpected extra APDU");
        if self.strict {
            assert_eq!(
                hex::encode_upper(apdu),
                hex::encode_upper(&expect),
                "APDU mismatch"
            );
        }
        Response::from_raw(&resp)
    }
}
