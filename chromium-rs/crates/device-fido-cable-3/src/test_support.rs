// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test doubles for the traits in `traits`.
//!
//! `TestCbor` covers only the CBOR the tests write: integers, byte and text
//! strings, booleans and maps, with shortest-form headers. It rejects trailing
//! bytes and duplicate map keys. It is not a general CBOR codec.
//!
//! `NoCrypto` panics if it is called. Tests that use it must not reach a hash,
//! a cipher or a P-256 operation.

use std::collections::BTreeMap;

use crate::traits::{CborCodec, CborValue, Crypto};

pub struct TestCbor;

fn write_head(out: &mut Vec<u8>, major: u8, arg: u64) {
    let major = major << 5;
    if arg < 24 {
        out.push(major | arg as u8);
    } else if let Ok(v) = u8::try_from(arg) {
        out.push(major | 24);
        out.push(v);
    } else if let Ok(v) = u16::try_from(arg) {
        out.push(major | 25);
        out.extend_from_slice(&v.to_be_bytes());
    } else if let Ok(v) = u32::try_from(arg) {
        out.push(major | 26);
        out.extend_from_slice(&v.to_be_bytes());
    } else {
        out.push(major | 27);
        out.extend_from_slice(&arg.to_be_bytes());
    }
}

fn write_value(out: &mut Vec<u8>, value: &CborValue) -> Option<()> {
    match value {
        CborValue::Integer(v) => {
            if *v >= 0 {
                write_head(out, 0, u64::try_from(*v).ok()?);
            } else {
                write_head(out, 1, u64::try_from(-1 - *v).ok()?);
            }
        }
        CborValue::ByteString(bytes) => {
            write_head(out, 2, u64::try_from(bytes.len()).ok()?);
            out.extend_from_slice(bytes);
        }
        CborValue::TextString(text) => {
            write_head(out, 3, u64::try_from(text.len()).ok()?);
            out.extend_from_slice(text.as_bytes());
        }
        CborValue::Bool(v) => out.push(if *v { 0xf5 } else { 0xf4 }),
        CborValue::Map(map) => {
            write_head(out, 5, u64::try_from(map.len()).ok()?);
            for (k, v) in map {
                write_value(out, k)?;
                write_value(out, v)?;
            }
        }
    }
    Some(())
}

fn read_arg(info: u8, bytes: &[u8], pos: &mut usize) -> Option<u64> {
    let width = match info {
        0..=23 => return Some(u64::from(info)),
        24 => 1,
        25 => 2,
        26 => 4,
        27 => 8,
        _ => return None,
    };
    let raw = take(bytes, pos, width)?;
    let mut buf = [0u8; 8];
    buf.get_mut(8 - width..)?.copy_from_slice(raw);
    Some(u64::from_be_bytes(buf))
}

fn take<'a>(bytes: &'a [u8], pos: &mut usize, len: usize) -> Option<&'a [u8]> {
    let end = pos.checked_add(len)?;
    let out = bytes.get(*pos..end)?;
    *pos = end;
    Some(out)
}

fn read_value(bytes: &[u8], pos: &mut usize) -> Option<CborValue> {
    let initial = *bytes.get(*pos)?;
    *pos += 1;
    let major = initial >> 5;
    let info = initial & 0x1f;
    if major == 7 {
        return match info {
            20 => Some(CborValue::Bool(false)),
            21 => Some(CborValue::Bool(true)),
            _ => None,
        };
    }
    let arg = read_arg(info, bytes, pos)?;
    match major {
        0 => Some(CborValue::Integer(i64::try_from(arg).ok()?)),
        1 => Some(CborValue::Integer(-1 - i64::try_from(arg).ok()?)),
        2 => {
            let len = usize::try_from(arg).ok()?;
            Some(CborValue::ByteString(take(bytes, pos, len)?.to_vec()))
        }
        3 => {
            let len = usize::try_from(arg).ok()?;
            let text = std::str::from_utf8(take(bytes, pos, len)?).ok()?;
            Some(CborValue::TextString(text.to_owned()))
        }
        5 => {
            let mut map = BTreeMap::new();
            for _ in 0..arg {
                let key = read_value(bytes, pos)?;
                let value = read_value(bytes, pos)?;
                if map.insert(key, value).is_some() {
                    return None;
                }
            }
            Some(CborValue::Map(map))
        }
        _ => None,
    }
}

