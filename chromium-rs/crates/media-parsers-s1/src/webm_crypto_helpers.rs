// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/webm/webm_crypto_helpers.{h,cc}`: reads the
//! encryption signal byte, IV and partition offsets of a WebM encrypted block.

use chromium_base::bytes::Reader;
use media_base_s3::subsample_entry::SubsampleEntry;
use media_base_s5::decrypt_config::DecryptConfig;
use webm_parser::constants::{
    ENCRYPTED_FRAME_NUM_PARTITIONS_SIZE, ENCRYPTED_FRAME_PARTITION_OFFSET_SIZE,
    FLAG_ENCRYPTED_FRAME, FLAG_ENCRYPTED_FRAME_PARTITIONED, IV_SIZE, SIGNAL_BYTE_SIZE,
};

const _: () = assert!(SIGNAL_BYTE_SIZE == 1);
const _: () = assert!(ENCRYPTED_FRAME_NUM_PARTITIONS_SIZE == 1);

/// Generates a 16 byte CTR counter block. The CTR counter block format is a
/// CTR IV appended with a CTR block counter. `iv` is an 8 byte CTR IV. Returns
/// a block of `DECRYPTION_KEY_SIZE` bytes.
fn generate_webm_counter_block(iv: &[u8]) -> Vec<u8> {
    let mut counter_block = iv.to_vec();
    counter_block.resize(media_base_s5::decrypt_config::DECRYPTION_KEY_SIZE, 0);
    counter_block
}

/// Reads the subsamples from the partition offsets in `buf`, which holds
/// `num_partitions` big-endian offsets. `frame_data_size` is the size of the
/// frame data that follows them. Returns `None` if the offsets decrease, or if
/// two partitions in a row have the same offset.
fn extract_subsamples(
    buf: &[u8],
    frame_data_size: usize,
    num_partitions: usize,
) -> Option<Vec<SubsampleEntry>> {
    let mut subsample_entries = Vec::new();
    let mut clear_bytes: u32 = 0;
    // Partition is the wall between alternating sections. Partition offsets are
    // relative to the start of the actual frame data.
    // Size of clear/cipher sections can be calculated from the difference between
    // adjacent partition offsets.
    // Here is an example with 4 partitions (5 sections):
    //   "clear |1 cipher |2 clear |3 cipher |4 clear"
    // With the first and the last implicit partition included:
    //   "|0 clear |1 cipher |2 clear |3 cipher |4 clear |5"
    //   where partition_offset_0 = 0, partition_offset_5 = frame_data_size
    // There are three subsamples in the above example:
    //   Subsample0.clear_bytes = partition_offset_1 - partition_offset_0
    //   Subsample0.cipher_bytes = partition_offset_2 - partition_offset_1
    //   ...
    //   Subsample2.clear_bytes = partition_offset_5 - partition_offset_4
    //   Subsample2.cipher_bytes = 0
    let mut reader = Reader::new(buf);
    let mut partition_offset: u32 = 0;
    for i in 0..=num_partitions {
        let prev_partition_offset = partition_offset;
        if i < num_partitions {
            // For each partition, the offset is read from the partition offset data.
            let bytes = reader.array::<4>()?;
            partition_offset = u32::from_be_bytes(bytes);
        } else {
            // On the last iteration, we're past the last partition offset in `buf`,
            // and the offset is the remaining bytes in the frame. The C++ code
            // stores the size in a uint32_t, so a larger size is cut to 32 bits.
            partition_offset = frame_data_size as u32;
        }
        if partition_offset < prev_partition_offset {
            // The C++ code logs that the partition should not be decreasing.
            return None;
        }

        let mut cipher_bytes: u32 = 0;
        let new_subsample_entry;
        // Alternating clear and cipher sections.
        if i % 2 == 0 {
            clear_bytes = partition_offset - prev_partition_offset;
            // Generate a new subsample when finishing reading partition offsets.
            new_subsample_entry = i == num_partitions;
        } else {
            cipher_bytes = partition_offset - prev_partition_offset;
            // Generate a new subsample after seeing a cipher section.
            new_subsample_entry = true;
        }

        if new_subsample_entry {
            if clear_bytes == 0 && cipher_bytes == 0 {
                // The C++ code logs that more than two partitions are not expected
                // to have the same offsets.
                return None;
            }
            subsample_entries.push(SubsampleEntry::new(clear_bytes, cipher_bytes));
        }
    }
    Some(subsample_entries)
}

