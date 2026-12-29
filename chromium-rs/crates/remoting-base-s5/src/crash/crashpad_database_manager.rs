// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/crash/crashpad_database_manager.{h,cc}`: opens the
//! Crashpad database, logs its reports and deletes old ones.
//!
//! ## Differences from the C++
//!
//! - The C++ `CrashpadDatabaseManager::Logger` is the trait
//!   [`Logger`] of `remoting-host-s9`, re-exported here. The platform hooks
//!   (`ResolveCrashpadDatabasePath` and `PrepareDatabaseForInspection`) are the
//!   trait [`CrashpadDatabasePlatform`], also from there. The manager takes both
//!   and the Crashpad library, [`CrashpadLibrary`], as references, since the C++
//!   free functions `GetCrashpadDatabasePath()` and the `internal::` hooks have
//!   no Rust equivalent without them.
//! - The Crashpad library is the trait [`CrashpadLibrary`] in
//!   `crashpad_report_database`. Its statuses are the numbers of
//!   [`OperationStatus`].
//! - The `Logger` takes `&str`, so a file name that is not UTF-8 is written
//!   with replacement characters.
//! - `base::File::ErrorToString` has no port. The message after "File Error:" is
//!   the text of the `std::io::Error`.
//! - `std::sort` is not stable. This port sorts stably, so reports with the same
//!   creation time keep the order of the database.
//! - `base::Time::Now()` and `UTCExplode` have no port in `chromium-base`. The
//!   time is read from the system clock as microseconds, and the calendar date
//!   is computed here.

use std::cell::OnceCell;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::TimeDelta;
use storage_browser_s1::file_path::FilePath;

use super::crashpad_database_posix::{from_path, is_initialized_crashpad_database, to_path_buf};
use super::crashpad_report_database::{
    CrashReportDatabase, CrashpadLibrary, OperationStatus, Report,
};

pub use remoting_host_s9::base::crash::crashpad_database_platform::{
    CrashpadDatabasePlatform, Logger, ScopedClosureRunner,
};

/// The default production Crashpad upload endpoint.
pub const DEFAULT_CRASHPAD_UPLOAD_URL: &str = "https://clients2.google.com/cr/report";

/// The maximum length (without the trailing NUL) of a Crashpad upload URL
/// override. It matches the 1024-wchar limit of `base::win::RegKey::ReadValue`.
pub const MAX_CRASHPAD_UPLOAD_URL_CHARS: usize = 1023;

/// Maximum number of crash reports to log. Reports are sorted by timestamp, so
/// the most recent ones are logged.
const MAX_REPORTS_TO_LOG: usize = 2;

/// Maximum number of crash reports to retain in the database. When there are
/// more, the oldest ones are deleted, whatever their age.
const MAX_REPORTS_TO_RETAIN: usize = 20;

/// Maximum number of days to keep reports in the local database.
const MAX_REPORT_AGE_DAYS: i64 = 7;

thread_local! {
    // `GetCrashpadDatabasePath()` caches its result in a static. The cache is
    // per thread here, so that tests on several threads do not share it.
    static CRASHPAD_DATABASE_PATH: OnceCell<FilePath> = const { OnceCell::new() };
}

/// `GetCrashpadDatabasePath`: the database path of the platform. It is
/// resolved once per thread, and it may create a fallback temporary directory.
pub fn get_crashpad_database_path(platform: &dyn CrashpadDatabasePlatform) -> FilePath {
    CRASHPAD_DATABASE_PATH.with(|cell| {
        cell.get_or_init(|| {
            from_path(&platform.resolve_crashpad_database_path(/*allow_create_temp_dir=*/ true))
        })
        .clone()
    })
}

/// `GetCrashpadDatabasePathWithoutCreating`: like [`get_crashpad_database_path`],
/// but never creates a fallback directory. Returns an empty path if there is
/// none.
pub fn get_crashpad_database_path_without_creating(
    platform: &dyn CrashpadDatabasePlatform,
) -> FilePath {
    from_path(&platform.resolve_crashpad_database_path(/*allow_create_temp_dir=*/ false))
}

