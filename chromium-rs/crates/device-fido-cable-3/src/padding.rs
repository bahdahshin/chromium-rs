// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Padding for post-handshake CBOR messages, from `EncodePaddedCBORMap` and
//! `DecodePaddedCBORMap` in `v2_handshake.cc`.
//!
//! Two formats are accepted when decoding. Both can be told apart, so the
//! decoder tries the newer one first. The older one is kept for
//! compatibility with peers that send it.

use crate::constants::POST_HANDSHAKE_MSG_PADDING_GRANULARITY;
use crate::traits::{CborCodec, CborValue, MapValue};

/// `EncodePaddedCBORMap`. The output is a multiple of the granularity. The
/// last two bytes give the number of padding bytes before them, in native
/// byte order.
pub fn encode_padded_cbor_map(codec: &impl CborCodec, map: &MapValue) -> Option<Vec<u8>> {
    const G: usize = POST_HANDSHAKE_MSG_PADDING_GRANULARITY;
    let mut bytes = codec.write(&CborValue::Map(map.clone()))?;

    // The length field takes two bytes, so the total is rounded up after them.
    let padded_size = bytes.len().checked_add(2)?.checked_add(G - 1)? & !(G - 1);
    let num_padding_bytes = padded_size - bytes.len() - 2;
    let num_padding_bytes = u16::try_from(num_padding_bytes).ok()?;

    bytes.resize(padded_size - 2, 0);
    bytes.extend_from_slice(&num_padding_bytes.to_ne_bytes());
    Some(bytes)
}

/// `DecodePaddedCBORMap`. Tries the current format, then the old one. Returns
/// the decoded value only if it is a map.
pub fn decode_padded_cbor_map(codec: &impl CborCodec, input: &[u8]) -> Option<CborValue> {
    decode_padded_cbor_map16(codec, input).or_else(|| decode_padded_cbor_map8(codec, input))
}

/// The current format: a native-endian `u16` length at the end.
fn decode_padded_cbor_map16(codec: &impl CborCodec, input: &[u8]) -> Option<CborValue> {
    let (rest, length_bytes) = input.split_last_chunk::<2>()?;
    let padding_length = usize::from(u16::from_ne_bytes(*length_bytes));
    let unpadded = rest.get(..rest.len().checked_sub(padding_length)?)?;
    let payload = codec.read(unpadded)?;
    payload.is_map().then_some(payload)
}

/// The old format: a single byte at the end, which is the padding length
/// minus one.
fn decode_padded_cbor_map8(codec: &impl CborCodec, input: &[u8]) -> Option<CborValue> {
    let (&last, _) = input.split_last()?;
    let padding_length = usize::from(last);
    let end = input.len().checked_sub(padding_length.checked_add(1)?)?;
    let payload = codec.read(input.get(..end)?)?;
    payload.is_map().then_some(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestCbor;

    #[test]
    fn padded_cbor_round_trips_and_has_the_granularity() {
        let codec = TestCbor;
        let encoded = encode_padded_cbor_map(&codec, &MapValue::new());
        let encoded = encoded.unwrap_or_default();
        assert_eq!(encoded.len(), POST_HANDSHAKE_MSG_PADDING_GRANULARITY);
        let decoded = decode_padded_cbor_map(&codec, &encoded);
        assert_eq!(decoded.map(|v| map_len(&v)), Some(0));

        let mut map2 = MapValue::new();
        let blob = vec![0u8; POST_HANDSHAKE_MSG_PADDING_GRANULARITY];
        map2.insert(CborValue::Integer(1), CborValue::ByteString(blob));
        let encoded = encode_padded_cbor_map(&codec, &map2);
        let encoded = encoded.unwrap_or_default();
        assert_eq!(encoded.len(), POST_HANDSHAKE_MSG_PADDING_GRANULARITY * 2);
        let decoded = decode_padded_cbor_map(&codec, &encoded);
        assert_eq!(decoded.map(|v| map_len(&v)), Some(1));
    }

    #[test]
    fn old_padding_format_still_decodes() {
        let codec = TestCbor;
        for i in 0..512usize {
            let mut map = MapValue::new();
            map.insert(CborValue::Integer(1), CborValue::ByteString(vec![0; i]));
            let encoded = old_encode_padded_cbor_map(&codec, map);
            let Some(encoded) = encoded else {
                panic!("old encoding failed for length {i}");
            };
            assert!(
                decode_padded_cbor_map(&codec, &encoded).is_some(),
                "length {i}"
            );
        }
    }

    fn map_len(value: &CborValue) -> usize {
        match value {
            CborValue::Map(m) => m.len(),
            _ => usize::MAX,
        }
    }

    /// `EncodePaddedCBORMapOld` from the unit test: pads to a multiple of 256
    /// and writes the padding length minus one in the last byte.
    fn old_encode_padded_cbor_map(codec: &impl CborCodec, map: MapValue) -> Option<Vec<u8>> {
        let mut bytes = codec.write(&CborValue::Map(map))?;
        let padded_size = bytes.len().checked_add(1)?.checked_add(255)? & !255;
        let extra_padding = padded_size.checked_sub(bytes.len())?;
        bytes.resize(padded_size, 0);
        let last = bytes.last_mut()?;
        *last = u8::try_from(extra_padding.checked_sub(1)?).ok()?;
        Some(bytes)
    }
}
