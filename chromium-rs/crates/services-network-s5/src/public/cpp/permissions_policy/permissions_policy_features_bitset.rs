// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/permissions_policy/permissions_policy_features_bitset.{h,cc}`.

use chromium_mojom::services::network::public::mojom::permissions_policy::permissions_policy_feature::PermissionsPolicyFeature;

/// The number of bits: one for each feature value, from 0 to `kMaxValue`.
pub const PERMISSIONS_POLICY_FEATURES_BITSET_SIZE: usize =
    PermissionsPolicyFeature::kMaxValue as usize + 1;

/// The number of bytes that hold the bits.
pub const PERMISSIONS_POLICY_FEATURES_BITSET_ARRAY_SIZE: usize =
    1 + (PERMISSIONS_POLICY_FEATURES_BITSET_SIZE - 1) / 8;

/// `network::PermissionsPolicyFeaturesBitset`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PermissionsPolicyFeaturesBitset {
    /// The bits are stored from right to left: feature 0 is the least
    /// significant bit of the last byte.
    bitset: [u8; PERMISSIONS_POLICY_FEATURES_BITSET_ARRAY_SIZE],
}

impl PermissionsPolicyFeaturesBitset {
    /// Creates an empty bitset with the size of `PermissionsPolicyFeature`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Add`: adds `feature` to the bitset.
    ///
    /// # Panics
    ///
    /// Panics if the feature value is outside the bitset (the C++ `CHECK_LT`).
    pub fn add(&mut self, feature: PermissionsPolicyFeature) {
        let index = feature as usize;
        assert!(index < PERMISSIONS_POLICY_FEATURES_BITSET_SIZE);
        let internal_index = self.to_internal_index(index);
        let bitmask = Self::to_bitmask(index);
        if let Some(byte) = self.bitset.get_mut(internal_index) {
            *byte |= bitmask;
        }
    }

    /// `Contains(feature)`: whether `feature` is in the bitset.
    ///
    /// # Panics
    ///
    /// Panics if the feature value is outside the bitset.
    pub fn contains(&self, feature: PermissionsPolicyFeature) -> bool {
        self.contains_index(feature as usize)
    }

    /// `Contains(size_t index)`. Carved out of the public method because the
    /// enum values are not sequential.
    fn contains_index(&self, index: usize) -> bool {
        assert!(index < PERMISSIONS_POLICY_FEATURES_BITSET_SIZE);
        let internal_index = self.to_internal_index(index);
        let bitmask = Self::to_bitmask(index);
        self.bitset
            .get(internal_index)
            .is_some_and(|byte| byte & bitmask != 0)
    }

    /// `Serialize`: the bytes from the first non-zero byte on, since the
    /// leftmost bytes are zero. The result is binary, so it is a `Vec<u8>`.
    pub fn serialize(&self) -> Vec<u8> {
        let offset = self
            .bitset
            .iter()
            .position(|byte| *byte != 0)
            .unwrap_or(self.bitset.len());
        self.bitset.get(offset..).unwrap_or(&[]).to_vec()
    }

    /// `Deserialize(std::string_view data)`. Copies `data` to the end of the
    /// bitset and zeroes the rest. Returns false, and changes nothing, if
    /// `data` is longer than the bitset.
    #[must_use]
    pub fn deserialize(&mut self, data: &[u8]) -> bool {
        if data.len() > self.bitset.len() {
            return false;
        }
        let start = self.bitset.len() - data.len();
        if let Some(tail) = self.bitset.get_mut(start..) {
            tail.copy_from_slice(data);
        }
        // Zero out the rest of the bitset to clear any residual data.
        let zero_count = PERMISSIONS_POLICY_FEATURES_BITSET_ARRAY_SIZE - data.len();
        if let Some(head) = self.bitset.get_mut(..zero_count) {
            head.fill(0);
        }
        true
    }

    /// `bitset_size()`: the number of bits.
    pub fn bitset_size(&self) -> usize {
        PERMISSIONS_POLICY_FEATURES_BITSET_SIZE
    }

    /// `ToInternalIndex`: the byte that holds bit `index`.
    fn to_internal_index(self, index: usize) -> usize {
        // Bits are stored from right to left, so index 0 is in the last byte.
        (self.bitset.len() - 1).saturating_sub(index / 8)
    }