/// `NormalizeCrashpadDatabasePath`: strips trailing separators and trailing `.`
/// components, so that `lstat` inspects the final component itself.
pub fn normalize_crashpad_database_path(path: &FilePath) -> FilePath {
    let mut normalized = path.strip_trailing_separators();
    while normalized.base_name().value() == b"." && normalized != normalized.dir_name() {
        normalized = normalized.dir_name().strip_trailing_separators();
    }
    normalized
}

/// `IsValidCrashpadUploadUrlOverride`: checks an admin-configured upload URL.
///
/// Only a strict subset of the URLs that WinHTTP, libcurl and Crashpad accept
/// is valid: at most [`MAX_CRASHPAD_UPLOAD_URL_CHARS`] printable ASCII
/// characters, an `http://` or `https://` scheme in lower case, an ASCII host
/// name or IPv4 address, an optional port, and a `/` path with no `#`. Plain
/// HTTP is allowed only for loopback.
pub fn is_valid_crashpad_upload_url_override(url: &str) -> bool {
    let url = url.as_bytes();
    if url.is_empty() || url.len() > MAX_CRASHPAD_UPLOAD_URL_CHARS || url.contains(&b'#') {
        return false;
    }
    if url.iter().any(|&c| c <= 0x20 || c >= 0x7f) {
        return false;
    }
    const HTTPS_PREFIX: &[u8] = b"https://";
    const HTTP_PREFIX: &[u8] = b"http://";
    let (is_http, scheme_len) = if url.starts_with(HTTPS_PREFIX) {
        (false, HTTPS_PREFIX.len())
    } else if url.starts_with(HTTP_PREFIX) {
        (true, HTTP_PREFIX.len())
    } else {
        return false;
    };
    let Some(authority_end) = url
        .iter()
        .skip(scheme_len)
        .position(|&c| c == b'/' || c == b'?')
        .map(|p| p + scheme_len)
    else {
        return false;
    };
    if url.get(authority_end) != Some(&b'/') {
        return false;
    }
    let Some(authority) = url.get(scheme_len..authority_end) else {
        return false;
    };
    if authority.is_empty() || authority.contains(&b'@') {
        return false;
    }
    let mut host = authority;
    if let Some(colon_pos) = authority.iter().position(|&c| c == b':') {
        host = &authority[..colon_pos];
        let port_str = &authority[colon_pos + 1..];
        if port_str.is_empty() || !port_str.iter().all(u8::is_ascii_digit) {
            return false;
        }
        // `base::StringToUint` fails on overflow, which `parse` does too.
        let Some(port) = std::str::from_utf8(port_str)
            .ok()
            .and_then(|digits| digits.parse::<u32>().ok())
        else {
            return false;
        };
        if !(1..=65535).contains(&port) {
            return false;
        }
    }
    let contains = |needle: &[u8]| host.windows(needle.len()).any(|w| w == needle);
    if host.is_empty()
        || host.first() == Some(&b'.')
        || host.last() == Some(&b'.')
        || host.first() == Some(&b'-')
        || host.last() == Some(&b'-')
        || contains(b"..")
        || contains(b".-")
        || contains(b"-.")
        || !host
            .iter()
            .all(|&c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
    {
        return false;
    }
    if is_http && host != b"127.0.0.1" && !host.eq_ignore_ascii_case(b"localhost") {
        return false;
    }
    true
}

/// `FormatTime`: formats a `time_t` as "YYYY-MM-DD HH:MM:SS UTC".
///
/// The C++ avoids `base::TimeFormatHTTP` because the handler does not
/// initialize ICU, and this port needs no ICU either.
pub fn format_time(time_t_secs: i64) -> String {
    let secs = i128::from(time_t_secs);
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        year,
        month,
        day,
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60
    )
}

/// The civil date of a day count from 1970-01-01, with the proleptic Gregorian
/// calendar. The result is (year, month, day).
fn civil_from_days(days: i128) -> (i128, i128, i128) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The current time in microseconds since the Unix epoch.
fn now_micros() -> i128 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i128::try_from(elapsed.as_micros()).unwrap_or(i128::MAX),
        Err(before) => -i128::try_from(before.duration().as_micros()).unwrap_or(i128::MAX),
    }
}

