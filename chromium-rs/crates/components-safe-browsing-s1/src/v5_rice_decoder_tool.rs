// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the logic of
//! `components/safe_browsing/content/resources/real_time_url_checks_allowlist/v5_rice_decoder_tool.cc`.
//!
//! The C++ `main` reads a `BatchGetHashListsResponse` from standard input,
//! and writes the first 16 bytes of each decoded 32-byte hash to standard
//! output. On an error it prints a message to standard error and exits with
//! status 1. This module has the same steps as a function on bytes. Its error
//! is the message that the tool prints. The reading, the writing and the exit
//! status are left out, and no binary target is built.

use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    BatchGetHashListsResponse, HashList, HashList_CompressedAdditionsOneof,
};
use chromium_proto::wire::Message;

use crate::v5_hash_list_rice_decoder::{decode_additions, validate_hash_list};
use crate::v5_rice::{V5DecodeResult, V5InputValidationResult};

/// The size of a full hash in bytes.
const FULL_HASH_SIZE: usize = 32;
/// The size of a hash prefix in bytes.
const HASH_PREFIX_SIZE: usize = 16;

/// Decodes the single `gca-32b` hash list in `input_bytes`, a serialized
/// `BatchGetHashListsResponse`, and returns the prefixes of its hashes.
///
/// The error is the message that the C++ tool prints to standard error.
pub fn decode_gca_32b_prefixes(input_bytes: &[u8]) -> Result<Vec<u8>, String> {
    if input_bytes.is_empty() {
        return Err("Empty input received on stdin".to_string());
    }

    // `ParseFromArray` fails when the message is not initialized.
    let response = BatchGetHashListsResponse::decode(input_bytes)
        .ok()
        .filter(Message::is_initialized)
        .ok_or_else(|| "Failed to parse BatchGetHashListsResponse proto".to_string())?;

    let [gca_list] = response.hash_lists.as_slice() else {
        return Err(format!(
            "Expected 1 hash list in response, but got {}",
            response.hash_lists.len()
        ));
    };
    check_gca_list(gca_list)?;

    let validation_result = validate_hash_list(gca_list);
    if validation_result != V5InputValidationResult::Success {
        return Err(format!(
            "Rice input validation failed with result code: {}",
            validation_result as i32
        ));
    }

    let mut decoded_full_hashes = Vec::new();
    let decode_result = decode_additions(gca_list, &mut decoded_full_hashes);
    if decode_result != V5DecodeResult::Success {
        return Err(format!(
            "Rice decoding failed with result code: {}",
            decode_result as i32
        ));
    }
    if decoded_full_hashes.len() % FULL_HASH_SIZE != 0 {
        return Err("Decoded full hashes size is not a multiple of 32 bytes".to_string());
    }

    let mut truncated_prefixes =
        Vec::with_capacity(decoded_full_hashes.len() / FULL_HASH_SIZE * HASH_PREFIX_SIZE);
    for hash in decoded_full_hashes.chunks_exact(FULL_HASH_SIZE) {
        if let Some(prefix) = hash.get(..HASH_PREFIX_SIZE) {
            truncated_prefixes.extend_from_slice(prefix);
        }
    }
    Ok(truncated_prefixes)
}

/// Checks that `gca_list` is a full `gca-32b` update with 32-byte additions.
fn check_gca_list(gca_list: &HashList) -> Result<(), String> {
    if gca_list.name != "gca-32b" {
        return Err(format!(
            "Expected hash list 'gca-32b', but got '{}'",
            gca_list.name
        ));
    }
    if gca_list.partial_update || gca_list.compressed_removals.is_some() {
        return Err(
            "Expected a full gca-32b hash list update, but received a partial update".to_string(),
        );
    }
    if !matches!(
        gca_list.compressed_additions,
        Some(HashList_CompressedAdditionsOneof::AdditionsThirtyTwoBytes(
            _
        ))
    ) {
        return Err("gca-32b hash list does not contain additions_thirty_two_bytes".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::RiceDeltaEncoded256Bit;

    fn response_with(hash_lists: Vec<HashList>) -> Vec<u8> {
        BatchGetHashListsResponse {
            hash_lists,
            ..Default::default()
        }
        .encode()
    }

    fn gca_list(encoded_data: Vec<u8>) -> HashList {
        HashList {
            name: "gca-32b".to_string(),
            compressed_additions: Some(HashList_CompressedAdditionsOneof::AdditionsThirtyTwoBytes(
                RiceDeltaEncoded256Bit {
                    first_value_first_part: 1,
                    first_value_second_part: 2,
                    first_value_third_part: 3,
                    first_value_fourth_part: 4,
                    rice_parameter: 227,
                    entries_count: 1,
                    encoded_data,
                    ..Default::default()
                },
            )),
            ..Default::default()
        }
    }

    #[test]
    fn empty_input_is_an_error() {
        assert_eq!(
            decode_gca_32b_prefixes(&[]),
            Err("Empty input received on stdin".to_string())
        );
    }

    #[test]
    fn invalid_bytes_are_an_error() {
        assert_eq!(
            decode_gca_32b_prefixes(&[0xFF, 0xFF, 0xFF]),
            Err("Failed to parse BatchGetHashListsResponse proto".to_string())
        );
    }

    #[test]
    fn list_count_is_checked() {
        let lists = vec![gca_list(vec![0x02]), gca_list(vec![0x02])];
        assert_eq!(
            decode_gca_32b_prefixes(&response_with(lists)),
            Err("Expected 1 hash list in response, but got 2".to_string())
        );
    }

    #[test]
    fn name_and_update_kind_are_checked() {
        let mut other_name = gca_list(vec![0x02]);
        other_name.name = "goog-other".to_string();
        assert_eq!(
            decode_gca_32b_prefixes(&response_with(vec![other_name])),
            Err("Expected hash list 'gca-32b', but got 'goog-other'".to_string())
        );

        let mut partial = gca_list(vec![0x02]);
        partial.partial_update = true;
        assert_eq!(
            decode_gca_32b_prefixes(&response_with(vec![partial])),
            Err(
                "Expected a full gca-32b hash list update, but received a partial update"
                    .to_string()
            )
        );
    }

    #[test]
    fn decodes_the_prefixes_of_each_hash() {
        // The first hash is (1, 2, 3, 4) in 64-bit parts, so its first 16 bytes
        // hold 1 at byte 7 and 2 at byte 15. The delta 1 changes only the last
        // 8 bytes, so the second hash has the same prefix.
        let prefix: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2];
        let mut expected = prefix.to_vec();
        expected.extend_from_slice(&prefix);
        let mut encoded_data = vec![0u8; 29];
        encoded_data[0] = 0x02;
        let output = decode_gca_32b_prefixes(&response_with(vec![gca_list(encoded_data)]));
        assert_eq!(output, Ok(expected));
    }
}