    /// `ToBitmask`: the bit of `index` inside its byte.
    fn to_bitmask(index: usize) -> u8 {
        1u8 << (index % 8)
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::permissions_policy::permissions_policy_feature::PermissionsPolicyFeature::{
        kNotFound, kScreenWakeLock, kUsb,
    };

    #[test]
    fn permissions_policy_features_bitset() {
        // Create a bitset and verify that it is initially empty.
        let mut bitset1 = PermissionsPolicyFeaturesBitset::new();
        assert_eq!(
            PERMISSIONS_POLICY_FEATURES_BITSET_SIZE,
            bitset1.bitset_size()
        );
        for i in 0..bitset1.bitset_size() {
            assert!(!bitset1.contains_index(i));
        }
        assert!(bitset1.serialize().is_empty());

        // Add some elements, and verify they can be looked up.
        bitset1.add(kNotFound);
        bitset1.add(kUsb);
        for i in 0..bitset1.bitset_size() {
            assert_eq!(bitset1.contains_index(i), i == 0 || i == 14);
        }

        // The trailing zeros are optimized away, so the result fits in 2 bytes.
        let serialized = bitset1.serialize();
        assert_eq!(serialized.len(), 2);
        assert_eq!(serialized[0], 0b0100_0000);
        assert_eq!(serialized[1], 0b0000_0001);

        // A new bitset from the serialized data has the same contents.
        let mut bitset2 = PermissionsPolicyFeaturesBitset::new();
        assert!(bitset2.deserialize(&serialized));
        assert_eq!(
            PERMISSIONS_POLICY_FEATURES_BITSET_SIZE,
            bitset2.bitset_size()
        );
        for i in 0..bitset2.bitset_size() {
            assert_eq!(bitset1.contains_index(i), bitset2.contains_index(i));
        }

        // Adding the same element a second time has no effect.
        bitset2.add(kScreenWakeLock);
        bitset2.add(kScreenWakeLock);
        for i in 0..bitset2.bitset_size() {
            assert_eq!(bitset2.contains_index(i), i == 0 || i == 14 || i == 31);
        }
        let serialized = bitset2.serialize();
        assert_eq!(serialized.len(), 4);
        assert_eq!(serialized[0], 0b1000_0000);
        assert_eq!(serialized[1], 0b0000_0000);
        assert_eq!(serialized[2], 0b0100_0000);
        assert_eq!(serialized[3], 0b0000_0001);
    }

    #[test]
    fn deserialize_too_large_data() {
        let data = vec![0xFF_u8; PERMISSIONS_POLICY_FEATURES_BITSET_ARRAY_SIZE + 1];
        let mut bitset = PermissionsPolicyFeaturesBitset::new();
        assert!(!bitset.deserialize(&data));
    }

    #[test]
    fn deserialize_partial_data() {
        let mut bitset = PermissionsPolicyFeaturesBitset::new();
        let data = b"\x01\x02\x03";
        assert!(bitset.deserialize(data));
        let mut expected = [0_u8; PERMISSIONS_POLICY_FEATURES_BITSET_ARRAY_SIZE];
        let n = PERMISSIONS_POLICY_FEATURES_BITSET_ARRAY_SIZE;
        expected[n - 3] = 0x01;
        expected[n - 2] = 0x02;
        expected[n - 1] = 0x03;
        assert_eq!(bitset.bitset, expected);
    }

    #[test]
    fn deserialize_repeatedly() {
        let mut bitset = PermissionsPolicyFeaturesBitset::new();
        let data1 = b"\xAA\xBB";
        assert!(bitset.deserialize(data1));
        let n = PERMISSIONS_POLICY_FEATURES_BITSET_ARRAY_SIZE;
        let mut expected1 = [0_u8; PERMISSIONS_POLICY_FEATURES_BITSET_ARRAY_SIZE];
        expected1[n - 2] = 0xAA;
        expected1[n - 1] = 0xBB;
        assert_eq!(bitset.bitset, expected1);
        let data2 = b"\xCC";
        assert!(bitset.deserialize(data2));
        let mut expected2 = [0_u8; PERMISSIONS_POLICY_FEATURES_BITSET_ARRAY_SIZE];
        expected2[n - 1] = 0xCC;
        assert_eq!(bitset.bitset, expected2);
    }
}
