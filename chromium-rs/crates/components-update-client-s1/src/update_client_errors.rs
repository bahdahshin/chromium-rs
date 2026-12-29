// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/update_client_errors.h`.

/// `update_client::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Error {
    None = 0,
    UpdateInProgress = 1,
    UpdateCanceled = 2,
    RetryLater = 3,
    ServiceError = 4,
    UpdateCheckError = 5,
    CrxNotFound = 6,
    InvalidArgument = 7,
    BadCrxDataCallback = 8,
    UpdateDisabled = 9,
}

/// `Error::kMaxValue`.
pub const ERROR_MAX_VALUE: Error = Error::UpdateDisabled;

/// `update_client::ErrorCategory`. The values are sent to the server as
/// `errorcat`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum ErrorCategory {
    #[default]
    None = 0,
    Download = 1,
    Unpack = 2,
    Install = 3,
    /// Runtime errors which occur in the service itself.
    Service = 4,
    UpdateCheck = 5,
    // 6 is `kUnknown`, defined in `updater_service.mojom`.
    Installer = 7,
}

/// `update_client::CrxDownloaderError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CrxDownloaderError {
    None = 0,
    NoUrl = 10,
    NoHash = 11,
    /// The downloaded file fails the hash verification.
    BadHash = 12,
    DiskFull = 13,
    Cancelled = 14,
    NoDownloadDir = 15,
    /// The Windows BITS queue contains too many update client jobs.
    BitsTooManyJobs = 0x0200,
    /// The Windows Delivery Optimization queue contains too many downloads.
    DoTooManyDownloads = 0x0201,
    /// The Delivery Optimization total size does not match the payload size.
    DoSizeMismatch = 0x0202,
    /// The Delivery Optimization download stalled at zero transferred bytes.
    DoZeroByteTimeout = 0x0203,
    /// The network fetcher factory failed to create a fetcher.
    NoNetworkFetcher = 1001,
    /// Errors 11XX are reserved for Mac background downloader errors.
    MacBgCannotCreateDownloadCache = 1101,
    MacBgMoveToCacheFail = 1102,
    MacBgMissingCompletionData = 1103,
    MacBgDuplicateDownload = 1104,
    MacBgSessionInvalidated = 1105,
    MacBgSessionTooManyTasks = 1106,
    GenericError = -1,
}

/// `update_client::UnpackerError`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum UnpackerError {
    #[default]
    None = 0,
    InvalidParams = 1,
    InvalidFile = 2,
    UnzipPathError = 3,
    UnzipFailed = 4,
    // 5 (kNoManifest) is deprecated and never used.
    BadManifest = 6,
    BadExtension = 7,
    // 8 (kInvalidId) is deprecated: it is combined with InvalidFile.
    // 9 (kInstallerError) is deprecated and must not be used.
    IoError = 10,
    DeltaVerificationFailure = 11,
    DeltaBadCommands = 12,
    DeltaUnsupportedCommand = 13,
    DeltaOperationFailure = 14,
    DeltaPatchProcessFailure = 15,
    DeltaMissingExistingFile = 16,
    // 17 (kFingerprintWriteFailed) is deprecated and must not be used.
    PuffinMissingPreviousCrx = 18,
    FailedToAddToCache = 19,
    FailedToCreateCacheDir = 20,
    CrxCacheNotProvided = 21,
    CrxCacheMetadataCorrupted = 22,
    CrxCacheFileNotCached = 23,
    PatchInvalidOldFile = 24,
    PatchInvalidPatchFile = 25,
    PatchInvalidNewFile = 26,
    XzFailed = 27,
    PatchOutHashMismatch = 28,
}

/// `update_client::InstallError`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum InstallError {
    #[default]
    None = 0,
    FingerprintWriteFailed = 2,
    BadManifest = 3,
    /// Matches `kInstallerError` for compatibility.
    GenericError = 9,
    MoveFilesError = 10,
    SetPermissionsFailed = 11,
    InvalidVersion = 12,
    VersionNotUpgraded = 13,
    NoDirComponentUser = 14,
    CleanInstallDirFailed = 15,
    InstallVerificationFailed = 16,
    MissingInstallParams = 17,
    /// `LaunchProcess` is attempted on an unsupported non-desktop sku.
    LaunchProcessFailed = 18,
    InstallPathError = 19,
    /// Specific installer errors go above this value.
    CustomErrorBase = 100,
}

/// `update_client::ServiceError`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum ServiceError {
    #[default]
    None = 0,
    ServiceWaitFailed = 1,
    UpdateDisabled = 2,
    Cancelled = 3,
    /// Returned when a `CheckForUpdate` call finds an update and updates are
    /// enabled.
    CheckForUpdateOnly = 4,
}

/// `update_client::ProtocolError`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum ProtocolError {
    #[default]
    None = 0,
    ResponseNotTrusted = -10000,
    // -10001 (MISSING_PUBLIC_KEY) is obsolete.
    MissingUrls = -10002,
    ParseFailed = -10003,
    UpdateResponseNotFound = -10004,
    UrlFetcherFailed = -10005,
    UnknownApplication = -10006,
    RestrictedApplication = -10007,
    InvalidAppid = -10008,
    OsNotSupported = -10009,
    HwNotSupported = -10010,
    NoHash = -10011,
    UnsupportedProtocol = -10012,
    Internal = -10013,
    UnsupportedOperation = -10014,
    Inexpressible = -10015,
    UnknownError = -10016,
    InvalidOperationAttributes = -10017,
}

/// `update_client::CategorizedError`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CategorizedError {
    pub category: ErrorCategory,
    pub code: i32,
    pub extra: i32,
}