/// `CrashpadDatabaseManager`: opens and reads the Crashpad database, and
/// logs and cleans up its reports.
pub struct CrashpadDatabaseManager<'a> {
    logger: &'a dyn Logger,
    platform: &'a dyn CrashpadDatabasePlatform,
    library: &'a dyn CrashpadLibrary,
    database: Option<Box<dyn CrashReportDatabase>>,
    reports_loaded: bool,
    completed_reports: Vec<Report>,
    pending_reports: Vec<Report>,
}

impl<'a> CrashpadDatabaseManager<'a> {
    /// Creates a manager that logs through `logger`, resolves paths and runs the
    /// inspection hooks through `platform`, and opens databases through
    /// `library`.
    pub fn new(
        logger: &'a dyn Logger,
        platform: &'a dyn CrashpadDatabasePlatform,
        library: &'a dyn CrashpadLibrary,
    ) -> Self {
        Self {
            logger,
            platform,
            library,
            database: None,
            reports_loaded: false,
            completed_reports: Vec::new(),
            pending_reports: Vec::new(),
        }
    }

    /// `InitializeCrashpadDatabase`: initializes the database at
    /// `database_path`. If the path is empty, uses
    /// [`get_crashpad_database_path`]. Returns false on failure.
    pub fn initialize_crashpad_database(&mut self, database_path: &FilePath) -> bool {
        let path = if database_path.is_empty() {
            get_crashpad_database_path(self.platform)
        } else {
            database_path.clone()
        };
        self.initialize_crashpad_database_at_resolved_path(&path)
    }

    /// `InitializeCrashpadDatabaseAtResolvedPath`.
    fn initialize_crashpad_database_at_resolved_path(
        &mut self,
        target_database_path: &FilePath,
    ) -> bool {
        self.reset();
        if target_database_path.is_empty() {
            self.logger.log_error("Crash database path is empty.");
            return false;
        }
        let target = to_path_buf(target_database_path);
        if let Err(error) = fs::create_dir_all(&target) {
            self.logger.log_error(&format!(
                "Unable to get directory for crash database: {}",
                String::from_utf8_lossy(target_database_path.value())
            ));
            self.logger.log_error(&format!("File Error: {error}"));
            return false;
        }
        self.database = self.library.initialize(target_database_path);
        if self.database.is_none() {
            self.logger.log_error("Unable to initialize crash database");
            return false;
        }
        // Load and sort the completed and pending crash reports.
        if !self.load_completed_reports() || !self.load_pending_reports() {
            self.reset();
            return false;
        }
        self.reports_loaded = true;
        true
    }

    /// `InitializeCrashpadDatabaseWithoutCreating`: opens an existing database
    /// without creating its directories. The database handle is released before
    /// this returns, so only the log methods work afterwards.
    ///
    /// The C++ also checks, for a root process, the ancestors of the path and
    /// the credentials to adopt; those checks are in
    /// `prepare_database_for_inspection` of the platform.
    pub fn initialize_crashpad_database_without_creating(
        &mut self,
        database_path: &FilePath,
    ) -> bool {
        self.reset();
        let target = if database_path.is_empty() {
            get_crashpad_database_path_without_creating(self.platform)
        } else {
            database_path.clone()
        };
        if target.is_empty() {
            self.logger.log_error("Crash database path is empty.");
            return false;
        }
        let target = normalize_crashpad_database_path(&target);
        let inspection_guard = self
            .platform
            .prepare_database_for_inspection(&to_path_buf(&target), self.logger);
        self.inspect_prepared_crashpad_database(&target, inspection_guard)
    }

    /// `InspectPreparedCrashpadDatabase`: loads the reports of the normalized
    /// `target_database_path` while `inspection_guard` is held, and releases the
    /// guard before returning. Returns false if the guard is `None`.
    fn inspect_prepared_crashpad_database(
        &mut self,
        target_database_path: &FilePath,
        mut inspection_guard: Option<ScopedClosureRunner>,
    ) -> bool {
        if inspection_guard.is_none() {
            return false;
        }
        // The library's `InitializeWithoutCreating` still creates the internal
        // subdirectories and the transient lock files. So they must exist already.
        if !is_initialized_crashpad_database(target_database_path) {
            self.logger.log_error(&format!(
                "Crash database directory is not initialized: {}",
                String::from_utf8_lossy(target_database_path.value())
            ));
            return false;
        }
        self.database = self
            .library
            .initialize_without_creating(target_database_path);
        if self.database.is_none() {
            self.logger.log_error(&format!(
                "Unable to open existing crash database: {}",
                String::from_utf8_lossy(target_database_path.value())
            ));
            return false;
        }
        let loaded = self.load_completed_reports() && self.load_pending_reports();
        // Release the database handle before the credentials are restored, so
        // that mutating methods cannot run on a database as root.
        self.database = None;
        inspection_guard.take();
        if !loaded {
            self.reset();
            return false;
        }
        self.reports_loaded = true;
        true
    }