/// Reads the encryption fields of a WebM block.
///
/// Returns `None` if `data` is not valid: it is empty, or it is encrypted and
/// does not have enough bytes for its fields. Otherwise returns the decrypt
/// config and the offset where the encrypted data starts. The decrypt config
/// is `None` if the frame is not encrypted. `key_id` is the key ID of the
/// stream.
///
/// # Panics
///
/// The same as [`DecryptConfig::create_cenc_config`]: when `key_id` is empty.
pub fn webm_create_decrypt_config(
    data: &[u8],
    key_id: &[u8],
) -> Option<(Option<DecryptConfig>, usize)> {
    let mut reader = Reader::new(data);

    // The C++ code logs that a block from an encrypted stream has no data.
    let signal_byte = reader.u8()?;

    let mut counter_block: Option<Vec<u8>> = None;
    let mut subsample_entries = Vec::new();

    if signal_byte & FLAG_ENCRYPTED_FRAME != 0 {
        // The C++ code logs that the block has fewer bytes than the IV.
        let iv = reader.read(IV_SIZE as usize)?;
        counter_block = Some(generate_webm_counter_block(iv));

        if signal_byte & FLAG_ENCRYPTED_FRAME_PARTITIONED != 0 {
            // The C++ code logs that the partition count is missing.
            let num_partitions = usize::from(reader.u8()?);

            // The C++ code logs that the partitions do not fit, or that no data
            // follows them.
            let partition_data =
                reader.read(ENCRYPTED_FRAME_PARTITION_OFFSET_SIZE as usize * num_partitions)?;
            if reader.remaining().is_empty() {
                return None;
            }
            subsample_entries =
                extract_subsamples(partition_data, reader.remaining().len(), num_partitions)?;
        }
    }

    // If the frame is unencrypted the DecryptConfig object should be None.
    let decrypt_config = counter_block.map(|counter_block| {
        DecryptConfig::create_cenc_config(key_id, &counter_block, &subsample_entries)
    });
    let data_offset = data.len() - reader.remaining().len();

    Some((decrypt_config, data_offset))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY_ID: [u8; 8] = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08];

    // The IV from the test data, zero extended to 16 bytes.
    const EXPECTED_IV: [u8; 16] = [
        0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ];

    #[test]
    fn empty_data() {
        assert!(webm_create_decrypt_config(&[], &KEY_ID).is_none());
    }

    #[test]
    fn clear_data() {
        let data = [0x00, 0x0d, 0x0a, 0x0d, 0x0a];
        let (decrypt_config, data_offset) = webm_create_decrypt_config(&data, &KEY_ID).unwrap();
        assert_eq!(data_offset, 1);
        assert!(decrypt_config.is_none());
    }

    #[test]
    fn encrypted_but_not_enough_bytes() {
        let data = [0x01, 0x0d, 0x0a, 0x0d, 0x0a];
        assert!(webm_create_decrypt_config(&data, &KEY_ID).is_none());
    }

    #[test]
    fn encrypted_not_partitioned() {
        let data = [
            // Encrypted
            0x01, // IV
            0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, // Data
            0x01, 0x02,
        ];
        let (decrypt_config, _) = webm_create_decrypt_config(&data, &KEY_ID).unwrap();
        let decrypt_config = decrypt_config.unwrap();
        assert_eq!(decrypt_config.key_id(), &KEY_ID);
        assert_eq!(decrypt_config.iv(), &EXPECTED_IV);
        assert!(decrypt_config.subsamples().is_empty());
    }

    #[test]
    fn encrypted_partitioned_missing_num_partition_field() {
        let data = [
            // Encrypted and Partitioned
            0x03, // IV
            0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a,
        ];
        assert!(webm_create_decrypt_config(&data, &KEY_ID).is_none());
    }

    #[test]
    fn encrypted_partitioned_not_enough_bytes_for_offsets() {
        let data = [
            // Encrypted and Partitioned
            0x03, // IV
            0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, // Num partitions = 2
            0x02, // Partition 0 @ offset 3
            0x00, 0x00, 0x00, 0x03,
        ];
        assert!(webm_create_decrypt_config(&data, &KEY_ID).is_none());
    }

    #[test]
    fn encrypted_partitioned_not_enough_bytes_for_data() {
        let data = [
            // Encrypted and Partitioned
            0x03, // IV
            0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, // Num partitions = 2
            0x02, // Partition 0 @ offset 3, partition 2 @ offset 5
            0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00,
            0x05, // Should have more than 5 bytes of data
            0x00, 0x01, 0x02, 0x03,
        ];
        assert!(webm_create_decrypt_config(&data, &KEY_ID).is_none());
    }

    #[test]
    fn encrypted_partitioned_not_enough_bytes_for_data2() {
        let data = [
            // Encrypted and Partitioned
            0x03, // IV
            0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, // Num partitions = 2
            0x02, // Partition 0 @ offset 3, partition 1 @ offset 5
            0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00,
            0x05, // Should have more than 5 bytes of data
            0x00, 0x01, 0x02, 0x03, 0x04,
        ];
        assert!(webm_create_decrypt_config(&data, &KEY_ID).is_none());
    }

    #[test]
    fn encrypted_partitioned_decreasing_offsets() {
        let data = [
            // Encrypted and Partitioned
            0x03, // IV
            0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, // Num partitions = 2
            0x02, // Partition 0 @ offset 3, partition 1 @ offset 2
            0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00,
            0x02, // Should have more than 5 bytes of data
            0x00, 0x01, 0x02, 0x03, 0x04,
        ];
        assert!(webm_create_decrypt_config(&data, &KEY_ID).is_none());
    }

    #[test]
    fn encrypted_partitioned_even_number_of_partitions() {
        let data = [
            // Encrypted and Partitioned
            0x03, // IV
            0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, // Num partitions = 2
            0x02, // Partition 0 @ offset 3, partition 1 @ offset 5
            0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00,
            0x05, // Should have more than 5 bytes of data
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05,
        ];
        let (decrypt_config, data_offset) = webm_create_decrypt_config(&data, &KEY_ID).unwrap();
        let decrypt_config = decrypt_config.unwrap();
        assert_eq!(decrypt_config.key_id(), &KEY_ID);
        assert_eq!(decrypt_config.iv(), &EXPECTED_IV);
        assert_eq!(
            decrypt_config.subsamples(),
            &[SubsampleEntry::new(3, 2), SubsampleEntry::new(1, 0)]
        );
        assert_eq!(data_offset, 18);
    }

    #[test]
    fn encrypted_partitioned_odd_number_of_partitions() {
        let data = [
            // Encrypted and Partitioned
            0x03, // IV
            0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, // Num partitions = 1
            0x01, // Partition 0 @ offset 3,
            0x00, 0x00, 0x00, 0x03, // Should have more than 3 bytes of data
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05,
        ];
        let (decrypt_config, data_offset) = webm_create_decrypt_config(&data, &KEY_ID).unwrap();
        let decrypt_config = decrypt_config.unwrap();
        assert_eq!(decrypt_config.key_id(), &KEY_ID);
        assert_eq!(decrypt_config.iv(), &EXPECTED_IV);
        assert_eq!(decrypt_config.subsamples(), &[SubsampleEntry::new(3, 3)]);
        assert_eq!(data_offset, 14);
    }

    #[test]
    fn encrypted_partitioned_zero_number_of_partitions() {
        let data = [
            // Encrypted and Partitioned
            0x03, // IV
            0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, 0x0d, 0x0a, // Num partitions = 0
            0x00, // Some random data.
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05,
        ];
        let (decrypt_config, data_offset) = webm_create_decrypt_config(&data, &KEY_ID).unwrap();
        let decrypt_config = decrypt_config.unwrap();
        assert_eq!(decrypt_config.key_id(), &KEY_ID);
        assert_eq!(decrypt_config.iv(), &EXPECTED_IV);
        assert_eq!(decrypt_config.subsamples(), &[SubsampleEntry::new(6, 0)]);
        assert_eq!(data_offset, 10);
    }
}
