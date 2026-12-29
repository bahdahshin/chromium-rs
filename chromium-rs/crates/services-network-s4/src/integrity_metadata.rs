// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/integrity_metadata.{h,cc}`.

use chromium_base::strings::base64_decode;
use chromium_mojom::services::network::public::mojom::integrity_algorithm::IntegrityAlgorithm;

/// C++ `IntegrityMetadata`: an algorithm and the digest bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntegrityMetadata {
    pub algorithm: IntegrityAlgorithm,
    pub value: Vec<u8>,
}

impl IntegrityMetadata {
    /// C++ `IntegrityMetadata(algorithm, std::vector<uint8_t>)` and
    /// `IntegrityMetadata(algorithm, base::span<const uint8_t>)`.
    pub fn new(algorithm: IntegrityAlgorithm, value: impl Into<Vec<u8>>) -> Self {
        Self {
            algorithm,
            value: value.into(),
        }
    }

    /// C++ `IntegrityMetadata::CreateFromBase64`. Fails when the base64 text
    /// does not decode.
    pub fn CreateFromBase64(
        algorithm: IntegrityAlgorithm,
        base64_encoded_value: &str,
    ) -> Option<IntegrityMetadata> {
        let decoded = base64_decode(base64_encoded_value)?;
        Some(IntegrityMetadata::new(algorithm, decoded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_from_base64_decodes_value() {
        let metadata =
            IntegrityMetadata::CreateFromBase64(IntegrityAlgorithm::kSha256, "AQID").unwrap();
        assert_eq!(metadata.algorithm, IntegrityAlgorithm::kSha256);
        assert_eq!(metadata.value, vec![1, 2, 3]);
    }

    #[test]
    fn create_from_base64_rejects_invalid_text() {
        assert_eq!(
            IntegrityMetadata::CreateFromBase64(IntegrityAlgorithm::kSha384, "!!!"),
            None
        );
    }

    #[test]
    fn new_keeps_algorithm_and_bytes() {
        let metadata = IntegrityMetadata::new(IntegrityAlgorithm::kEd25519, &[9u8, 8][..]);
        assert_eq!(metadata.algorithm, IntegrityAlgorithm::kEd25519);
        assert_eq!(metadata.value, vec![9, 8]);
    }
}
