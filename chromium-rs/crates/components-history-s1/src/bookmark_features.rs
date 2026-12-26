// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/common/bookmark_features.{h,cc}`.
//!
//! The feature state is read from a `FeatureList` that the caller passes in,
//! not from a global.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// `kAllBookmarksBaselineFolderVisibility`: disabled by default.
pub static ALL_BOOKMARKS_BASELINE_FOLDER_VISIBILITY: Feature = Feature {
    name: "AllBookmarksBaselineFolderVisibility",
    enabled_by_default: false,
};
/// `kEnableBookmarkCodecSHA256`: disabled by default.
pub static ENABLE_BOOKMARK_CODEC_SHA256: Feature = Feature {
    name: "EnableBookmarkCodecSHA256",
    enabled_by_default: false,
};
/// `kEnableBookmarkNodeDataNewPickleFormat`: disabled by default.
pub static ENABLE_BOOKMARK_NODE_DATA_NEW_PICKLE_FORMAT: Feature = Feature {
    name: "EnableBookmarkNodeDataNewPickleFormat",
    enabled_by_default: false,
};
/// `kEncryptBookmarks`: enabled by default.
pub static ENCRYPT_BOOKMARKS: Feature = Feature {
    name: "EncryptBookmarks",
    enabled_by_default: true,
};

/// `kBookmarkEncryptionStageParam`, the "stage" parameter. Default:
/// "write_both_read_prefer_encrypted".
pub static BOOKMARK_ENCRYPTION_STAGE_PARAM: FeatureParam<&'static str> = FeatureParam {
    feature: &ENCRYPT_BOOKMARKS,
    name: "stage",
    default: "write_both_read_prefer_encrypted",
};

/// `BookmarkEncryptionStage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkEncryptionStage {
    Disabled,
    WriteBothReadOnlyClear,
    WriteBothReadPreferEncrypted,
    WriteOnlyEncryptedReadPreferEncrypted,
}

/// `kBookmarkEncryptionStageMap`: the names of the stages that can be set.
const BOOKMARK_ENCRYPTION_STAGE_MAP: [(&str, BookmarkEncryptionStage); 3] = [
    (
        "write_both_read_only_clear",
        BookmarkEncryptionStage::WriteBothReadOnlyClear,
    ),
    (
        "write_both_read_prefer_encrypted",
        BookmarkEncryptionStage::WriteBothReadPreferEncrypted,
    ),
    (
        "write_only_encrypted_read_prefer_encrypted",
        BookmarkEncryptionStage::WriteOnlyEncryptedReadPreferEncrypted,
    ),
];

/// `GetBookmarkEncryptionStage()`.
///
/// # Panics
///
/// Panics if the stage parameter names no stage. The C++ `at()` of the map
/// fails its `CHECK` in that case.
pub fn get_bookmark_encryption_stage(features: &FeatureList) -> BookmarkEncryptionStage {
    if !features.is_enabled(&ENCRYPT_BOOKMARKS) {
        return BookmarkEncryptionStage::Disabled;
    }
    let name = BOOKMARK_ENCRYPTION_STAGE_PARAM.get_string(features);
    match BOOKMARK_ENCRYPTION_STAGE_MAP
        .iter()
        .find(|(stage_name, _)| *stage_name == name)
    {
        Some((_, stage)) => *stage,
        None => panic!("unknown bookmark encryption stage: {name}"),
    }
}

/// `ShouldWriteBookmarksToSecondaryFileOnDisk()`.
pub fn should_write_bookmarks_to_secondary_file_on_disk(features: &FeatureList) -> bool {
    matches!(
        get_bookmark_encryption_stage(features),
        BookmarkEncryptionStage::WriteBothReadOnlyClear
            | BookmarkEncryptionStage::WriteBothReadPreferEncrypted
    )
}

/// `ShouldVerifyBookmarksDataInSecondaryFileOnLoad()`.
pub fn should_verify_bookmarks_data_in_secondary_file_on_load(features: &FeatureList) -> bool {
    matches!(
        get_bookmark_encryption_stage(features),
        BookmarkEncryptionStage::WriteBothReadOnlyClear
            | BookmarkEncryptionStage::WriteBothReadPreferEncrypted
    )
}

/// `ShouldUseEncryptedBookmarksAsPrimarySource()`.
pub fn should_use_encrypted_bookmarks_as_primary_source(features: &FeatureList) -> bool {
    matches!(
        get_bookmark_encryption_stage(features),
        BookmarkEncryptionStage::WriteBothReadPreferEncrypted
            | BookmarkEncryptionStage::WriteOnlyEncryptedReadPreferEncrypted
    )
}

