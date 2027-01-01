// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sessions/core/command_storage_features.{h,cc}`.
//!
//! The stage is read from a [`FeatureList`] that the caller passes in. VLOG
//! messages for an unknown stage are not ported.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// Encrypts session storage on most platforms.
pub static ENCRYPT_SESSION_STORAGE: Feature = Feature {
    name: "EncryptSessionStorage",
    enabled_by_default: true,
};

/// A string that corresponds to one of the [`EncryptSessionStorageStage`] values.
/// See [`get_encrypt_session_storage_stage`].
pub static ENCRYPT_SESSION_STORAGE_STAGE_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &ENCRYPT_SESSION_STORAGE,
    name: "stage",
    default: "write_both_read_prefer_encrypted",
};

/// String values of the `ENCRYPT_SESSION_STORAGE_STAGE_PARAM` parameter.
pub mod internal {
    pub const ENCRYPT_SESSION_STORAGE_STAGE_WRITE_BOTH_READ_ONLY_CLEAR: &str =
        "write_both_read_only_clear";
    pub const ENCRYPT_SESSION_STORAGE_STAGE_WRITE_BOTH_READ_PREFER_ENCRYPTED: &str =
        "write_both_read_prefer_encrypted";
    pub const ENCRYPT_SESSION_STORAGE_STAGE_WRITE_ENCRYPTED_READ_PREFER_ENCRYPTED: &str =
        "write_encrypted_read_prefer_encrypted";
}

/// The stages of the move from cleartext to encrypted session storage. See
/// crbug.com/479420496.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncryptSessionStorageStage {
    /// Session storage is cleartext. This happens when the feature is disabled,
    /// or the parameter is empty or not recognized.
    ClearOnly,
    /// Both cleartext and encrypted versions are written, but only the cleartext
    /// version is read.
    WriteBothReadOnlyClear,
    /// Both versions are written, and the encrypted version is preferred for
    /// reading. The cleartext version allows fallback.
    WriteBothReadPreferEncrypted,
    /// Only the encrypted version is written, and the encrypted version is
    /// preferred for reading. Older files are deleted. Cleartext can still be
    /// read.
    WriteEncryptedReadPreferEncrypted,
}

/// `GetEncryptSessionStorageStage()`.
pub fn get_encrypt_session_storage_stage(features: &FeatureList) -> EncryptSessionStorageStage {
    if !features.is_enabled(&ENCRYPT_SESSION_STORAGE) {
        return EncryptSessionStorageStage::ClearOnly;
    }
    let param_str = ENCRYPT_SESSION_STORAGE_STAGE_PARAM.get_string(features);
    match param_str.as_str() {
        "" => EncryptSessionStorageStage::ClearOnly,
        internal::ENCRYPT_SESSION_STORAGE_STAGE_WRITE_BOTH_READ_ONLY_CLEAR => {
            EncryptSessionStorageStage::WriteBothReadOnlyClear
        }
        internal::ENCRYPT_SESSION_STORAGE_STAGE_WRITE_BOTH_READ_PREFER_ENCRYPTED => {
            EncryptSessionStorageStage::WriteBothReadPreferEncrypted
        }
        internal::ENCRYPT_SESSION_STORAGE_STAGE_WRITE_ENCRYPTED_READ_PREFER_ENCRYPTED => {
            EncryptSessionStorageStage::WriteEncryptedReadPreferEncrypted
        }
        _ => EncryptSessionStorageStage::ClearOnly,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_stage_is_write_both_read_prefer_encrypted() {
        let features = FeatureList::default();
        assert_eq!(
            EncryptSessionStorageStage::WriteBothReadPreferEncrypted,
            get_encrypt_session_storage_stage(&features)
        );
    }

    #[test]
    fn disabled_feature_is_clear_only() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENCRYPT_SESSION_STORAGE, false);
        assert_eq!(
            EncryptSessionStorageStage::ClearOnly,
            get_encrypt_session_storage_stage(&features)
        );
    }

    #[test]
    fn each_stage_string_maps_to_its_stage() {
        let cases = [
            (
                "write_both_read_only_clear",
                EncryptSessionStorageStage::WriteBothReadOnlyClear,
            ),
            (
                "write_both_read_prefer_encrypted",
                EncryptSessionStorageStage::WriteBothReadPreferEncrypted,
            ),
            (
                "write_encrypted_read_prefer_encrypted",
                EncryptSessionStorageStage::WriteEncryptedReadPreferEncrypted,
            ),
            ("", EncryptSessionStorageStage::ClearOnly),
            ("unknown", EncryptSessionStorageStage::ClearOnly),
        ];
        for (value, stage) in cases {
            let mut features = FeatureList::default();
            features.set_param(&ENCRYPT_SESSION_STORAGE, "stage", value);
            assert_eq!(
                stage,
                get_encrypt_session_storage_stage(&features),
                "{value}"
            );
        }
    }
}
