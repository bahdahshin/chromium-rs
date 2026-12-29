// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Decodes the Rice-encoded additions and removals of a V5 hash list.
//!
//! Port of
//! `components/safe_browsing/core/browser/db/v5_hash_list_rice_decoder.h` and
//! `.cc`. The C++ namespace `v5_hash_list_rice_decoder` is this module.

use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    HashList, HashList_CompressedAdditionsOneof,
};

use crate::v5_rice::{
    Uint256, V5DecodeResult, V5InputValidationResult, V5RiceDecoder, V5RiceInputValidator,
};

/// Decodes the additions in `hash_list` and writes them to `raw_additions` as
/// big-endian bytes. `raw_additions` must be empty.
///
/// Returns `Success` if decoding worked, or the error otherwise. A hash list
/// without additions counts as success. Callers validate with
/// [`validate_hash_list`] first.
///
/// # Panics
///
/// Panics if `raw_additions` is not empty, or on the inputs that
/// [`V5RiceDecoder::decode_prefixes`] checks.
pub fn decode_additions(hash_list: &HashList, raw_additions: &mut Vec<u8>) -> V5DecodeResult {
    assert!(raw_additions.is_empty(), "raw_additions must be empty");

    match &hash_list.compressed_additions {
        Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(additions)) => {
            V5RiceDecoder::decode_prefixes(
                additions.first_value,
                additions.rice_parameter,
                additions.entries_count,
                &additions.encoded_data,
                raw_additions,
            )
        }
        Some(HashList_CompressedAdditionsOneof::AdditionsEightBytes(additions)) => {
            V5RiceDecoder::decode_prefixes(
                additions.first_value,
                additions.rice_parameter,
                additions.entries_count,
                &additions.encoded_data,
                raw_additions,
            )
        }
        Some(HashList_CompressedAdditionsOneof::AdditionsSixteenBytes(additions)) => {
            let first_value =
                u128::from(additions.first_value_hi) << 64 | u128::from(additions.first_value_lo);
            V5RiceDecoder::decode_prefixes(
                first_value,
                additions.rice_parameter,
                additions.entries_count,
                &additions.encoded_data,
                raw_additions,
            )
        }
        Some(HashList_CompressedAdditionsOneof::AdditionsThirtyTwoBytes(additions)) => {
            let high = u128::from(additions.first_value_first_part) << 64
                | u128::from(additions.first_value_second_part);
            let low = u128::from(additions.first_value_third_part) << 64
                | u128::from(additions.first_value_fourth_part);
            V5RiceDecoder::decode_prefixes(
                Uint256::new(high, low),
                additions.rice_parameter,
                additions.entries_count,
                &additions.encoded_data,
                raw_additions,
            )
        }
        None => V5DecodeResult::Success,
    }
}

/// Decodes the removals in `hash_list` and appends them to
/// `decoded_removals`. `decoded_removals` must be empty.
///
/// Returns `Success` if decoding worked, or the error otherwise. A hash list
/// without removals counts as success. Callers validate with
/// [`validate_hash_list`] first.
///
/// # Panics
///
/// Panics if `decoded_removals` is not empty, or on the inputs that
/// [`V5RiceDecoder::decode_integers`] checks.
pub fn decode_removals(hash_list: &HashList, decoded_removals: &mut Vec<u32>) -> V5DecodeResult {
    assert!(
        decoded_removals.is_empty(),
        "decoded_removals must be empty"
    );

    let Some(removals) = &hash_list.compressed_removals else {
        return V5DecodeResult::Success;
    };
    V5RiceDecoder::decode_integers(
        removals.first_value,
        removals.rice_parameter,
        removals.entries_count,
        &removals.encoded_data,
        decoded_removals,
    )
}

/// Validates the Rice parameters and entry counts in `hash_list` without
/// decoding. Returns `Success` if they are valid, or the first problem found.
pub fn validate_hash_list(hash_list: &HashList) -> V5InputValidationResult {
    let additions_result = validate_additions(hash_list);
    if additions_result != V5InputValidationResult::Success {
        return additions_result;
    }
    validate_removals(hash_list)
}

