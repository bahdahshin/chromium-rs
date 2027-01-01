// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/manifest/manifest_invariants.h`
//! and of the string table in `third_party/blink/common/manifest/manifest_invariants.cc`.

/// `blink::ManifestInvariantError`: a manifest that breaks one of the rules
/// that the browser checks. The values are the ones of the C++ enum, which are
/// persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum ManifestInvariantError {
    StartUrlInvalid = 0,
    IdInvalid = 1,
    ScopeInvalid = 2,
    OriginOpaque = 3,
    IdCrossOrigin = 4,
    ScopeCrossOrigin = 5,
    ShareTargetActionCrossOrigin = 6,
    FileHandlerActionCrossOrigin = 7,
    FileHandlerInvalidMimeType = 8,
    FileHandlerEmptyExtensionList = 9,
    FileHandlerInvalidExtension = 10,
    FileHandlerExtensionContainsControlOrFormat = 11,
    ProtocolHandlerUrlCrossOrigin = 12,
    ProtocolHandlerInvalidScheme = 13,
    NoteTakingUrlCrossOrigin = 14,
    LockScreenStartUrlCrossOrigin = 15,
    MigrateFromIdInvalid = 16,
    MigrateFromIdCrossSite = 17,
    MigrateFromInstallUrlInvalid = 18,
    MigrateFromInstallUrlCrossSite = 19,
    MigrateFromInstallUrlCrossOriginWithId = 20,
    MigrateToIdInvalid = 21,
    MigrateToIdCrossSite = 22,
    MigrateToInstallUrlInvalid = 23,
    MigrateToInstallUrlCrossSite = 24,
    MigrateToInstallUrlCrossOriginWithId = 25,
    ShortcutUrlInvalid = 26,
    ShortcutUrlOutOfScope = 27,
    ScopeExtensionOriginOpaque = 28,
    ScopeExtensionSchemeNotHttps = 29,
    IconSrcInvalid = 30,
    IconSrcInvalidScheme = 31,
    DisplayModeInvalid = 32,
}

/// `ManifestInvariantError::kMaxValue`, which is `kDisplayModeInvalid`.
pub const MAX_VALUE: ManifestInvariantError = ManifestInvariantError::DisplayModeInvalid;

