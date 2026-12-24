// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! QR code contents and the decimal encoding of their bytes, from the `qr`
//! namespace of `v2_handshake.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::strings::string_to_int;
use chromium_base::time::Clock;

use crate::constants::{
    FidoRequestType, RequestType, COMPRESSED_PUBLIC_KEY_SIZE, P256_X962_LENGTH, QR_KEY_SIZE,
    QR_SECRET_SIZE,
};
use crate::request_type::{request_type_from_string, request_type_to_string, should_offer_linking};
use crate::traits::{CborCodec, CborValue, Crypto};

/// The text before the digits, `"FIDO:/"`.
const PREFIX: &[u8] = b"FIDO:/";
/// `kAssignedDomains.size()`, written to the QR code as the number of known
/// domains.
const NUM_ASSIGNED_DOMAINS: i64 = 2;

/// `qr::Components`: the parsed elements of a QR code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Components {
    /// The X9.62 uncompressed public key of the device that showed the code.
    pub peer_identity: [u8; P256_X962_LENGTH],
    pub secret: [u8; QR_SECRET_SIZE],
    /// The number of registered tunnel server domains the showing device knows.
    pub num_known_domains: i64,
    /// Whether the showing device supports linking. `None` if absent.
    pub supports_linking: Option<bool>,
    /// The hinted request type. Defaults to `GetAssertion`.
    pub request_type: RequestType,
}

/// `qr::Parse`. Returns `None` on any malformed input.
pub fn parse<C: Crypto, B: CborCodec>(crypto: &C, codec: &B, qr_url: &str) -> Option<Components> {
    let (prefix, digits) = qr_url.as_bytes().split_at_checked(PREFIX.len())?;
    if !prefix.eq_ignore_ascii_case(PREFIX) {
        return None;
    }

    let qr_bytes = digits_to_bytes(digits)?;
    let CborValue::Map(map) = codec.read(&qr_bytes)? else {
        return None;
    };

    let compressed_public_key = map.get(&CborValue::Integer(0))?.as_byte_string()?;
    let qr_secret = map.get(&CborValue::Integer(1))?.as_byte_string()?;

    let secret: [u8; QR_SECRET_SIZE] = qr_secret.try_into().ok()?;
    let peer_identity = decompress_public_key(crypto, compressed_public_key)?;

    let mut ret = Components {
        peer_identity,
        secret,
        num_known_domains: 0,
        supports_linking: None,
        request_type: RequestType::Fido(FidoRequestType::GetAssertion),
    };
    if let Some(value) = map.get(&CborValue::Integer(2)) {
        ret.num_known_domains = value.as_integer()?;
    }
    if let Some(value) = map.get(&CborValue::Integer(4)) {
        ret.supports_linking = Some(value.as_bool()?);
    }
    if let Some(value) = map.get(&CborValue::Integer(5)) {
        ret.request_type = request_type_from_string(value.as_text()?);
    }
    Some(ret)
}

/// `DecompressPublicKey`. Turns a compressed key from a QR code into the
/// uncompressed form. Fails on any other length, or a point not on the curve.
fn decompress_public_key<C: Crypto>(
    crypto: &C,
    compressed: &[u8],
) -> Option<[u8; P256_X962_LENGTH]> {
    if compressed.len() != COMPRESSED_PUBLIC_KEY_SIZE {
        return None;
    }
    let point = crypto.p256_point_from_x962(compressed)?;
    Some(crypto.p256_point_to_uncompressed(&point))
}

/// `qr::Encode`. Returns `None` if the key cannot be derived, or the CBOR
/// encoding fails.
pub fn encode<C: Crypto, B: CborCodec>(
    crypto: &C,
    codec: &B,
    clock: &impl Clock,
    features: &FeatureList,
    qr_key: &[u8; QR_KEY_SIZE],
    request_type: RequestType,
) -> Option<String> {
    let (seed, secret) = qr_key.split_first_chunk::<32>()?;
    let key = crypto.p256_key_from_seed(seed)?;
    let compressed = crypto.p256_public_compressed(&key);

    let mut map = crate::traits::MapValue::new();
    map.insert(
        CborValue::Integer(0),
        CborValue::ByteString(compressed.to_vec()),
    );
    map.insert(
        CborValue::Integer(1),
        CborValue::ByteString(secret.to_vec()),
    );
    map.insert(
        CborValue::Integer(2),
        CborValue::Integer(NUM_ASSIGNED_DOMAINS),
    );
    map.insert(
        CborValue::Integer(3),
        CborValue::Integer(clock.now().to_time_t()),
    );
    map.insert(
        CborValue::Integer(4),
        CborValue::Bool(should_offer_linking(request_type, features)),
    );
    map.insert(
        CborValue::Integer(5),
        CborValue::TextString(request_type_to_string(request_type).to_owned()),
    );

    let data = codec.write(&CborValue::Map(map))?;
    Some(format!("FIDO:/{}", bytes_to_digits(&data)))
}

