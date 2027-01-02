// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/quick_pair/public/cpp/account_key_filter.{h,cc}`.
//!
//! The SHA-256 of `crypto::SHA256Hash` is taken from the caller as a
//! [`Primitives`] value, so that `is_account_key_in_filter` takes it as its
//! first argument.

use chromeos_ash_s43::not_discoverable_advertisement::NotDiscoverableAdvertisement;
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash;

/// The number of bits in a byte, `kBitsInByte`.
const BITS_IN_BYTE: u64 = 8;

/// The first byte of the account key for a SASS peripheral's most recently used
/// account key, `kRecentlyUsedByte`.
const RECENTLY_USED_BYTE: u8 = 0x05;

/// The first byte of the account key for a SASS peripheral's in-use account
/// key, `kInUseByte`.
const IN_USE_BYTE: u8 = 0x06;

/// `AccountKeyFilterTest`: tests whether `data` is in `bit_sets`, a Bloom filter.
///
/// The SHA-256 of `data` is read in 4-byte groups. Each group, as a big-endian
/// `u32`, is reduced modulo the number of bits, and the bit at that index must be
/// set.
fn account_key_filter_test(primitives: &dyn Primitives, data: &[u8], bit_sets: &[u8]) -> bool {
    let hashed = sha256_hash(primitives, data);
    for group in hashed.chunks_exact(4) {
        let hash = u32::from_be_bytes([group[0], group[1], group[2], group[3]]);
        let num_bits = bit_sets.len() as u64 * BITS_IN_BYTE;
        let n = u64::from(hash) % num_bits;
        let byte_index = (n / BITS_IN_BYTE) as usize;
        let bit_index = n % BITS_IN_BYTE;
        let byte = bit_sets.get(byte_index).copied().unwrap_or(0);
        let is_set = (byte >> bit_index) & 0x01 != 0;
        if !is_set {
            return false;
        }
    }
    true
}

/// `ash::quick_pair::AccountKeyFilter`: a Fast Pair Account Key Filter, which
/// tests account key membership.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountKeyFilter {
    bit_sets: Vec<u8>,
    salt_values: Vec<u8>,
}

impl AccountKeyFilter {
    /// `AccountKeyFilter(const NotDiscoverableAdvertisement&)`. The battery
    /// information of the advertisement, if any, is appended to the salt values.
    pub fn from_advertisement(advertisement: &NotDiscoverableAdvertisement) -> Self {
        let mut salt_values = advertisement.salt.clone();
        // If the advertisement contains battery information, then that information
        // was also appended to the account keys to generate the filter. We need to
        // do the same when checking for matches, so save the values in salt_values
        // for that purpose later.
        if let Some(battery) = &advertisement.battery_notification {
            salt_values.push(if battery.show_ui {
                0b0011_0011
            } else {
                0b0011_0100
            });
            salt_values.push(battery.left_bud_info.to_byte());
            salt_values.push(battery.right_bud_info.to_byte());
            salt_values.push(battery.case_info.to_byte());
        }
        Self {
            bit_sets: advertisement.account_key_filter.clone(),
            salt_values,
        }
    }

    /// `AccountKeyFilter(const std::vector<uint8_t>&, const std::vector<uint8_t>&)`.
    pub fn new(account_key_filter_bytes: Vec<u8>, salt_values: Vec<u8>) -> Self {
        Self {
            bit_sets: account_key_filter_bytes,
            salt_values,
        }
    }