/// `ShouldDeleteClearTextBookmarksFile()`.
pub fn should_delete_clear_text_bookmarks_file(features: &FeatureList) -> bool {
    matches!(
        get_bookmark_encryption_stage(features),
        BookmarkEncryptionStage::WriteOnlyEncryptedReadPreferEncrypted
    )
}

/// `GetBookmarkEncryptionStageNameForTesting`: the name of `stage`. Returns
/// `None` for `Disabled`, which has no name in the map.
pub fn get_bookmark_encryption_stage_name_for_testing(
    stage: BookmarkEncryptionStage,
) -> Option<&'static str> {
    BOOKMARK_ENCRYPTION_STAGE_MAP
        .iter()
        .find(|(_, candidate)| *candidate == stage)
        .map(|(name, _)| *name)
}

/// `GetCurrentBookmarkEncryptionStageForTesting()`.
pub fn get_current_bookmark_encryption_stage_for_testing(
    features: &FeatureList,
) -> BookmarkEncryptionStage {
    get_bookmark_encryption_stage(features)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `InitFeaturesForBookmarkTestEncryptionStage`: turns on the encryption
    /// feature with the parameter for `stage`, or turns it off for
    /// `Disabled`.
    fn features_for_stage(stage: BookmarkEncryptionStage) -> FeatureList {
        let mut features = FeatureList::default();
        match get_bookmark_encryption_stage_name_for_testing(stage) {
            Some(name) => {
                features.set_enabled(&ENCRYPT_BOOKMARKS, true);
                features.set_param(&ENCRYPT_BOOKMARKS, "stage", name);
            }
            None => features.set_enabled(&ENCRYPT_BOOKMARKS, false),
        }
        features
    }

    const ALL_STAGES: [BookmarkEncryptionStage; 4] = [
        BookmarkEncryptionStage::Disabled,
        BookmarkEncryptionStage::WriteBothReadOnlyClear,
        BookmarkEncryptionStage::WriteBothReadPreferEncrypted,
        BookmarkEncryptionStage::WriteOnlyEncryptedReadPreferEncrypted,
    ];

    #[test]
    #[should_panic(expected = "unknown bookmark encryption stage")]
    fn unknown_stage_name_panics() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENCRYPT_BOOKMARKS, true);
        features.set_param(&ENCRYPT_BOOKMARKS, "stage", "no_such_stage");
        get_bookmark_encryption_stage(&features);
    }

    #[test]
    fn should_write_bookmarks_to_secondary_file_on_disk() {
        for stage in ALL_STAGES {
            let features = features_for_stage(stage);
            assert_eq!(
                super::should_write_bookmarks_to_secondary_file_on_disk(&features),
                stage == BookmarkEncryptionStage::WriteBothReadOnlyClear
                    || stage == BookmarkEncryptionStage::WriteBothReadPreferEncrypted,
                "{stage:?}"
            );
        }
    }

    #[test]
    fn should_verify_bookmarks_data_in_secondary_file_on_load() {
        for stage in ALL_STAGES {
            let features = features_for_stage(stage);
            assert_eq!(
                super::should_verify_bookmarks_data_in_secondary_file_on_load(&features),
                stage == BookmarkEncryptionStage::WriteBothReadOnlyClear
                    || stage == BookmarkEncryptionStage::WriteBothReadPreferEncrypted,
                "{stage:?}"
            );
        }
    }

    #[test]
    fn should_use_encrypted_bookmarks_as_primary_source() {
        for stage in ALL_STAGES {
            let features = features_for_stage(stage);
            assert_eq!(
                super::should_use_encrypted_bookmarks_as_primary_source(&features),
                stage == BookmarkEncryptionStage::WriteBothReadPreferEncrypted
                    || stage == BookmarkEncryptionStage::WriteOnlyEncryptedReadPreferEncrypted,
                "{stage:?}"
            );
        }
    }

    #[test]
    fn should_delete_clear_text_bookmarks_file() {
        for stage in ALL_STAGES {
            let features = features_for_stage(stage);
            assert_eq!(
                super::should_delete_clear_text_bookmarks_file(&features),
                stage == BookmarkEncryptionStage::WriteOnlyEncryptedReadPreferEncrypted,
                "{stage:?}"
            );
        }
    }
}
