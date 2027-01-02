// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/tab/storage_id.h` and `storage_id.cc`.
//!
//! `tabs_pb::Token` is generated from `chrome/browser/tab/protocol/token.proto`,
//! which has no Rust module in `chromium-proto`. The functions that convert a
//! token take it through [`TokenProto`], which the generated type implements.

use chromium_base::token::UnguessableToken;

/// `tabs::StorageId`.
pub type StorageId = UnguessableToken;

/// `tabs::kStorageIdBlobSizeBytes`: `sizeof(uint64_t) * 2`.
pub const STORAGE_ID_BLOB_SIZE_BYTES: usize = std::mem::size_of::<u64>() * 2;

/// The fields of `tabs_pb::Token`: two `uint64` values, `high` and `low`.
pub trait TokenProto {
    fn high(&self) -> u64;
    fn set_high(&mut self, high: u64);
    fn low(&self) -> u64;
    fn set_low(&mut self, low: u64);
}

/// `tabs::StorageIdToBlob`: the high and the low half, each as 8 little-endian
/// bytes.
pub fn storage_id_to_blob(id: StorageId) -> [u8; STORAGE_ID_BLOB_SIZE_BYTES] {
    let token = id.token();
    let mut blob = [0u8; STORAGE_ID_BLOB_SIZE_BYTES];
    let (high, low) = blob.split_at_mut(8);
    high.copy_from_slice(&token.high.to_le_bytes());
    low.copy_from_slice(&token.low.to_le_bytes());
    blob
}

/// `tabs::StorageIdFromBlob`.
///
/// # Panics
///
/// Panics if `id` is not `STORAGE_ID_BLOB_SIZE_BYTES` long, or if the two
/// halves are zero, as the C++ `CHECK`s do.
pub fn storage_id_from_blob(id: &[u8]) -> StorageId {
    assert_eq!(
        id.len(),
        STORAGE_ID_BLOB_SIZE_BYTES,
        "StorageIdFromBlob: wrong blob size"
    );
    let (high_bytes, low_bytes) = id.split_at(8);
    let high = u64_from_le(high_bytes);
    let low = u64_from_le(low_bytes);
    let Some(token) = UnguessableToken::deserialize(high, low) else {
        panic!("StorageIdFromBlob: the token is zero");
    };
    token
}

/// Reads eight little-endian bytes. The caller passes exactly eight bytes.
fn u64_from_le(bytes: &[u8]) -> u64 {
    let mut array = [0u8; 8];
    array.copy_from_slice(bytes);
    u64::from_le_bytes(array)
}

/// `tabs::StorageIdToTokenProto`.
pub fn storage_id_to_token_proto<T: TokenProto>(id: StorageId, token: &mut T) {
    let value = id.token();
    token.set_high(value.high);
    token.set_low(value.low);
}

/// `tabs::StorageIdFromTokenProto`.
///
/// # Panics
///
/// Panics if both halves of the token are zero, as the C++ `CHECK` does.
pub fn storage_id_from_token_proto<T: TokenProto>(token: &T) -> StorageId {
    let Some(id) = UnguessableToken::deserialize(token.high(), token.low()) else {
        panic!("StorageIdFromTokenProto: the token is zero");
    };
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeToken {
        high: u64,
        low: u64,
    }

    impl TokenProto for FakeToken {
        fn high(&self) -> u64 {
            self.high
        }
        fn set_high(&mut self, high: u64) {
            self.high = high;
        }
        fn low(&self) -> u64 {
            self.low
        }
        fn set_low(&mut self, low: u64) {
            self.low = low;
        }
    }

    #[test]
    fn blob_round_trip_and_layout() {
        let id = UnguessableToken::deserialize(0x0102_0304_0506_0708, 0x1112_1314_1516_1718)
            .expect("non-zero token");
        let blob = storage_id_to_blob(id);
        assert_eq!(
            blob,
            [
                0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, //
                0x18, 0x17, 0x16, 0x15, 0x14, 0x13, 0x12, 0x11,
            ]
        );
        assert_eq!(storage_id_from_blob(&blob), id);
    }

    #[test]
    fn token_proto_round_trip() {
        let id = UnguessableToken::deserialize(7, 9).expect("non-zero token");
        let mut token = FakeToken::default();
        storage_id_to_token_proto(id, &mut token);
        assert_eq!((token.high, token.low), (7, 9));
        assert_eq!(storage_id_from_token_proto(&token), id);
    }

    #[test]
    #[should_panic]
    fn blob_of_wrong_size_panics() {
        let _ = storage_id_from_blob(&[0u8; 8]);
    }

    #[test]
    #[should_panic]
    fn zero_token_proto_panics() {
        let _ = storage_id_from_token_proto(&FakeToken::default());
    }
}