    /// Tests whether `account_key_bytes` belong to this Account Key Filter. The
    /// return value may be a false positive, but will never be a false negative.
    pub fn is_account_key_in_filter(
        &self,
        primitives: &dyn Primitives,
        account_key_bytes: &[u8],
    ) -> bool {
        if self.bit_sets.is_empty() {
            return false;
        }

        // We first need to append the salt value to the input.
        let mut default_account_key = account_key_bytes.to_vec();
        default_account_key.extend_from_slice(&self.salt_values);

        // We need to try account keys with different first bytes in case the
        // peripheral is SASS.
        let mut recently_used_account_key = default_account_key.clone();
        if let Some(first) = recently_used_account_key.first_mut() {
            *first = RECENTLY_USED_BYTE;
        }
        let mut in_use_account_key = default_account_key.clone();
        if let Some(first) = in_use_account_key.first_mut() {
            *first = IN_USE_BYTE;
        }

        account_key_filter_test(primitives, &default_account_key, &self.bit_sets)
            || account_key_filter_test(primitives, &in_use_account_key, &self.bit_sets)
            || account_key_filter_test(primitives, &recently_used_account_key, &self.bit_sets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    const SALT: u8 = 0xC7;

    fn account_key_1() -> Vec<u8> {
        vec![
            0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0x00, 0xAA, 0xBB, 0xCC, 0xDD,
            0xEE, 0xFF,
        ]
    }

    fn filter_bytes_1() -> Vec<u8> {
        vec![0x0A, 0x42, 0x88, 0x10]
    }

    fn account_key_2() -> Vec<u8> {
        vec![
            0x11, 0x11, 0x22, 0x22, 0x33, 0x33, 0x44, 0x44, 0x55, 0x55, 0x66, 0x66, 0x77, 0x77,
            0x88, 0x88,
        ]
    }

    fn filter_bytes_1_and_2() -> Vec<u8> {
        vec![0x2F, 0xBA, 0x06, 0x42, 0x00]
    }

    fn primitives() -> ReferencePrimitives {
        ReferencePrimitives
    }

    #[test]
    fn empty_filter() {
        let filter = AccountKeyFilter::new(vec![], vec![]);
        assert!(!filter.is_account_key_in_filter(&primitives(), &account_key_1()));
        assert!(!filter.is_account_key_in_filter(&primitives(), &account_key_2()));
    }

    #[test]
    fn empty_vector_test() {
        assert!(!AccountKeyFilter::new(filter_bytes_1(), vec![SALT])
            .is_account_key_in_filter(&primitives(), &[]));
    }

    #[test]
    fn single_account_key_as_bytes() {
        assert!(AccountKeyFilter::new(filter_bytes_1(), vec![SALT])
            .is_account_key_in_filter(&primitives(), &account_key_1()));
    }

    #[test]
    fn two_account_keys_as_bytes() {
        let filter = AccountKeyFilter::new(filter_bytes_1_and_2(), vec![SALT]);
        assert!(filter.is_account_key_in_filter(&primitives(), &account_key_1()));
        assert!(filter.is_account_key_in_filter(&primitives(), &account_key_2()));
    }

    #[test]
    fn missing_account_key() {
        let account_key = vec![
            0x12, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0x00, 0xAA, 0xBB, 0xCC, 0xDD,
            0xEE, 0xFF,
        ];
        assert!(!AccountKeyFilter::new(filter_bytes_1(), vec![SALT])
            .is_account_key_in_filter(&primitives(), &account_key));
        assert!(!AccountKeyFilter::new(filter_bytes_1_and_2(), vec![SALT])
            .is_account_key_in_filter(&primitives(), &account_key));
    }

    #[test]
    fn with_battery_data() {
        let filter_with_battery = vec![0x4A, 0x00, 0xF0, 0x00];
        let battery_data = [0b0011_0011, 0b0100_0000, 0b0100_0000, 0b0100_0000];
        let mut salt_values = vec![SALT];
        salt_values.extend_from_slice(&battery_data);
        assert!(AccountKeyFilter::new(filter_with_battery, salt_values)
            .is_account_key_in_filter(&primitives(), &account_key_1()));
    }

    #[test]
    fn two_salt_bytes() {
        let account_key3 = vec![
            0x04, 0x70, 0xBA, 0xF8, 0x73, 0x19, 0xCE, 0xF3, 0xA7, 0x97, 0x78, 0x52, 0xB3, 0x4F,
            0x4C, 0xD8,
        ];
        let filter3 = vec![0xB8, 0x2A, 0x41, 0xE2, 0x21];
        let salt3 = [0x6C, 0xE5];
        let battery_data3 = [0x33, 0xE4, 0xE4, 0x4C];
        // Devices with battery data create account filters by concatenating data to
        // end of salt bytes.
        let mut salt_values = Vec::new();
        salt_values.extend_from_slice(&salt3);
        salt_values.extend_from_slice(&battery_data3);
        assert!(AccountKeyFilter::new(filter3, salt_values)
            .is_account_key_in_filter(&primitives(), &account_key3));
    }

    // Regression test for b/243855406.
    #[test]
    fn sass_enabled_peripheral() {
        // Values for SASS enabled Pixel Buds Pro that failed to subsequent pair prior
        // to ccrev.com/3953062 landing.
        // Value source: b/243855406#comment24.
        let account_key4 = vec![
            0x04, 0x3F, 0xC1, 0x8C, 0x63, 0xDC, 0x75, 0x1A, 0xE8, 0x1A, 0xCF, 0x65, 0x10, 0x15,
            0x1D, 0xB0,
        ];
        let filter4 = vec![0x19, 0x23, 0x50, 0xE8, 0x37, 0x68, 0xF0, 0x65, 0x22];
        let salt4 = [0xD7, 0xDE];
        let battery_data4 = [0x33, 0xE4, 0xE4, 0x64];
        let mut salt_values = Vec::new();
        salt_values.extend_from_slice(&salt4);
        salt_values.extend_from_slice(&battery_data4);
        assert!(AccountKeyFilter::new(filter4, salt_values)
            .is_account_key_in_filter(&primitives(), &account_key4));
    }
}
