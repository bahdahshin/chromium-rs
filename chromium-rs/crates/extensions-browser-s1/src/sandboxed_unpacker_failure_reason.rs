// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/install/sandboxed_unpacker_failure_reason.h`: the
//! ways in which `SandboxedUnpacker` can fail. The values are used for UMA, so
//! they are never reordered or removed.

/// Enumerate all the ways SandboxedUnpacker can fail.
///
/// Note: the enum is used for UMA. Do NOT reorder or remove entries.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SandboxedUnpackerFailureReason {
    CouldNotGetTempDirectory = 0,
    CouldNotCreateTempDirectory = 1,
    FailedToCopyExtensionFileToTempDirectory = 2,
    CouldNotGetSandboxFriendlyPath = 3,
    CouldNotLocalizeExtension = 4,
    InvalidManifest = 5,
    UnpackerClientFailed = 6,
    UtilityProcessCrashedWhileTryingToInstall = 7,
    CrxFileNotReadable = 8,
    CrxHeaderInvalid = 9,
    CrxMagicNumberInvalid = 10,
    CrxVersionNumberInvalid = 11,
    CrxExcessivelyLargeKeyOrSignature = 12,
    CrxZeroKeyLength = 13,
    CrxZeroSignatureLength = 14,
    CrxPublicKeyInvalid = 15,
    CrxSignatureInvalid = 16,
    CrxSignatureVerificationInitializationFailed = 17,
    CrxSignatureVerificationFailed = 18,
    ErrorSerializingManifestJson = 19,
    ErrorSavingManifestJson = 20,
    CouldNotReadImageDataFromDiskUnused = 21,
    DecodedImagesDoNotMatchTheManifestUnused = 22,
    InvalidPathForBrowserImage = 23,
    ErrorRemovingOldImageFile = 24,
    InvalidPathForBitmapImage = 25,
    ErrorReEncodingThemeImage = 26,
    ErrorSavingThemeImage = 27,
    DeprecatedAbortedDueToShutdown = 28,
    CouldNotReadCatalogDataFromDiskUnused = 29,
    InvalidCatalogData = 30,
    InvalidPathForCatalogUnused = 31,
    ErrorSerializingCatalog = 32,
    ErrorSavingCatalog = 33,
    CrxHashVerificationFailed = 34,
    UnzipFailed = 35,
    DirectoryMoveFailed = 36,
    CrxFileIsDeltaUpdate = 37,
    CrxExpectedHashInvalid = 38,
    DeprecatedErrorParsingDnrRuleset = 39,
    ErrorIndexingDnrRuleset = 40,
    CrxRequiredProofMissing = 41,
    CrxHeaderVerifiedContentsUncompressingFailure = 42,
    MalformedVerifiedContents = 43,
    CouldNotCreateMetadataDirectory = 44,
    CouldNotWriteVerifiedContentsIntoFile = 45,
    NumFailureReasons = 46,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_uma_enum() {
        assert_eq!(
            0,
            SandboxedUnpackerFailureReason::CouldNotGetTempDirectory as i32
        );
        assert_eq!(5, SandboxedUnpackerFailureReason::InvalidManifest as i32);
        assert_eq!(
            18,
            SandboxedUnpackerFailureReason::CrxSignatureVerificationFailed as i32
        );
        assert_eq!(
            37,
            SandboxedUnpackerFailureReason::CrxFileIsDeltaUpdate as i32
        );
        assert_eq!(
            45,
            SandboxedUnpackerFailureReason::CouldNotWriteVerifiedContentsIntoFile as i32
        );
        assert_eq!(46, SandboxedUnpackerFailureReason::NumFailureReasons as i32);
    }
}
