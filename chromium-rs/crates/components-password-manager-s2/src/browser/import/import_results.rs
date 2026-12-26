// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/import/import_results.h`
//! and `.cc`: the outcome of a password import.

/// `ImportEntry`: the status and fields of one credential in an import. The
/// values match `api::passwords_private::ImportEntryStatus`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportEntry {
    /// The status of parsing for this row.
    pub status: ImportEntryStatus,
    /// The URL of the credential.
    pub url: String,
    /// The username of the credential.
    pub username: String,
    /// The password of the credential.
    pub password: String,
    /// Unique identifier of the credential.
    pub id: i32,
}

impl Default for ImportEntry {
    fn default() -> Self {
        Self {
            status: ImportEntryStatus::UnknownError,
            url: String::new(),
            username: String::new(),
            password: String::new(),
            id: 0,
        }
    }
}

/// `ImportEntry::Status`. The values match
/// `PasswordManagerImportEntryStatus` in `tools/metrics/histograms/enums.xml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ImportEntryStatus {
    /// Should not be used.
    None = 0,
    /// Any other error state.
    UnknownError = 1,
    /// Missing password field.
    MissingPassword = 2,
    /// Missing url field.
    MissingUrl = 3,
    /// Bad url formatting.
    InvalidUrl = 4,
    // 5 was NON_ASCII_URL, deprecated in crrev.com/c/4478954.
    /// URL is too long.
    LongUrl = 6,
    /// Password is too long.
    LongPassword = 7,
    /// Username is too long.
    LongUsername = 8,
    /// Credential is already stored in profile store.
    ConflictProfile = 9,
    /// Credential is already stored in account store.
    ConflictAccount = 10,
    /// Note is too long.
    LongNote = 11,
    /// Concatenation of imported and local notes is too long.
    LongConcatenatedNote = 12,
    /// Valid credential.
    Valid = 13,
}

impl ImportEntryStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Valid;
}

/// `ImportResults`: the outcome of one import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportResults {
    /// General status of the triggered password import process.
    pub status: ImportResultsStatus,
    /// Number of successfully imported passwords.
    pub number_imported: usize,
    /// Number of passwords to import without conflict.
    pub number_to_import: usize,
    /// Possibly empty, list of credentials that should be shown to the user.
    pub displayed_entries: Vec<ImportEntry>,
    /// Possibly not set, name of file that user has chosen for the import.
    pub file_name: String,
}

impl Default for ImportResults {
    fn default() -> Self {
        Self {
            status: ImportResultsStatus::None,
            number_imported: 0,
            number_to_import: 0,
            displayed_entries: Vec::new(),
            file_name: String::new(),
        }
    }
}

/// `ImportResults::Status`. The values match
/// `api::passwords_private::ImportResultsStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ImportResultsStatus {
    /// Should not be used.
    None = 0,
    /// Any other error state.
    UnknownError = 1,
    /// Data was fully or partially imported.
    Success = 2,
    /// Failed to read provided file.
    IoError = 3,
    /// Header is missing, invalid or could not be read.
    BadFormat = 4,
    /// File selection dismissed.
    Dismissed = 5,
    /// Size of the chosen file exceeds the limit.
    MaxFileSize = 6,
    /// User has already started the import flow in a different window.
    ImportAlreadyActive = 7,
    /// User tried to import too many passwords from one file.
    NumPasswordsExceeded = 8,
    /// Conflicts found and they need to be resolved by the user.
    Conflicts = 9,
}

impl ImportResultsStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Conflicts;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_cpp() {
        let entry = ImportEntry::default();
        assert_eq!(entry.status, ImportEntryStatus::UnknownError);
        assert_eq!(entry.id, 0);
        let results = ImportResults::default();
        assert_eq!(results.status, ImportResultsStatus::None);
        assert_eq!(results.number_imported, 0);
        assert!(results.displayed_entries.is_empty());
    }

    #[test]
    fn max_values() {
        assert_eq!(ImportEntryStatus::MAX_VALUE as i32, 13);
        assert_eq!(ImportResultsStatus::MAX_VALUE as i32, 9);
    }
}