/// Chunks of 7 bytes become 17 digits. Shorter chunks use the fixed widths in
/// `WIDTHS`. See <https://www.imperialviolet.org/2021/08/26/qrencoding.html>.
const CHUNK_SIZE: usize = 7;
const CHUNK_DIGITS: usize = 17;
/// Digits needed for `n` bytes, indexed by `n`.
const WIDTHS: [usize; CHUNK_SIZE + 1] = [0, 3, 5, 8, 10, 13, 15, 17];

/// `qr::BytesToDigits`. The output is part of an external protocol, so it
/// must not change.
pub fn bytes_to_digits(input: &[u8]) -> String {
    let mut ret = String::new();
    for chunk in input.chunks(CHUNK_SIZE) {
        // The C++ copies the chunk into the low bytes of a native-endian
        // uint64, so the value is read back the same way.
        let mut buf = [0u8; 8];
        if let Some(dst) = buf.get_mut(..chunk.len()) {
            dst.copy_from_slice(chunk);
        }
        let value = u64::from_ne_bytes(buf);
        let width = WIDTHS.get(chunk.len()).copied().unwrap_or(0);
        ret.push_str(&format!("{value:0width$}"));
    }
    ret
}

/// Parses decimal digits with `StringToUint64`, which allows one leading `+`.
fn parse_digits(digits: &[u8]) -> Option<u64> {
    string_to_int::<u64>(std::str::from_utf8(digits).ok()?)
}

/// `qr::DigitsToBytes`. Returns `None` for non-digits, for impossible lengths,
/// and for values too large for their byte count.
pub fn digits_to_bytes(input: &[u8]) -> Option<Vec<u8>> {
    let mut ret = Vec::new();
    let mut rest = input;

    while rest.len() >= CHUNK_DIGITS {
        let (chunk, tail) = rest.split_at_checked(CHUNK_DIGITS)?;
        let value = parse_digits(chunk)?;
        if value >> (CHUNK_SIZE * 8) != 0 {
            return None;
        }
        ret.extend_from_slice(value.to_ne_bytes().get(..CHUNK_SIZE)?);
        rest = tail;
    }

    if !rest.is_empty() {
        let remaining_bytes = match rest.len() {
            3 => 1,
            5 => 2,
            8 => 3,
            10 => 4,
            13 => 5,
            15 => 6,
            _ => return None,
        };
        let value = parse_digits(rest)?;
        if value >> (remaining_bytes * 8) != 0 {
            return None;
        }
        ret.extend_from_slice(value.to_ne_bytes().get(..remaining_bytes)?);
    }
    Some(ret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_round_trip_for_every_length() {
        let test_data: Vec<u8> = (0..24u8)
            .map(|i| i.wrapping_mul(37).wrapping_add(11))
            .collect();
        for i in 0..test_data.len() {
            let prefix = test_data.get(..i).unwrap_or_default();
            let digits = bytes_to_digits(prefix);
            assert_eq!(digits_to_bytes(digits.as_bytes()), Some(prefix.to_vec()));
        }
    }

    #[test]
    fn digits_rejects_bad_input() {
        assert_eq!(digits_to_bytes(b"a"), None);
        assert_eq!(digits_to_bytes(b"ab"), None);
        assert_eq!(digits_to_bytes(b"abc"), None);
        // Three digits make one byte, but 999 > 0xff.
        assert_eq!(digits_to_bytes(b"999"), None);
        // Not in the C++ test.
        assert_eq!(digits_to_bytes(b"-12"), None);
        assert_eq!(digits_to_bytes(b" 12"), None);
    }

    /// Not a C++ test. `StringToUint64` allows one leading `+`.
    #[test]
    fn digits_accepts_a_leading_plus() {
        assert_eq!(digits_to_bytes(b"+12"), Some(vec![12]));
        assert_eq!(digits_to_bytes(b"++1"), None);
    }

    #[test]
    fn digits_accepts_only_possible_lengths_of_zeros() {
        let digits = [b'0'; 20];
        for i in 0..digits.len() {
            let Some(bytes) = digits.get(..i).and_then(digits_to_bytes) else {
                continue;
            };
            assert!(bytes.iter().all(|&v| v == 0));
        }
    }

    #[test]
    fn bytes_to_digits_has_a_fixed_encoding() {
        // The encoding is part of an external protocol.
        assert_eq!(bytes_to_digits(&[b'a', b'b', 255]), "16736865");
    }
}
