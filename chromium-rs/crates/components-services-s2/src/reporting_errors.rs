// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/reporting_errors.h`: the names of the
//! UMA histograms for the errors of the reporting client, and the enums of
//! their values. The values are persisted to logs: do not renumber them or
//! reuse a number. The enums are generated from the C++ header, with the
//! C++ names in Rust style. The C++ spelling of the names is kept, including
//! `FailedToPaseGenerationId` and `NoGranularittyReturned`.

/// `reporting::kUmaUnavailableErrorReason`.
pub const UMA_UNAVAILABLE_ERROR_REASON: &str = "Browser.ERP.UnavailableErrorReason";

/// `reporting::kUmaDataLossErrorReason`.
pub const UMA_DATA_LOSS_ERROR_REASON: &str = "Browser.ERP.DataLossErrorReason";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum UnavailableErrorReason {
    CannotGetCloudPolicyManagerForBrowser = 0,
    CannotGetCloudPolicyManagerForProfile = 1,
    ClientNotConnectedToMissive = 2,
    DeviceDmTokenNotSet = 3,
    FailedToCreateStorageQueueDirectory = 4,
    FileNotOpen = 5,
    FileUploadDelegateIsNull = 6,
    FileUploadJobDelegateIsNull = 7,
    ReportingClientIsNull = 8,
    ReportQueueDestructed = 9,
    ReportQueueIsNull = 10,
    ReportQueueProviderDestructed = 11,
    StorageQueueShutdown = 12,
    UnableToBuildReportQueue = 13,
    UploadProviderIsNull = 14,
}

impl UnavailableErrorReason {
    /// `UnavailableErrorReason::MAX_VALUE`: one past the last value.
    pub const MAX_VALUE: i32 = 15;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DataLossErrorReason {
    ReportUploadFailed = 0,
    ReportClientEmptyResponse = 1,
    ReportClientBadResponseCode = 2,
    NoHeadersFound = 3,
    UnexpectedUploadStatus = 4,
    PostRequestFailed = 5,
    NoGranularittyReturned = 6,
    UnexpectedGranularity = 7,
    NoUploadUrlReturned = 8,
    FailedToOpenUploadFile = 9,
    CorruptSessionToken = 10,
    FileSizeMismatch = 11,
    CannotReadFile = 12,
    NoUploadSizeReturned = 13,
    UnexpectedUploadReceivedCode = 14,
    NoUploadIdReturned = 15,
    UploadJobRemoved = 16,
    JobLostSessionToken = 17,
    JobBacktracked = 18,
    JobIncomplete = 19,
    CorruptResumableUploadUrl = 20,
    FailedUploadContainsInvalidSequenceInformation = 21,
    SpeculativeReportQueueDestructedBeforeRecordsEnqueued = 22,
    FailedToCreateEncryptionKey = 23,
    FailedToReadHealthData = 24,
    MissingGenerationId = 25,
    FailedToPaseGenerationId = 26,
    InvalidGenerationId = 27,
    AllFilePathsMissingGenerationId = 28,
    FailedToOpenStorageQueueFile = 29,
    FailedToWriteMetadata = 30,
    FailedToReadMetadata = 31,
    MetadataGenerationIdOutOfRange = 32,
    MetadataGenerationMismatch = 33,
    MetadataLastRecordDigestIsCorrupt = 34,
    FailedToRestoreLastRecordDigest = 35,
    FailedToSerializeWrappedRecord = 36,
    FailedToSerializeEncryptedRecord = 37,
    FailedToOpenFile = 38,
    FailedToGetSizeOfFile = 39,
    FailedToReadFile = 40,
    FailedToWriteFile = 41,
    FailedToOpenKeyFile = 42,
    FailedToSerializeKey = 43,
    FailedToWriteKeyFile = 44,
    FailedToReadFileInfo = 45,
}

impl DataLossErrorReason {
    /// `DataLossErrorReason::MAX_VALUE`: one past the last value.
    pub const MAX_VALUE: i32 = 46;
}