    /// `EnableReportUploads`: turns on uploads in the database settings. Fails
    /// before initialization, and after the read-only initialization.
    pub fn enable_report_uploads(&mut self) -> bool {
        let enabled = self
            .database
            .as_ref()
            .and_then(|database| database.settings())
            .is_some_and(|settings| settings.set_uploads_enabled(true));
        if !enabled {
            self.logger
                .log_error("Unable to enable Crashpad report uploads");
            return false;
        }
        true
    }

    /// `LogCompletedCrashpadReports`.
    pub fn log_completed_crashpad_reports(&self) {
        if !self.reports_loaded {
            self.logger
                .log_error("Crashpad database has not been initialized");
            return;
        }
        self.log_crash_reports(&self.completed_reports, "Completed");
    }

    /// `LogPendingCrashpadReports`.
    pub fn log_pending_crashpad_reports(&self) {
        if !self.reports_loaded {
            self.logger
                .log_error("Crashpad database has not been initialized");
            return;
        }
        self.log_crash_reports(&self.pending_reports, "Pending");
    }

    /// `CleanupCompletedCrashpadReports`: deletes the old completed reports,
    /// then reloads them.
    pub fn cleanup_completed_crashpad_reports(&mut self) -> bool {
        if self.database.is_none() {
            self.logger
                .log_error("Crashpad database has not been initialized");
            return false;
        }
        let mut reports = std::mem::take(&mut self.completed_reports);
        self.cleanup_crash_reports(&mut reports);
        self.completed_reports = reports;
        // Reload the completed reports, since some entries may have been deleted.
        self.load_completed_reports()
    }

    /// `Reset`: drops the database handle and the loaded reports.
    fn reset(&mut self) {
        self.database = None;
        self.reports_loaded = false;
        self.completed_reports.clear();
        self.pending_reports.clear();
    }

    /// `LoadCompletedReports`.
    fn load_completed_reports(&mut self) -> bool {
        self.completed_reports.clear();
        let Some(database) = self.database.as_ref() else {
            return false;
        };
        match database.get_completed_reports() {
            Ok(mut reports) => {
                sort_crash_reports(&mut reports);
                self.completed_reports = reports;
                true
            }
            Err(status) => {
                self.logger.log_error(&format!(
                    "Unable to read completed crash reports: {}",
                    status.0
                ));
                false
            }
        }
    }

    /// `LoadPendingReports`.
    fn load_pending_reports(&mut self) -> bool {
        self.pending_reports.clear();
        let Some(database) = self.database.as_ref() else {
            return false;
        };
        match database.get_pending_reports() {
            Ok(mut reports) => {
                sort_crash_reports(&mut reports);
                self.pending_reports = reports;
                true
            }
            Err(status) => {
                self.logger.log_error(&format!(
                    "Unable to read pending crash reports: {}",
                    status.0
                ));
                false
            }
        }
    }

    /// `LogCrashReportInfo`.
    fn log_crash_report_info(&self, report: &Report) {
        if report.id.is_empty() {
            // `id` is set only when the report has been uploaded.
            self.logger.log("  Crash id: <unassigned>");
        } else {
            self.logger.log(&format!(
                "  Crash id: {} (http://go/crash/{})",
                report.id, report.id
            ));
        }
        self.logger.log(&format!(
            "    path: {}",
            String::from_utf8_lossy(report.file_path.value())
        ));
        self.logger.log(&format!("    uuid: {}", report.uuid));
        self.logger.log(&format!(
            "    created: {}",
            format_time(report.creation_time)
        ));
        let uploaded = if report.uploaded { "yes" } else { "no" };
        self.logger.log(&format!(
            "    uploaded: {} (attempts: {})",
            uploaded, report.upload_attempts
        ));
    }

