// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-ins for the parts of the Crashpad library that
//! `crashpad_database_manager` calls: `crashpad::CrashReportDatabase`,
//! `crashpad::Settings` and the two `Initialize` functions.
//!
//! The Crashpad library (`third_party/crashpad`) is not in the source tree, so
//! its headers cannot be ported. The manager's own logic is ported against these
//! traits. The embedder supplies the implementation, and the tests use a fake.

use std::fmt;

use storage_browser_s1::file_path::FilePath;

/// `crashpad::CrashReportDatabase::OperationStatus`.
///
/// The Crashpad header is not in the tree, so the numeric values are not
/// compared with it. The port takes `0` as the success value (`kNoError`)
/// without checking that against Crashpad. Other values are the database's own
/// codes. The manager prints them as numbers, as the C++ does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationStatus(pub i32);

impl OperationStatus {
    /// `kNoError`.
    pub const NO_ERROR: OperationStatus = OperationStatus(0);
}

/// `crashpad::UUID`: the report identifier, printed in its canonical text form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uuid {
    text: String,
}

impl Uuid {
    /// Wraps the canonical text form of a UUID.
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}

impl fmt::Display for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// `crashpad::CrashReportDatabase::Report`: the fields the manager reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub uuid: Uuid,
    pub file_path: FilePath,
    /// Assigned only when the report has been uploaded.
    pub id: String,
    /// `time_t`: seconds since the Unix epoch.
    pub creation_time: i64,
    pub uploaded: bool,
    pub upload_attempts: i32,
}

/// `crashpad::Settings`: the settings stored in the database.
pub trait CrashpadSettings {
    /// `SetUploadsEnabled`. Returns false on failure.
    fn set_uploads_enabled(&self, enabled: bool) -> bool;

    /// `GetUploadsEnabled`. Returns `None` on failure.
    fn get_uploads_enabled(&self) -> Option<bool>;
}

/// `crashpad::CrashReportDatabase`: the operations the manager uses.
pub trait CrashReportDatabase {
    /// `GetSettings()`. `None` if the database has no settings.
    fn settings(&self) -> Option<&dyn CrashpadSettings>;

    /// `GetCompletedReports`: the reports that are complete.
    fn get_completed_reports(&self) -> Result<Vec<Report>, OperationStatus>;

    /// `GetPendingReports`: the reports that are not uploaded yet.
    fn get_pending_reports(&self) -> Result<Vec<Report>, OperationStatus>;

    /// `DeleteReport`.
    fn delete_report(&self, uuid: &Uuid) -> OperationStatus;
}

/// The two static `Initialize` functions of `crashpad::CrashReportDatabase`.
pub trait CrashpadLibrary {
    /// `CrashReportDatabase::Initialize`: creates the database if needed.
    /// `None` if it cannot be opened.
    fn initialize(&self, path: &FilePath) -> Option<Box<dyn CrashReportDatabase>>;

    /// `CrashReportDatabase::InitializeWithoutCreating`: opens an existing
    /// database and does not create the root directory. `None` if it cannot be
    /// opened.
    fn initialize_without_creating(&self, path: &FilePath) -> Option<Box<dyn CrashReportDatabase>>;
}