/// `ManifestInvariantErrorToString`: the message for each error.
pub fn manifest_invariant_error_to_string(error: ManifestInvariantError) -> &'static str {
    match error {
        ManifestInvariantError::StartUrlInvalid => "Manifest start_url is invalid.",
        ManifestInvariantError::IdInvalid => "Manifest id is invalid.",
        ManifestInvariantError::ScopeInvalid => "Manifest scope is invalid.",
        ManifestInvariantError::OriginOpaque => "Manifest start_url origin must not be opaque.",
        ManifestInvariantError::IdCrossOrigin => "Manifest id must be same-origin with the document.",
        ManifestInvariantError::ScopeCrossOrigin => "Manifest scope must be same-origin with the document.",
        ManifestInvariantError::ShareTargetActionCrossOrigin => "Manifest share_target must be same-origin with the document.",
        ManifestInvariantError::FileHandlerActionCrossOrigin => "Manifest file_handlers must be same-origin with the document.",
        ManifestInvariantError::FileHandlerInvalidMimeType => "Manifest file_handlers accept MIME type is invalid.",
        ManifestInvariantError::FileHandlerEmptyExtensionList => "Manifest file_handlers accept extensions list cannot be empty.",
        ManifestInvariantError::FileHandlerInvalidExtension => "Manifest file_handlers accept extension must start with a '.' and contain at least one extension character.",
        ManifestInvariantError::FileHandlerExtensionContainsControlOrFormat => "Manifest file_handlers accept extension contains invalid control or format characters.",
        ManifestInvariantError::ProtocolHandlerUrlCrossOrigin => "Manifest protocol_handlers must be same-origin with the document.",
        ManifestInvariantError::ProtocolHandlerInvalidScheme => "Manifest protocol_handlers protocol is invalid or restricted for security level.",
        ManifestInvariantError::NoteTakingUrlCrossOrigin => "Manifest note_taking new_note_url must be same-origin with the document.",
        ManifestInvariantError::LockScreenStartUrlCrossOrigin => "Manifest lock_screen start_url must be same-origin with the document.",
        ManifestInvariantError::MigrateFromIdInvalid => "Manifest migrate_from id must be valid.",
        ManifestInvariantError::MigrateFromIdCrossSite => "Manifest migrate_from id must be the same site as the document.",
        ManifestInvariantError::MigrateFromInstallUrlInvalid => "Manifest migrate_from install_url must be valid.",
        ManifestInvariantError::MigrateFromInstallUrlCrossSite => "Manifest migrate_from install_url must be the same site as the document.",
        ManifestInvariantError::MigrateFromInstallUrlCrossOriginWithId => "Manifest migrate_from install_url must be the same origin as the id.",
        ManifestInvariantError::MigrateToIdInvalid => "Manifest migrate_to id must be valid.",
        ManifestInvariantError::MigrateToIdCrossSite => "Manifest migrate_to id must be the same site as the document.",
        ManifestInvariantError::MigrateToInstallUrlInvalid => "Manifest migrate_to install_url must be valid.",
        ManifestInvariantError::MigrateToInstallUrlCrossSite => "Manifest migrate_to install_url must be the same site as the document.",
        ManifestInvariantError::MigrateToInstallUrlCrossOriginWithId => "Manifest migrate_to install_url must be the same origin as the id.",
        ManifestInvariantError::ShortcutUrlInvalid => "Manifest shortcut urls must be valid.",
        ManifestInvariantError::ShortcutUrlOutOfScope => "Manifest shortcut urls must be within scope.",
        ManifestInvariantError::ScopeExtensionOriginOpaque => "Manifest scope_extensions origin must not be opaque.",
        ManifestInvariantError::ScopeExtensionSchemeNotHttps => "Manifest scope_extensions origin must use the https scheme.",
        ManifestInvariantError::IconSrcInvalid => "Manifest icon urls must be valid.",
        ManifestInvariantError::IconSrcInvalidScheme => "Manifest icon urls must be http, https, data, or match the document scheme.",
        ManifestInvariantError::DisplayModeInvalid => "Manifest display mode is invalid.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enum() {
        assert_eq!(ManifestInvariantError::StartUrlInvalid as i32, 0);
        assert_eq!(ManifestInvariantError::IdInvalid as i32, 1);
        assert_eq!(
            ManifestInvariantError::ProtocolHandlerInvalidScheme as i32,
            13
        );
        assert_eq!(ManifestInvariantError::MigrateFromIdInvalid as i32, 16);
        assert_eq!(ManifestInvariantError::IconSrcInvalidScheme as i32, 31);
        assert_eq!(MAX_VALUE as i32, 32);
    }

    #[test]
    fn strings_match_the_cpp_table() {
        assert_eq!(
            manifest_invariant_error_to_string(ManifestInvariantError::StartUrlInvalid),
            "Manifest start_url is invalid."
        );
        assert_eq!(
            manifest_invariant_error_to_string(ManifestInvariantError::IdInvalid),
            "Manifest id is invalid."
        );
        assert_eq!(
            manifest_invariant_error_to_string(MAX_VALUE),
            manifest_invariant_error_to_string(ManifestInvariantError::DisplayModeInvalid)
        );
    }

    #[test]
    fn every_error_has_a_message() {
        for value in 0..=MAX_VALUE as i32 {
            let error = match value {
                0 => ManifestInvariantError::StartUrlInvalid,
                1 => ManifestInvariantError::IdInvalid,
                2 => ManifestInvariantError::ScopeInvalid,
                3 => ManifestInvariantError::OriginOpaque,
                4 => ManifestInvariantError::IdCrossOrigin,
                5 => ManifestInvariantError::ScopeCrossOrigin,
                6 => ManifestInvariantError::ShareTargetActionCrossOrigin,
                7 => ManifestInvariantError::FileHandlerActionCrossOrigin,
                8 => ManifestInvariantError::FileHandlerInvalidMimeType,
                9 => ManifestInvariantError::FileHandlerEmptyExtensionList,
                10 => ManifestInvariantError::FileHandlerInvalidExtension,
                11 => ManifestInvariantError::FileHandlerExtensionContainsControlOrFormat,
                12 => ManifestInvariantError::ProtocolHandlerUrlCrossOrigin,
                13 => ManifestInvariantError::ProtocolHandlerInvalidScheme,
                14 => ManifestInvariantError::NoteTakingUrlCrossOrigin,
                15 => ManifestInvariantError::LockScreenStartUrlCrossOrigin,
                16 => ManifestInvariantError::MigrateFromIdInvalid,
                17 => ManifestInvariantError::MigrateFromIdCrossSite,
                18 => ManifestInvariantError::MigrateFromInstallUrlInvalid,
                19 => ManifestInvariantError::MigrateFromInstallUrlCrossSite,
                20 => ManifestInvariantError::MigrateFromInstallUrlCrossOriginWithId,
                21 => ManifestInvariantError::MigrateToIdInvalid,
                22 => ManifestInvariantError::MigrateToIdCrossSite,
                23 => ManifestInvariantError::MigrateToInstallUrlInvalid,
                24 => ManifestInvariantError::MigrateToInstallUrlCrossSite,
                25 => ManifestInvariantError::MigrateToInstallUrlCrossOriginWithId,
                26 => ManifestInvariantError::ShortcutUrlInvalid,
                27 => ManifestInvariantError::ShortcutUrlOutOfScope,
                28 => ManifestInvariantError::ScopeExtensionOriginOpaque,
                29 => ManifestInvariantError::ScopeExtensionSchemeNotHttps,
                30 => ManifestInvariantError::IconSrcInvalid,
                31 => ManifestInvariantError::IconSrcInvalidScheme,
                _ => ManifestInvariantError::DisplayModeInvalid,
            };
            assert!(!manifest_invariant_error_to_string(error).is_empty());
        }
    }
}
