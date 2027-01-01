// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/webrtc/rtc_logging_utils.h`.

/// The result of `RtcMetadataValidator::validate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RtcMetadataValidationError {
    None,
    TooManyEntries,
    EntryTooLong,
}

/// `RTCMetadataValidator`: checks the metadata of an RTC log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RtcMetadataValidator;

impl RtcMetadataValidator {
    /// The most entries that the metadata may have.
    pub const MAX_METADATA_SIZE: usize = 5;
    /// The most bytes that a key or a value may have.
    pub const MAX_METADATA_LENGTH: usize = 100;

    /// Checks the entries of `metadata`. The count is checked first. Each entry
    /// then has its key and value checked against the length limit, in bytes,
    /// and the first entry that is too long decides the result.
    pub fn validate<I, K, V>(metadata: I) -> RtcMetadataValidationError
    where
        I: IntoIterator<Item = (K, V)>,
        I::IntoIter: ExactSizeIterator,
        K: AsRef<[u8]>,
        V: AsRef<[u8]>,
    {
        let entries = metadata.into_iter();
        if entries.len() > Self::MAX_METADATA_SIZE {
            return RtcMetadataValidationError::TooManyEntries;
        }
        for (key, value) in entries {
            if key.as_ref().len() > Self::MAX_METADATA_LENGTH
                || value.as_ref().len() > Self::MAX_METADATA_LENGTH
            {
                return RtcMetadataValidationError::EntryTooLong;
            }
        }
        RtcMetadataValidationError::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_metadata_is_valid() {
        let empty: Vec<(String, String)> = Vec::new();
        assert_eq!(
            RtcMetadataValidator::validate(empty),
            RtcMetadataValidationError::None
        );
    }

    #[test]
    fn count_limit() {
        let five: Vec<(&str, &str)> = vec![("k", "v"); 5];
        assert_eq!(
            RtcMetadataValidator::validate(five),
            RtcMetadataValidationError::None
        );
        let six: Vec<(&str, &str)> = vec![("k", "v"); 6];
        assert_eq!(
            RtcMetadataValidator::validate(six),
            RtcMetadataValidationError::TooManyEntries
        );
    }

    #[test]
    fn length_limit_counts_bytes_of_keys_and_values() {
        let max_key = "a".repeat(RtcMetadataValidator::MAX_METADATA_LENGTH);
        let ok = vec![(max_key.as_str(), "v")];
        assert_eq!(
            RtcMetadataValidator::validate(ok),
            RtcMetadataValidationError::None
        );

        let long_key = "a".repeat(RtcMetadataValidator::MAX_METADATA_LENGTH + 1);
        let bad_key = vec![(long_key.as_str(), "v")];
        assert_eq!(
            RtcMetadataValidator::validate(bad_key),
            RtcMetadataValidationError::EntryTooLong
        );

        // 100 bytes of a two-byte character is 50 characters and is still fine;
        // 51 of them is 102 bytes and is too long.
        let fifty = "é".repeat(50);
        let fifty_one = "é".repeat(51);
        assert_eq!(
            RtcMetadataValidator::validate(vec![("k", fifty.as_str())]),
            RtcMetadataValidationError::None
        );
        assert_eq!(
            RtcMetadataValidator::validate(vec![("k", fifty_one.as_str())]),
            RtcMetadataValidationError::EntryTooLong
        );
    }

    #[test]
    fn count_is_checked_before_entry_lengths() {
        let long = "a".repeat(RtcMetadataValidator::MAX_METADATA_LENGTH + 1);
        let entries = vec![(long.as_str(), "v"); 6];
        assert_eq!(
            RtcMetadataValidator::validate(entries),
            RtcMetadataValidationError::TooManyEntries
        );
    }
}