    /// `LogCrashReports`.
    fn log_crash_reports(&self, reports: &[Report], report_type: &str) {
        let num_reports = reports.len();
        if num_reports > MAX_REPORTS_TO_LOG {
            self.logger.log(&format!(
                "Recent {report_type} crash reports: {num_reports} (most recent {MAX_REPORTS_TO_LOG} shown)"
            ));
        } else {
            self.logger.log(&format!(
                "Recent {report_type} crash reports: {num_reports}"
            ));
        }
        for report in reports.iter().take(MAX_REPORTS_TO_LOG) {
            self.log_crash_report_info(report);
        }
    }

    /// `CleanupCrashReports`: deletes the reports beyond the retained count, and
    /// then the uploaded and the not-uploaded reports older than the age limit.
    /// Returns false on the first failed deletion.
    fn cleanup_crash_reports(&self, reports: &mut Vec<Report>) -> bool {
        let Some(database) = self.database.as_ref() else {
            return false;
        };
        // Delete the oldest reports if there are too many in the database.
        if reports.len() > MAX_REPORTS_TO_RETAIN {
            self.logger.log(&format!(
                "Too many crash reports in database. Retaining most recent {MAX_REPORTS_TO_RETAIN}"
            ));
            for report in reports.iter().skip(MAX_REPORTS_TO_RETAIN) {
                let creation_time = format_time(report.creation_time);
                self.logger.log(&format!(
                    "  Deleting crash report: {} ({}) {}",
                    report.id, report.uuid, creation_time
                ));
                let status = database.delete_report(&report.uuid);
                if status != OperationStatus::NO_ERROR {
                    self.logger.log_error(&format!(
                        "  Unable to delete crash report: {} {} ({})",
                        status.0, report.id, report.uuid
                    ));
                    return false;
                }
            }
            reports.truncate(MAX_REPORTS_TO_RETAIN);
        }

        // The C++ compares microseconds: `base::Time::FromTimeT` and `Days`.
        let threshold =
            now_micros() - i128::from(TimeDelta::from_days(MAX_REPORT_AGE_DAYS).in_micros());

        // Delete old reports that have been uploaded.
        let mut header_shown = false;
        for report in reports.iter() {
            let created = i128::from(report.creation_time) * 1_000_000;
            if report.uploaded && created < threshold {
                if !header_shown {
                    header_shown = true;
                    self.logger.log(&format!(
                        "Deleting uploaded crash reports older than {MAX_REPORT_AGE_DAYS} days:"
                    ));
                }
                self.logger.log(&format!(
                    "  Deleting crash report: {} ({})",
                    report.id,
                    format_time(report.creation_time)
                ));
                let status = database.delete_report(&report.uuid);
                if status != OperationStatus::NO_ERROR {
                    self.logger.log_error(&format!(
                        "  Unable to delete uploaded crash report: {} {} ({})",
                        status.0, report.id, report.uuid
                    ));
                    return false;
                }
            }
        }

        // Delete old reports that have not been uploaded.
        header_shown = false;
        for report in reports.iter() {
            let created = i128::from(report.creation_time) * 1_000_000;
            if !report.uploaded && created < threshold {
                if !header_shown {
                    header_shown = true;
                    self.logger.log(&format!(
                        "Deleting crash reports older than {MAX_REPORT_AGE_DAYS} days:"
                    ));
                }
                // Only uploaded reports have an `id`, so the UUID is logged.
                self.logger.log(&format!(
                    "  Deleting crash report: {} ({})",
                    report.uuid,
                    format_time(report.creation_time)
                ));
                let status = database.delete_report(&report.uuid);
                if status != OperationStatus::NO_ERROR {
                    self.logger.log_error(&format!(
                        "  Unable to delete old crash report: {} ({})",
                        status.0, report.uuid
                    ));
                    return false;
                }
            }
        }
        true
    }
}

/// `SortCrashReports`: the newest report first.
fn sort_crash_reports(reports: &mut [Report]) {
    reports.sort_by_key(|report| std::cmp::Reverse(report.creation_time));
}

#[cfg(test)]
#[path = "crashpad_database_manager_tests.rs"]
mod tests;
