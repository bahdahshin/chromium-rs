// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/encryption_pattern.h` and `encryption_pattern.cc`.

use std::fmt;

use chromium_base::feature::FeatureList;
use media_base_s2::media_switches::VALIDATE_ENCRYPTION_PATTERN_SIZE;

/// `media::EncryptionPattern`: the pattern of encrypted and clear blocks.
///
/// A pattern of 0:0 means that pattern encryption is off. A skip count of 0
/// means whole-block full-sample encryption, as ISO/IEC 23001-7 describes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EncryptionPattern {
    crypt_byte_block: u32,
    skip_byte_block: u32,
}

impl EncryptionPattern {
    /// `EncryptionPattern::kMaxPatternSize`. ISO/IEC 23001-7:2016 restricts
    /// pattern values to 4 bits.
    pub const MAX_PATTERN_SIZE: u32 = 15;

    /// `EncryptionPattern::Create` with the default feature state, in which
    /// `ValidateEncryptionPatternSize` is on.
    pub fn create(crypt_byte_block: u32, skip_byte_block: u32) -> Option<Self> {
        Self::create_with_features(&FeatureList::default(), crypt_byte_block, skip_byte_block)
    }

    /// `EncryptionPattern::Create`. The feature state is passed in, as
    /// `base::FeatureList::IsEnabled` is read from the global list in C++.
    pub fn create_with_features(
        features: &FeatureList,
        crypt_byte_block: u32,
        skip_byte_block: u32,
    ) -> Option<Self> {
        if features.is_enabled(&VALIDATE_ENCRYPTION_PATTERN_SIZE)
            && (crypt_byte_block > Self::MAX_PATTERN_SIZE
                || skip_byte_block > Self::MAX_PATTERN_SIZE)
        {
            return None;
        }
        Some(Self {
            crypt_byte_block,
            skip_byte_block,
        })
    }

    /// `EncryptionPattern::crypt_byte_block`: the count of encrypted blocks.
    pub fn crypt_byte_block(&self) -> u32 {
        self.crypt_byte_block
    }

    /// `EncryptionPattern::skip_byte_block`: the count of clear blocks.
    pub fn skip_byte_block(&self) -> u32 {
        self.skip_byte_block
    }
}

/// `operator<<`: prints `{crypt, skip}`.
impl fmt::Display for EncryptionPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{}, {}}}", self.crypt_byte_block, self.skip_byte_block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn features_with_validation(enabled: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&VALIDATE_ENCRYPTION_PATTERN_SIZE, enabled);
        features
    }

    #[test]
    fn create_with_validation_enabled() {
        let features = features_with_validation(true);
        let create = |crypt, skip| EncryptionPattern::create_with_features(&features, crypt, skip);
        // Valid patterns (0-15).
        assert!(create(0, 0).is_some());
        assert!(create(1, 9).is_some());
        assert!(create(15, 15).is_some());
        // Invalid patterns (> 15).
        assert!(create(16, 0).is_none());
        assert!(create(0, 16).is_none());
        assert!(create(100, 100).is_none());
    }

    #[test]
    fn create_with_validation_disabled() {
        let features = features_with_validation(false);
        let create = |crypt, skip| EncryptionPattern::create_with_features(&features, crypt, skip);
        // Valid patterns (0-15).
        assert!(create(0, 0).is_some());
        assert!(create(1, 9).is_some());
        assert!(create(15, 15).is_some());
        // Invalid patterns (> 15) are accepted when validation is off.
        assert!(create(16, 0).is_some());
        assert!(create(0, 16).is_some());
        assert!(create(100, 100).is_some());
    }

    #[test]
    fn create_uses_the_default_feature_state() {
        assert!(EncryptionPattern::create(16, 0).is_none());
        let pattern = EncryptionPattern::create(1, 9).unwrap_or_default();
        assert_eq!(pattern.crypt_byte_block(), 1);
        assert_eq!(pattern.skip_byte_block(), 9);
        assert_eq!(pattern.to_string(), "{1, 9}");
    }
}