impl CborCodec for TestCbor {
    fn read(&self, bytes: &[u8]) -> Option<CborValue> {
        let mut pos = 0;
        let value = read_value(bytes, &mut pos)?;
        (pos == bytes.len()).then_some(value)
    }

    fn write(&self, value: &CborValue) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        write_value(&mut out, value)?;
        Some(out)
    }
}

pub struct NoCrypto;

impl Crypto for NoCrypto {
    type Key = ();
    type Point = ();
    fn sha256(&self, _: &[u8]) -> [u8; 32] {
        panic!("the hash is not expected in this test")
    }
    fn hmac_sha256(&self, _: &[u8], _: &[u8]) -> [u8; 32] {
        panic!("HMAC is not expected in this test")
    }
    fn hkdf_sha256(&self, _: &mut [u8], _: &[u8], _: &[u8], _: &[u8]) {
        panic!("HKDF is not expected in this test")
    }
    fn aes256_encrypt_block(&self, _: &[u8; 32], _: &[u8; 16]) -> [u8; 16] {
        panic!("AES is not expected in this test")
    }
    fn aes256_decrypt_block(&self, _: &[u8; 32], _: &[u8; 16]) -> [u8; 16] {
        panic!("AES is not expected in this test")
    }
    fn aes256_gcm_seal(&self, _: &[u8; 32], _: &[u8; 12], _: &[u8]) -> Vec<u8> {
        panic!("AES-GCM is not expected in this test")
    }
    fn aes256_gcm_open(&self, _: &[u8; 32], _: &[u8; 12], _: &[u8]) -> Option<Vec<u8>> {
        panic!("AES-GCM is not expected in this test")
    }
    fn p256_key_from_seed(&self, _: &[u8; 32]) -> Option<()> {
        panic!("P-256 is not expected in this test")
    }
    fn p256_generate_key(&self) -> Option<()> {
        panic!("P-256 is not expected in this test")
    }
    fn p256_public_uncompressed(&self, _: &()) -> [u8; 65] {
        panic!("P-256 is not expected in this test")
    }
    fn p256_public_compressed(&self, _: &()) -> [u8; 33] {
        panic!("P-256 is not expected in this test")
    }
    fn p256_point_from_x962(&self, _: &[u8]) -> Option<()> {
        panic!("P-256 is not expected in this test")
    }
    fn p256_point_to_uncompressed(&self, _: &()) -> [u8; 65] {
        panic!("P-256 is not expected in this test")
    }
    fn p256_ecdh(&self, _: &(), _: &()) -> Option<[u8; 32]> {
        panic!("P-256 is not expected in this test")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cbor_round_trips_the_types_used() {
        let codec = TestCbor;
        let value = CborValue::Map(BTreeMap::from([
            (CborValue::Integer(1), CborValue::ByteString(vec![0; 300])),
            (CborValue::Integer(-5), CborValue::TextString("ga".into())),
            (CborValue::Integer(4), CborValue::Bool(true)),
        ]));
        let bytes = codec.write(&value);
        assert_eq!(bytes.as_deref().and_then(|b| codec.read(b)), Some(value));
    }

    #[test]
    fn test_cbor_rejects_trailing_bytes_and_duplicate_keys() {
        let codec = TestCbor;
        assert_eq!(codec.read(&[0xa0, 0x00]), None);
        assert_eq!(codec.read(&[0xa2, 0x01, 0x00, 0x01, 0x00]), None);
    }
}
