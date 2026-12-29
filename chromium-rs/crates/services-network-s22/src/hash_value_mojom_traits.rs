// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/hash_value_mojom_traits.{h,cc}`.

use net_base_s2::hash_value::SHA256HashValue;

/// `StructTraits<SHA256HashValueDataView, net::SHA256HashValue>::data`: the
/// 32 bytes of the hash, as the wire carries them.
pub fn data(value: &SHA256HashValue) -> &[u8; 32] {
    value
}

/// `StructTraits<...>::Read`: the hash from the wire bytes. Returns `None`
/// unless there are exactly 32 bytes.
pub fn read(bytes: &[u8]) -> Option<SHA256HashValue> {
    <[u8; 32]>::try_from(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialize_and_deserialize() {
        let original: SHA256HashValue = [
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D,
            0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B,
            0x1C, 0x1D, 0x1E, 0x1F,
        ];
        let copied = read(data(&original)).expect("32 bytes");
        assert_eq!(original, copied);
    }

    #[test]
    fn rejects_other_sizes() {
        assert_eq!(read(&[]), None);
        assert_eq!(read(&[0u8; 31]), None);
        assert_eq!(read(&[0u8; 33]), None);
    }
}