fn validate_additions(hash_list: &HashList) -> V5InputValidationResult {
    match &hash_list.compressed_additions {
        Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(additions)) => {
            V5RiceInputValidator::validate::<u32>(additions.rice_parameter, additions.entries_count)
        }
        Some(HashList_CompressedAdditionsOneof::AdditionsEightBytes(additions)) => {
            V5RiceInputValidator::validate::<u64>(additions.rice_parameter, additions.entries_count)
        }
        Some(HashList_CompressedAdditionsOneof::AdditionsSixteenBytes(additions)) => {
            V5RiceInputValidator::validate::<u128>(
                additions.rice_parameter,
                additions.entries_count,
            )
        }
        Some(HashList_CompressedAdditionsOneof::AdditionsThirtyTwoBytes(additions)) => {
            V5RiceInputValidator::validate::<Uint256>(
                additions.rice_parameter,
                additions.entries_count,
            )
        }
        None => V5InputValidationResult::Success,
    }
}

fn validate_removals(hash_list: &HashList) -> V5InputValidationResult {
    match &hash_list.compressed_removals {
        Some(removals) => {
            V5RiceInputValidator::validate::<u32>(removals.rice_parameter, removals.entries_count)
        }
        None => V5InputValidationResult::Success,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
        RiceDeltaEncoded128Bit, RiceDeltaEncoded256Bit, RiceDeltaEncoded32Bit,
        RiceDeltaEncoded64Bit,
    };

    fn with_additions(additions: HashList_CompressedAdditionsOneof) -> HashList {
        HashList {
            compressed_additions: Some(additions),
            ..Default::default()
        }
    }

    fn with_removals(removals: RiceDeltaEncoded32Bit) -> HashList {
        HashList {
            compressed_removals: Some(removals),
            ..Default::default()
        }
    }

    fn removals(
        rice_parameter: i32,
        entries_count: i32,
        encoded_data: Vec<u8>,
    ) -> RiceDeltaEncoded32Bit {
        RiceDeltaEncoded32Bit {
            first_value: 10,
            rice_parameter,
            entries_count,
            encoded_data,
            ..Default::default()
        }
    }

    #[test]
    fn decode_additions_32_bit() {
        let mut hash_list = with_additions(HashList_CompressedAdditionsOneof::AdditionsFourBytes(
            RiceDeltaEncoded32Bit {
                first_value: 10,
                rice_parameter: 3,
                entries_count: 1,
                // Delta 1 with rice parameter 3: bits 0,1,0,0 give 0x02.
                encoded_data: vec![0x02],
                ..Default::default()
            },
        ));
        assert_eq!(
            validate_hash_list(&hash_list),
            V5InputValidationResult::Success
        );

        let mut raw_additions = Vec::new();
        assert_eq!(
            decode_additions(&hash_list, &mut raw_additions),
            V5DecodeResult::Success
        );
        assert_eq!(
            raw_additions,
            [0x00, 0x00, 0x00, 0x0A, 0x00, 0x00, 0x00, 0x0B]
        );

        // Failure propagates from empty encoded data.
        if let Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(additions)) =
            hash_list.compressed_additions.as_mut()
        {
            additions.encoded_data = Vec::new();
        }
        let mut failed_additions = Vec::new();
        assert_eq!(
            decode_additions(&hash_list, &mut failed_additions),
            V5DecodeResult::RanOutOfBits
        );
    }

    #[test]
    fn decode_additions_64_bit() {
        let mut hash_list = with_additions(HashList_CompressedAdditionsOneof::AdditionsEightBytes(
            RiceDeltaEncoded64Bit {
                first_value: 4294967306,
                rice_parameter: 35,
                entries_count: 1,
                encoded_data: vec![0x02, 0x00, 0x00, 0x00, 0x00],
                ..Default::default()
            },
        ));
        assert_eq!(
            validate_hash_list(&hash_list),
            V5InputValidationResult::Success
        );

        let mut raw_additions = Vec::new();
        assert_eq!(
            decode_additions(&hash_list, &mut raw_additions),
            V5DecodeResult::Success
        );
        assert_eq!(
            raw_additions,
            [
                0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x0A, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00,
                0x00, 0x0B
            ]
        );

        if let Some(HashList_CompressedAdditionsOneof::AdditionsEightBytes(additions)) =
            hash_list.compressed_additions.as_mut()
        {
            additions.encoded_data = Vec::new();
        }
        let mut failed_additions = Vec::new();
        assert_eq!(
            decode_additions(&hash_list, &mut failed_additions),
            V5DecodeResult::RanOutOfBits
        );
    }

    #[test]
    fn decode_additions_128_bit() {
        let mut encoded_data = vec![0u8; 13];
        encoded_data[0] = 0x02;
        let mut hash_list = with_additions(
            HashList_CompressedAdditionsOneof::AdditionsSixteenBytes(RiceDeltaEncoded128Bit {
                first_value_hi: 1,
                first_value_lo: 2,
                rice_parameter: 99,
                entries_count: 1,
                encoded_data,
                ..Default::default()
            }),
        );
        assert_eq!(
            validate_hash_list(&hash_list),
            V5InputValidationResult::Success
        );

        let mut raw_additions = Vec::new();
        assert_eq!(
            decode_additions(&hash_list, &mut raw_additions),
            V5DecodeResult::Success
        );
        let mut expected = vec![0u8; 32];
        expected[7] = 0x01;
        expected[15] = 0x02;
        expected[23] = 0x01;
        expected[31] = 0x03;
        assert_eq!(raw_additions, expected);

        if let Some(HashList_CompressedAdditionsOneof::AdditionsSixteenBytes(additions)) =
            hash_list.compressed_additions.as_mut()
        {
            additions.encoded_data = Vec::new();
        }
        let mut failed_additions = Vec::new();
        assert_eq!(
            decode_additions(&hash_list, &mut failed_additions),
            V5DecodeResult::RanOutOfBits
        );
    }

    #[test]
    fn decode_additions_256_bit() {
        let mut encoded_data = vec![0u8; 29];
        encoded_data[0] = 0x02;
        let mut hash_list = with_additions(
            HashList_CompressedAdditionsOneof::AdditionsThirtyTwoBytes(RiceDeltaEncoded256Bit {
                first_value_first_part: 1,
                first_value_second_part: 2,
                first_value_third_part: 3,
                first_value_fourth_part: 4,
                rice_parameter: 227,
                entries_count: 1,
                encoded_data,
                ..Default::default()
            }),
        );
        assert_eq!(
            validate_hash_list(&hash_list),
            V5InputValidationResult::Success
        );

        let mut raw_additions = Vec::new();
        assert_eq!(
            decode_additions(&hash_list, &mut raw_additions),
            V5DecodeResult::Success
        );
        let mut expected = vec![0u8; 64];
        expected[7] = 0x01;
        expected[15] = 0x02;
        expected[23] = 0x03;
        expected[31] = 0x04;
        expected[39] = 0x01;
        expected[47] = 0x02;
        expected[55] = 0x03;
        expected[63] = 0x05;
        assert_eq!(raw_additions, expected);

        if let Some(HashList_CompressedAdditionsOneof::AdditionsThirtyTwoBytes(additions)) =
            hash_list.compressed_additions.as_mut()
        {
            additions.encoded_data = Vec::new();
        }
        let mut failed_additions = Vec::new();
        assert_eq!(
            decode_additions(&hash_list, &mut failed_additions),
            V5DecodeResult::RanOutOfBits
        );
    }

    #[test]
    fn decode_removals_values() {
        let mut hash_list = with_removals(removals(3, 1, vec![0x02]));
        assert_eq!(
            validate_hash_list(&hash_list),
            V5InputValidationResult::Success
        );

        let mut decoded = Vec::new();
        assert_eq!(
            decode_removals(&hash_list, &mut decoded),
            V5DecodeResult::Success
        );
        assert_eq!(decoded, [10, 11]);

        hash_list.compressed_removals = Some(removals(3, 1, Vec::new()));
        let mut failed = Vec::new();
        assert_eq!(
            decode_removals(&hash_list, &mut failed),
            V5DecodeResult::RanOutOfBits
        );
    }

    #[test]
    fn decode_additions_empty() {
        let hash_list = HashList::default();
        let mut raw_additions = Vec::new();
        assert_eq!(
            decode_additions(&hash_list, &mut raw_additions),
            V5DecodeResult::Success
        );
        assert!(raw_additions.is_empty());
    }

    #[test]
    fn decode_removals_empty() {
        let hash_list = HashList::default();
        let mut decoded = Vec::new();
        assert_eq!(
            decode_removals(&hash_list, &mut decoded),
            V5DecodeResult::Success
        );
        assert!(decoded.is_empty());
    }

    #[test]
    fn validate_hash_list_both_additions_and_removals() {
        let hash_list = HashList {
            compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(
                RiceDeltaEncoded32Bit {
                    rice_parameter: 3,
                    entries_count: 10,
                    ..Default::default()
                },
            )),
            compressed_removals: Some(RiceDeltaEncoded32Bit {
                rice_parameter: 3,
                entries_count: 10,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            validate_hash_list(&hash_list),
            V5InputValidationResult::Success
        );
    }

    #[test]
    fn validate_hash_list_no_additions_or_removals() {
        assert_eq!(
            validate_hash_list(&HashList::default()),
            V5InputValidationResult::Success
        );
    }

    #[test]
    fn validate_hash_list_invalid() {
        let too_small = V5InputValidationResult::RiceParameterTooSmall;

        let four = HashList_CompressedAdditionsOneof::AdditionsFourBytes(RiceDeltaEncoded32Bit {
            rice_parameter: 2,
            entries_count: 10,
            ..Default::default()
        });
        assert_eq!(validate_hash_list(&with_additions(four)), too_small);

        let eight = HashList_CompressedAdditionsOneof::AdditionsEightBytes(RiceDeltaEncoded64Bit {
            rice_parameter: 34,
            entries_count: 10,
            ..Default::default()
        });
        assert_eq!(validate_hash_list(&with_additions(eight)), too_small);

        let sixteen =
            HashList_CompressedAdditionsOneof::AdditionsSixteenBytes(RiceDeltaEncoded128Bit {
                rice_parameter: 98,
                entries_count: 10,
                ..Default::default()
            });
        assert_eq!(validate_hash_list(&with_additions(sixteen)), too_small);

        let thirty_two =
            HashList_CompressedAdditionsOneof::AdditionsThirtyTwoBytes(RiceDeltaEncoded256Bit {
                rice_parameter: 226,
                entries_count: 10,
                ..Default::default()
            });
        assert_eq!(validate_hash_list(&with_additions(thirty_two)), too_small);

        assert_eq!(
            validate_hash_list(&with_removals(removals(2, 10, Vec::new()))),
            too_small
        );

        // Valid additions, invalid removals.
        let valid_four =
            HashList_CompressedAdditionsOneof::AdditionsFourBytes(RiceDeltaEncoded32Bit {
                rice_parameter: 3,
                entries_count: 10,
                ..Default::default()
            });
        let mixed = HashList {
            compressed_additions: Some(valid_four),
            compressed_removals: Some(removals(2, 10, Vec::new())),
            ..Default::default()
        };
        assert_eq!(validate_hash_list(&mixed), too_small);

        // Invalid additions, valid removals.
        let invalid_four =
            HashList_CompressedAdditionsOneof::AdditionsFourBytes(RiceDeltaEncoded32Bit {
                rice_parameter: 2,
                entries_count: 10,
                ..Default::default()
            });
        let mixed = HashList {
            compressed_additions: Some(invalid_four),
            compressed_removals: Some(removals(3, 10, Vec::new())),
            ..Default::default()
        };
        assert_eq!(validate_hash_list(&mixed), too_small);
    }
}
