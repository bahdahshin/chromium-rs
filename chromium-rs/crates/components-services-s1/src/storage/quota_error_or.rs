// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/services/storage/public/cpp/quota_error_or.h`.

/// Values are logged to UMA. Entries must not be renumbered and numeric values
/// must never be reused. Keep in sync with "QuotaError" in
/// tools/metrics/histograms/enums.xml.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum QuotaError {
    #[default]
    None = 0,
    UnknownError = 1,
    DatabaseError = 2,
    NotFound = 3,
    EntryExistsError = 4,
    FileOperationError = 5,
    InvalidExpiration = 6,
    QuotaExceeded = 7,
    DatabaseDisabled = 8,
    StorageKeyError = 9,
}

impl QuotaError {
    /// `kMaxValue`.
    pub const MAX_VALUE: QuotaError = QuotaError::StorageKeyError;
}

/// A quota error with the SQLite error code that caused it, when there is one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DetailedQuotaError {
    pub quota_error: QuotaError,
    pub sqlite_error: i32,
}

impl From<QuotaError> for DetailedQuotaError {
    fn from(quota_error: QuotaError) -> Self {
        Self {
            quota_error,
            sqlite_error: 0,
        }
    }
}

/// `operator==(QuotaError, DetailedQuotaError)`.
impl PartialEq<DetailedQuotaError> for QuotaError {
    fn eq(&self, other: &DetailedQuotaError) -> bool {
        DetailedQuotaError::from(*self) == *other
    }
}

/// `QuotaErrorOr` is `base::expected`. It is a `Result` here.
pub type QuotaErrorOr<ValueType> = Result<ValueType, DetailedQuotaError>;
