// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `crashpad_database_manager_unittest.cc`.
//!
//! The Crashpad library is not in the tree. [`FakeCrashpad`] is a database
//! that keeps its settings and reports in files under the database directory,
//! with the layout that `is_initialized_crashpad_database` checks. The tests
//! that wrote reports through Crashpad's `PrepareNewCrashReport` and
//! `RecordUploadComplete` add them with [`FakeDatabase::add_report`] instead.
//!
//! The credential tests use [`FakeCredentials`] for the system calls, since
//! `std` cannot make them. Where a test reads the process's own IDs, they come
//! from `/proc/self/status`.

use std::cell::{Cell, RefCell};
use std::fs;
use std::io;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use remoting_host_s9::base::crash::crashpad_database_platform::{
    CrashpadDatabasePlatform, Logger, ScopedClosureRunner,
};
use storage_browser_s1::file_path::FilePath;

use crate::crash::crashpad_database_manager::{
    is_valid_crashpad_upload_url_override, CrashpadDatabaseManager, MAX_CRASHPAD_UPLOAD_URL_CHARS,
};
use crate::crash::crashpad_database_posix::{
    from_path, has_trusted_crashpad_database_ancestors,
    has_trusted_crashpad_database_ancestors_for_testing,
    internal::{get_current_process_thread_count, thread_count_from_proc_task_link_count},
    is_initialized_crashpad_database, is_single_thread_count_for_testing,
    is_single_threaded_for_testing, is_trusted_crashpad_database_owner_and_mode,
    prepare_database_for_inspection, to_path_buf, CredentialSyscalls, ScopedEffectiveCredentials,
};
use crate::crash::crashpad_report_database::{
    CrashReportDatabase, CrashpadLibrary, CrashpadSettings, OperationStatus, Report, Uuid,
};

/// The status of the fake database for a missing report.
const FAKE_REPORT_NOT_FOUND: i32 = 2;
/// The status of the fake database for a failed read.
const FAKE_READ_FAILED: i32 = 1;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A directory that is removed when it goes out of scope, as `ScopedTempDir`.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "crashpad-manager-test-{}-{}-{}",
            process::id(),
            n,
            nanos
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> FilePath {
        from_path(&self.path)
    }

    fn join(&self, name: &str) -> FilePath {
        self.path().append(name.as_bytes())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The effective and group IDs of this process, from `/proc/self/status`.
fn real_ids() -> (u32, u32) {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let field = |key: &str| -> u32 {
        status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| rest.split_whitespace().nth(1))
            .and_then(|id| id.parse().ok())
            .unwrap()
    };
    (field("Uid:"), field("Gid:"))
}

/// The `Logger` of the tests. It keeps every message.
#[derive(Default)]
struct TestLogger {
    messages: RefCell<Vec<String>>,
    errors: RefCell<Vec<String>>,
}

impl Logger for TestLogger {
    fn log(&self, message: &str) {
        self.messages.borrow_mut().push(message.to_string());
    }

    fn log_error(&self, message: &str) {
        self.errors.borrow_mut().push(message.to_string());
    }
}

/// The fake system calls of the credential switch, modelling macOS and XNU:
/// `setgroups()` normalizes an empty list to `{0}` and overwrites the effective
/// GID, and `setegid()` updates both the GID and the first group.
struct FakeCredentials {
    euid: Cell<u32>,
    egid: Cell<u32>,
    thread_count: Cell<Option<usize>>,
    groups: RefCell<Vec<u32>>,
    fail_next_set_egid: Cell<bool>,
    fail_next_set_euid: Cell<bool>,
}

impl FakeCredentials {
    fn new(euid: u32, egid: u32, groups: Vec<u32>) -> Rc<Self> {
        Rc::new(Self {
            euid: Cell::new(euid),
            egid: Cell::new(egid),
            thread_count: Cell::new(Some(1)),
            groups: RefCell::new(groups),
            fail_next_set_egid: Cell::new(false),
            fail_next_set_euid: Cell::new(false),
        })
    }

    /// The fake of the process's own IDs, with one thread.
    fn for_this_process() -> Rc<Self> {
        let (euid, egid) = real_ids();
        Self::new(euid, egid, Vec::new())
    }
}

fn permission_denied() -> io::Error {
    io::Error::from(io::ErrorKind::PermissionDenied)
}

impl CredentialSyscalls for FakeCredentials {
    fn get_euid(&self) -> u32 {
        self.euid.get()
    }

    fn get_egid(&self) -> u32 {
        self.egid.get()
    }

    fn get_thread_count(&self) -> Option<usize> {
        self.thread_count.get()
    }

    fn get_groups(&self) -> Option<Vec<u32>> {
        Some(self.groups.borrow().clone())
    }

    fn set_groups(&self, new_groups: &[u32]) -> io::Result<()> {
        if self.euid.get() != 0 {
            return Err(permission_denied());
        }
        let mut groups = self.groups.borrow_mut();
        *groups = if new_groups.is_empty() {
            vec![0]
        } else {
            new_groups.to_vec()
        };
        self.egid.set(groups.first().copied().unwrap_or(0));
        Ok(())
    }

    fn set_egid(&self, gid: u32) -> io::Result<()> {
        if self.fail_next_set_egid.replace(false) {
            return Err(permission_denied());
        }
        self.egid.set(gid);
        if let Some(first) = self.groups.borrow_mut().first_mut() {
            *first = gid;
        }
        Ok(())
    }

    fn set_euid(&self, uid: u32) -> io::Result<()> {
        if self.fail_next_set_euid.replace(false) {
            return Err(permission_denied());
        }
        self.euid.set(uid);
        Ok(())
    }
}

/// The contents of the report file of the fake database.
fn report_file_contents(report: &Report) -> String {
    format!(
        "uuid={}\nid={}\ncreation_time={}\nuploaded={}\nupload_attempts={}\n",
        report.uuid,
        report.id,
        report.creation_time,
        if report.uploaded { 1 } else { 0 },
        report.upload_attempts
    )
}

/// Reads a report file written by [`report_file_contents`].
fn parse_report_file(path: &Path) -> Option<Report> {
    let text = fs::read_to_string(path).ok()?;
    let mut uuid = None;
    let mut id = None;
    let mut creation_time = None;
    let mut uploaded = None;
    let mut upload_attempts = None;
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        match key {
            "uuid" => uuid = Some(value.to_string()),
            "id" => id = Some(value.to_string()),
            "creation_time" => creation_time = value.parse().ok(),
            "uploaded" => uploaded = Some(value == "1"),
            "upload_attempts" => upload_attempts = value.parse().ok(),
            _ => return None,
        }
    }
    Some(Report {
        uuid: Uuid::new(uuid?),
        file_path: from_path(path),
        id: id?,
        creation_time: creation_time?,
        uploaded: uploaded?,
        upload_attempts: upload_attempts?,
    })
}

/// The settings of the fake database: one file that holds "1" or "0".
struct FakeSettings {
    file: PathBuf,
}

impl CrashpadSettings for FakeSettings {
    fn set_uploads_enabled(&self, enabled: bool) -> bool {
        fs::write(&self.file, if enabled { "1" } else { "0" }).is_ok()
    }

    fn get_uploads_enabled(&self) -> Option<bool> {
        match fs::read_to_string(&self.file) {
            Ok(text) if text == "1" => Some(true),
            Ok(text) if text == "0" => Some(false),
            Ok(_) => None,
            // Nothing is stored yet, so uploads are off.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Some(false),
            Err(_) => None,
        }
    }
}

/// The fake database. Its reports are the files in `completed` and `pending`.
struct FakeDatabase {
    root: PathBuf,
    settings: FakeSettings,
}

impl FakeDatabase {
    /// Makes the layout of an initialized database, and opens it.
    fn initialize(path: &FilePath) -> Option<Self> {
        let root = to_path_buf(path);
        for dir in ["", "new", "pending", "completed", "attachments"] {
            fs::create_dir_all(root.join(dir)).ok()?;
        }
        Self::open(path)
    }

    fn open(path: &FilePath) -> Option<Self> {
        let root = to_path_buf(path);
        if !root.is_dir() {
            return None;
        }
        let settings = FakeSettings {
            file: root.join("settings.dat"),
        };
        Some(Self { root, settings })
    }

    /// Writes a report into `completed` (if `completed` is true) or `pending`.
    fn add_report(&self, completed: bool, report: &Report) {
        let dir = if completed { "completed" } else { "pending" };
        let file = self.root.join(dir).join(format!("{}.report", report.uuid));
        fs::write(file, report_file_contents(report)).unwrap();
    }

    fn read_reports(&self, dir: &str) -> Result<Vec<Report>, OperationStatus> {
        let entries =
            fs::read_dir(self.root.join(dir)).map_err(|_| OperationStatus(FAKE_READ_FAILED))?;
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "report"))
            .collect();
        paths.sort();
        Ok(paths
            .iter()
            .filter_map(|path| parse_report_file(path))
            .collect())
    }
}

impl CrashReportDatabase for FakeDatabase {
    fn settings(&self) -> Option<&dyn CrashpadSettings> {
        Some(&self.settings)
    }

    fn get_completed_reports(&self) -> Result<Vec<Report>, OperationStatus> {
        self.read_reports("completed")
    }

    fn get_pending_reports(&self) -> Result<Vec<Report>, OperationStatus> {
        self.read_reports("pending")
    }

    fn delete_report(&self, uuid: &Uuid) -> OperationStatus {
        let file_name = format!("{uuid}.report");
        for dir in ["completed", "pending"] {
            let file = self.root.join(dir).join(&file_name);
            if file.is_file() {
                return match fs::remove_file(file) {
                    Ok(()) => OperationStatus::NO_ERROR,
                    Err(_) => OperationStatus(FAKE_READ_FAILED),
                };
            }
        }
        OperationStatus(FAKE_REPORT_NOT_FOUND)
    }
}

/// The fake Crashpad library.
struct FakeCrashpad;

impl CrashpadLibrary for FakeCrashpad {
    fn initialize(&self, path: &FilePath) -> Option<Box<dyn CrashReportDatabase>> {
        FakeDatabase::initialize(path).map(|db| Box::new(db) as Box<dyn CrashReportDatabase>)
    }

    fn initialize_without_creating(&self, path: &FilePath) -> Option<Box<dyn CrashReportDatabase>> {
        FakeDatabase::open(path).map(|db| Box::new(db) as Box<dyn CrashReportDatabase>)
    }
}

/// The platform hooks of the tests. The path resolver is not used by these
/// tests, and the inspection hook is the POSIX one with fake credentials.
struct FakePlatform {
    syscalls: Rc<FakeCredentials>,
}

impl FakePlatform {
    fn new() -> Self {
        Self {
            syscalls: FakeCredentials::for_this_process(),
        }
    }
}

impl CrashpadDatabasePlatform for FakePlatform {
    fn resolve_crashpad_database_path(&self, _allow_create_temp_dir: bool) -> PathBuf {
        PathBuf::new()
    }

    fn prepare_database_for_inspection(
        &self,
        normalized_path: &Path,
        logger: &dyn Logger,
    ) -> Option<ScopedClosureRunner> {
        let syscalls: Rc<dyn CredentialSyscalls> = self.syscalls.clone();
        prepare_database_for_inspection(&from_path(normalized_path), logger, syscalls)
    }
}

/// The `Logger` that records whether the inspection guard had been released
/// when an error was logged.
struct ObservingLogger {
    guard_released: Rc<Cell<bool>>,
    released_during_error: Rc<Cell<bool>>,
}

impl Logger for ObservingLogger {
    fn log(&self, _message: &str) {}

    fn log_error(&self, _message: &str) {
        self.released_during_error.set(self.guard_released.get());
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[test]
fn initialize_with_custom_path() {
    let temp = TempDir::new();
    let logger = TestLogger::default();
    let platform = FakePlatform::new();
    let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &FakeCrashpad);
    let db_path = temp.join("crash_db");
    assert!(manager.initialize_crashpad_database(&db_path));
    assert!(to_path_buf(&db_path).is_dir());
    assert!(logger.errors.borrow().is_empty());
}

#[test]
fn enable_report_uploads() {
    let temp = TempDir::new();
    let logger = TestLogger::default();
    let platform = FakePlatform::new();
    let library = FakeCrashpad;
    let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &library);
    let db_path = temp.join("crash_db");
    assert!(manager.initialize_crashpad_database(&db_path));

    let database = library.initialize_without_creating(&db_path).unwrap();
    let settings = database.settings().unwrap();
    assert_eq!(settings.get_uploads_enabled(), Some(false));
    assert!(manager.enable_report_uploads());
    assert_eq!(settings.get_uploads_enabled(), Some(true));
    assert!(logger.errors.borrow().is_empty());
}

#[test]
fn enable_report_uploads_fails_without_database() {
    let logger = TestLogger::default();
    let platform = FakePlatform::new();
    let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &FakeCrashpad);
    assert!(!manager.enable_report_uploads());
    let errors = logger.errors.borrow();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("enable"));
}

#[test]
fn empty_database_path_fails_initialization() {
    let temp = TempDir::new();
    let logger = TestLogger::default();
    let platform = FakePlatform::new();
    let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &FakeCrashpad);
    let db_path = temp.join("crash_db");
    assert!(manager.initialize_crashpad_database(&db_path));
    assert!(!manager.initialize_crashpad_database_at_resolved_path(&FilePath::new()));
    {
        let errors = logger.errors.borrow();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("empty"));
    }
    // A failed re-initialization resets the database handle that was open.
    assert!(!manager.enable_report_uploads());
}

#[test]
fn log_and_cleanup_reports_empty_database() {
    let temp = TempDir::new();
    let logger = TestLogger::default();
    let platform = FakePlatform::new();
    let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &FakeCrashpad);
    let db_path = temp.join("crash_db");
    assert!(manager.initialize_crashpad_database(&db_path));
    manager.log_completed_crashpad_reports();
    manager.log_pending_crashpad_reports();
    assert!(manager.cleanup_completed_crashpad_reports());
    assert!(logger.errors.borrow().is_empty());
}

#[test]
fn log_and_cleanup_with_reports() {
    let temp = TempDir::new();
    let logger = TestLogger::default();
    let platform = FakePlatform::new();
    let db_path = temp.join("crash_db");
    // Stands for the report that Crashpad's PrepareNewCrashReport, its upload
    // and RecordUploadComplete would create.
    let database = FakeDatabase::initialize(&db_path).unwrap();
    database.add_report(
        true,
        &Report {
            uuid: Uuid::new("0c5e2a2e-6a54-4bb4-9f3b-7a1c0d5b8e11"),
            file_path: db_path.append(b"completed/report"),
            id: "test_crash_id".to_string(),
            creation_time: now_secs(),
            uploaded: true,
            upload_attempts: 1,
        },
    );
    let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &FakeCrashpad);
    assert!(manager.initialize_crashpad_database(&db_path));
    manager.log_completed_crashpad_reports();
    manager.log_pending_crashpad_reports();
    assert!(manager.cleanup_completed_crashpad_reports());
    assert!(logger.errors.borrow().is_empty());
    let found_created_timestamp = logger
        .messages
        .borrow()
        .iter()
        .any(|msg| msg.contains("created:") && msg.contains("UTC"));
    assert!(found_created_timestamp);
}

#[test]
fn is_valid_crashpad_upload_url_override_cases() {
    let valid_urls = [
        "https://clients2.google.com/cr/staging_report",
        "https://example.com:8443/upload?foo=1",
        "https://my-host.corp.example.com/",
        "http://127.0.0.1/cr/report",
        "http://127.0.0.1:8080/cr/report",
        "http://localhost:9000/cr/report",
        "http://LocalHost/x",
        "https://127.0.0.1:65535/cr/report",
    ];
    for url in valid_urls {
        assert!(is_valid_crashpad_upload_url_override(url), "{url}");
    }

    let invalid_urls = [
        "",
        "http://example.com/cr/report",
        "http://127.0.0.1.example.com/x",
        "http://localhost.example.com/x",
        "http://127.0.0.1@example.com/x",
        "http://127.0.0.2/x",
        "HTTP://127.0.0.1/x",
        "https://clients2.google.com",
        "https://host?q=/x",
        "https://host#/x",
        "https://example.com:8443/upload?foo=1#frag",
        "https://example.com/cr/report#frag",
        "https://user:pass@clients2.google.com/cr/report",
        "http://127.0.0.1:0/cr/report",
        "http://127.0.0.1:+80/x",
        "https://host:/x",
        "http://127.0.0.1:99999/cr/report",
        "https://[2001:db8::1]/cr/report",
        "http://[::1]/cr/report",
        "http://localhost./x",
        "https://example.com./x",
        "https://.example.com/cr/report",
        "https://-example.com/cr/report",
        "https://example-/x",
        "https://example.com-/x",
        "https://example-.com/x",
        "https://sub.-example.com/x",
        "https://exa..mple.com/cr/report",
        "HTTPS://clients2.google.com/cr/report",
        "ftp://127.0.0.1/cr/report",
        "https://clients2.google.com/cr/report ",
        "https://clients2.google.com/cr/\nreport",
        "https://ex\u{e4}mple.com/cr/report",
    ];
    for url in invalid_urls {
        assert!(!is_valid_crashpad_upload_url_override(url), "{url}");
    }

    let prefix = "https://example.com/";
    let max_len_url = format!(
        "{prefix}{}",
        "a".repeat(MAX_CRASHPAD_UPLOAD_URL_CHARS - prefix.len())
    );
    assert_eq!(max_len_url.len(), MAX_CRASHPAD_UPLOAD_URL_CHARS);
    assert!(is_valid_crashpad_upload_url_override(&max_len_url));
    assert!(!is_valid_crashpad_upload_url_override(&format!(
        "{max_len_url}a"
    )));
}

#[test]
fn initialize_without_creating_does_not_create_directory() {
    let temp = TempDir::new();
    let logger = TestLogger::default();
    let platform = FakePlatform::new();
    let (real_euid, _) = real_ids();
    let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &FakeCrashpad);

    let db_path = temp.join("nonexistent_crash_db");
    assert!(!manager.initialize_crashpad_database_without_creating(&db_path));
    {
        let errors = logger.errors.borrow();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("does not exist"));
    }
    assert!(!to_path_buf(&db_path).exists());
    assert!(!is_initialized_crashpad_database(&FilePath::new()));
    assert!(!is_initialized_crashpad_database(&db_path));

    // An existing but uninitialized empty directory must also remain untouched.
    let empty_dir = temp.join("empty_dir");
    fs::create_dir_all(to_path_buf(&empty_dir)).unwrap();
    assert!(!is_initialized_crashpad_database(&empty_dir));
    let errors_before_empty_dir = logger.errors.borrow().len();
    assert!(!manager.initialize_crashpad_database_without_creating(&empty_dir));
    {
        let errors = logger.errors.borrow();
        assert_eq!(errors.len(), errors_before_empty_dir + 1);
        let last = errors.last().unwrap();
        let empty_dir_trusted =
            !(real_euid == 0 && !has_trusted_crashpad_database_ancestors(&empty_dir, real_euid));
        if empty_dir_trusted {
            assert!(last.contains("not initialized"), "{last}");
        } else {
            assert!(last.contains("untrusted"), "{last}");
        }
    }
    assert_eq!(fs::read_dir(to_path_buf(&empty_dir)).unwrap().count(), 0);

    assert!(FakeCrashpad.initialize(&db_path).is_some());
    assert!(is_initialized_crashpad_database(&db_path));
    assert!(is_initialized_crashpad_database(
        &db_path.as_ending_with_separator()
    ));

    let mut can_open_in_temp_dir = true;
    // When running as root with the temporary directory under world-writable
    // `/tmp`, the root ancestor check refuses to open the database.
    if real_euid == 0 && !has_trusted_crashpad_database_ancestors(&db_path, real_euid) {
        assert!(!manager.initialize_crashpad_database_without_creating(&db_path));
        can_open_in_temp_dir = false;
    }
    if can_open_in_temp_dir {
        assert!(manager.initialize_crashpad_database_without_creating(&db_path));
        // Read-only initialization allows logging cached reports, but the
        // database handle is dropped, so mutating methods fail safely.
        let errors_before_log = logger.errors.borrow().len();
        manager.log_completed_crashpad_reports();
        manager.log_pending_crashpad_reports();
        assert_eq!(logger.errors.borrow().len(), errors_before_log);
        assert!(!manager.enable_report_uploads());
        assert!(!manager.cleanup_completed_crashpad_reports());
        // A failed read-only initialization resets the state that was loaded.
        assert!(!manager.initialize_crashpad_database_without_creating(&empty_dir));
        let errors_after_failed_reinit = logger.errors.borrow().len();
        manager.log_completed_crashpad_reports();
        assert!(logger.errors.borrow().len() > errors_after_failed_reinit);
    }

    // A partially initialized database: a missing or non-directory required
    // subdirectory must be rejected.
    let partial_db = temp.join("partial_crash_db");
    assert!(FakeCrashpad.initialize(&partial_db).is_some());
    let attachments_path = partial_db.append(b"attachments");
    let attachments = to_path_buf(&attachments_path);
    let partial = to_path_buf(&partial_db);

    // A world-writable database root or subdirectory must be rejected.
    fs::set_permissions(&attachments, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(!is_initialized_crashpad_database(&partial_db));
    fs::set_permissions(&attachments, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(&partial, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(!is_initialized_crashpad_database(&partial_db));
    fs::set_permissions(&partial, fs::Permissions::from_mode(0o700)).unwrap();

    fs::remove_dir_all(&attachments).unwrap();
    assert!(!is_initialized_crashpad_database(&partial_db));
    assert!(!manager.initialize_crashpad_database_without_creating(&partial_db));
    fs::write(&attachments, "not a directory").unwrap();
    assert!(!is_initialized_crashpad_database(&partial_db));
    assert!(!manager.initialize_crashpad_database_without_creating(&partial_db));

    // A required subdirectory replaced with a symlink must be rejected.
    fs::remove_file(&attachments).unwrap();
    let external_dir = temp.join("external_attachments");
    fs::create_dir_all(to_path_buf(&external_dir)).unwrap();
    symlink(to_path_buf(&external_dir), &attachments).unwrap();
    assert!(!is_initialized_crashpad_database(&partial_db));
    assert!(!manager.initialize_crashpad_database_without_creating(&partial_db));

    // Symlink database paths, with or without trailing separators or `/.`, must
    // be rejected.
    let symlink_path = temp.join("db_symlink");
    symlink(to_path_buf(&db_path), to_path_buf(&symlink_path)).unwrap();
    assert!(!is_initialized_crashpad_database(&symlink_path));
    assert!(!manager.initialize_crashpad_database_without_creating(&symlink_path));
    let symlink_with_slash = symlink_path.as_ending_with_separator();
    assert!(!is_initialized_crashpad_database(&symlink_with_slash));
    assert!(!manager.initialize_crashpad_database_without_creating(&symlink_with_slash));
    let symlink_with_dot = symlink_path.append(b".");
    assert!(!is_initialized_crashpad_database(&symlink_with_dot));
    assert!(!manager.initialize_crashpad_database_without_creating(&symlink_with_dot));

    // The fake system calls stand in for the process's own: the switch to the
    // process's own IDs succeeds.
    let (euid, egid) = real_ids();
    let syscalls: Rc<dyn CredentialSyscalls> = FakeCredentials::new(euid, egid, Vec::new());
    assert!(ScopedEffectiveCredentials::switch_to(euid, egid, syscalls).is_some());
}

#[test]
fn trusted_crashpad_database_owner_and_mode() {
    struct OwnerAndModeCase {
        name: &'static str,
        uid: u32,
        gid: u32,
        mode: u32,
        expected: bool,
    }
    let cases = [
        OwnerAndModeCase {
            name: "RootOwnerOnly0700",
            uid: 0,
            gid: 0,
            mode: 0o700,
            expected: true,
        },
        OwnerAndModeCase {
            name: "RootWorldReadable0755",
            uid: 0,
            gid: 0,
            mode: 0o755,
            expected: true,
        },
        OwnerAndModeCase {
            name: "RootGroupWritable0770",
            uid: 0,
            gid: 0,
            mode: 0o770,
            expected: false,
        },
        OwnerAndModeCase {
            name: "RootWorldWritable0702",
            uid: 0,
            gid: 0,
            mode: 0o702,
            expected: false,
        },
        OwnerAndModeCase {
            name: "NonRootGidZero0700",
            uid: 501,
            gid: 0,
            mode: 0o700,
            expected: false,
        },
        OwnerAndModeCase {
            name: "NonRootOwnerOnly0700",
            uid: 501,
            gid: 20,
            mode: 0o700,
            expected: true,
        },
        OwnerAndModeCase {
            name: "NonRootGroupWritable0770",
            uid: 501,
            gid: 20,
            mode: 0o770,
            expected: true,
        },
        OwnerAndModeCase {
            name: "NonRootWorldWritable0702",
            uid: 501,
            gid: 20,
            mode: 0o702,
            expected: false,
        },
        OwnerAndModeCase {
            name: "NonRootAllWritable0777",
            uid: 501,
            gid: 20,
            mode: 0o777,
            expected: false,
        },
    ];
    for case in cases {
        assert_eq!(
            is_trusted_crashpad_database_owner_and_mode(case.uid, case.gid, case.mode),
            case.expected,
            "{}",
            case.name
        );
    }
}

#[test]
fn has_trusted_ancestors_of_database_path() {
    // The top-level path has only `/` as an ancestor. Use `/`'s owner so that the
    // positive check works both as root and in a user namespace.
    let root_uid = fs::symlink_metadata("/").unwrap().uid();
    assert!(has_trusted_crashpad_database_ancestors(
        &FilePath::from_utf8_unsafe("/nonexistent_crashpad_db"),
        root_uid
    ));
    // Parent traversal and empty paths are always rejected.
    assert!(!has_trusted_crashpad_database_ancestors(
        &FilePath::new(),
        0
    ));
    assert!(!has_trusted_crashpad_database_ancestors(
        &FilePath::from_utf8_unsafe("/var/lib/../tmp/crashpad"),
        0
    ));

    // Use the temporary directory as the root prefix, so that the subdirectory
    // checks run without `/tmp` (mode 1777) rejecting them first.
    let temp = TempDir::new();
    let prefix = temp.path();
    let (euid, _) = real_ids();
    fs::set_permissions(&temp.path, fs::Permissions::from_mode(0o700)).unwrap();
    let real_parent = prefix.append(b"real_parent");
    fs::create_dir_all(to_path_buf(&real_parent)).unwrap();
    fs::set_permissions(to_path_buf(&real_parent), fs::Permissions::from_mode(0o700)).unwrap();

    // Positive baseline: trusted non-symlink ancestors owned by the target UID.
    assert!(has_trusted_crashpad_database_ancestors_for_testing(
        &real_parent.append(b"crashpad"),
        euid,
        &prefix
    ));

    // A symlink ancestor is rejected whatever the target UID.
    let symlink_parent = prefix.append(b"symlink_parent");
    symlink(to_path_buf(&real_parent), to_path_buf(&symlink_parent)).unwrap();
    assert!(!has_trusted_crashpad_database_ancestors_for_testing(
        &symlink_parent.append(b"crashpad"),
        euid,
        &prefix
    ));

    // A non-root ancestor is rejected when the target UID is 0.
    if euid != 0 {
        assert!(!has_trusted_crashpad_database_ancestors_for_testing(
            &real_parent.append(b"crashpad"),
            0,
            &prefix
        ));
    }

    // A world-writable ancestor directory is always rejected.
    let world_writable = prefix.append(b"world_writable");
    fs::create_dir_all(to_path_buf(&world_writable)).unwrap();
    fs::set_permissions(
        to_path_buf(&world_writable),
        fs::Permissions::from_mode(0o777),
    )
    .unwrap();
    assert!(!has_trusted_crashpad_database_ancestors_for_testing(
        &world_writable.append(b"crashpad"),
        euid,
        &prefix
    ));
}

#[test]
fn is_single_threaded_checks_process_threads() {
    // The test runner may run this test alone on its thread. Start a thread that
    // stays alive while the count is read, as the IPC thread of the unit test
    // binary does.
    let (release, held) = mpsc::channel::<()>();
    let other = thread::spawn(move || {
        let _ = held.recv_timeout(Duration::from_secs(60));
    });
    let count = get_current_process_thread_count();
    assert!(count.is_some_and(|n| n >= 2), "{count:?}");
    assert!(!is_single_threaded_for_testing());
    let _ = release.send(());
    let _ = other.join();
}

#[test]
fn is_single_thread_count_matches_expected() {
    let cases = [
        ("Unavailable", None, false),
        ("ZeroThreads", Some(0), false),
        ("SingleThread", Some(1), true),
        ("MultiThread", Some(2), false),
    ];
    for (name, thread_count, expected) in cases {
        assert_eq!(
            is_single_thread_count_for_testing(thread_count),
            expected,
            "{name}"
        );
    }
}

#[test]
fn proc_task_link_count_converts() {
    let cases: [(&str, u64, Option<usize>); 5] = [
        ("ZeroLinks", 0, None),
        ("OneLink", 1, None),
        ("TwoLinksZeroThreads", 2, Some(0)),
        ("ThreeLinksOneThread", 3, Some(1)),
        ("FiveLinksThreeThreads", 5, Some(3)),
    ];
    for (name, link_count, expected) in cases {
        assert_eq!(
            thread_count_from_proc_task_link_count(link_count),
            expected,
            "{name}"
        );
    }
}

#[test]
fn prepare_database_for_inspection_binds_guard_on_posix() {
    let temp = TempDir::new();
    let logger = TestLogger::default();
    let existing_dir = temp.join("existing_dir");
    fs::create_dir_all(to_path_buf(&existing_dir)).unwrap();
    let (euid, _) = real_ids();

    let guard = prepare_database_for_inspection(
        &existing_dir,
        &logger,
        FakeCredentials::for_this_process(),
    );
    if euid == 0 && !has_trusted_crashpad_database_ancestors(&existing_dir, euid) {
        assert!(guard.is_none());
        return;
    }
    // The guard is bound to the credential cleanup, so it is not empty.
    assert!(guard.is_some());
}

/// The test of the credential switch with the fake that models XNU.
#[test]
fn rejects_non_root_uid_with_gid_zero() {
    let fake = FakeCredentials::new(0, 0, vec![0, 20]);
    let syscalls: Rc<dyn CredentialSyscalls> = fake.clone();
    assert!(ScopedEffectiveCredentials::switch_to(501, 0, syscalls).is_none());
    assert_eq!(fake.euid.get(), 0);
    assert_eq!(fake.egid.get(), 0);
    assert_eq!(*fake.groups.borrow(), vec![0, 20]);
}

#[test]
fn restores_xnu_egid_on_destruction() {
    let fake = FakeCredentials::new(0, 0, vec![20, 80]);
    {
        let syscalls: Rc<dyn CredentialSyscalls> = fake.clone();
        let creds = ScopedEffectiveCredentials::switch_to(501, 20, syscalls);
        assert!(creds.is_some());
        assert_eq!(fake.euid.get(), 501);
        assert_eq!(fake.egid.get(), 20);
        assert_eq!(*fake.groups.borrow(), vec![20]);
    }
    assert_eq!(fake.euid.get(), 0);
    assert_eq!(fake.egid.get(), 0);
    assert_eq!(*fake.groups.borrow(), vec![0, 80]);
}

#[test]
fn restores_non_zero_xnu_egid_when_orig_groups_empty() {
    let fake = FakeCredentials::new(0, 20, Vec::new());
    {
        let syscalls: Rc<dyn CredentialSyscalls> = fake.clone();
        let creds = ScopedEffectiveCredentials::switch_to(501, 50, syscalls);
        assert!(creds.is_some());
        assert_eq!(fake.euid.get(), 501);
        assert_eq!(fake.egid.get(), 50);
        assert_eq!(*fake.groups.borrow(), vec![50]);
    }
    assert_eq!(fake.euid.get(), 0);
    assert_eq!(fake.egid.get(), 20);
    assert_eq!(*fake.groups.borrow(), vec![20]);
}

#[test]
fn restores_xnu_egid_on_set_egid_failure() {
    let fake = FakeCredentials::new(0, 0, vec![20, 80]);
    fake.fail_next_set_egid.set(true);
    let syscalls: Rc<dyn CredentialSyscalls> = fake.clone();
    assert!(ScopedEffectiveCredentials::switch_to(501, 20, syscalls).is_none());
    assert_eq!(fake.euid.get(), 0);
    assert_eq!(fake.egid.get(), 0);
    assert_eq!(*fake.groups.borrow(), vec![0, 80]);
}

#[test]
fn restores_xnu_egid_on_set_euid_failure() {
    let fake = FakeCredentials::new(0, 0, vec![20, 80]);
    fake.fail_next_set_euid.set(true);
    let syscalls: Rc<dyn CredentialSyscalls> = fake.clone();
    assert!(ScopedEffectiveCredentials::switch_to(501, 20, syscalls).is_none());
    assert_eq!(fake.euid.get(), 0);
    assert_eq!(fake.egid.get(), 0);
    assert_eq!(*fake.groups.borrow(), vec![0, 80]);
}

#[test]
fn inspection_guard_remains_live_until_inspection_completes() {
    let temp = TempDir::new();
    let platform = FakePlatform::new();
    let library = FakeCrashpad;
    let empty_dir = temp.join("empty_dir");
    fs::create_dir_all(to_path_buf(&empty_dir)).unwrap();

    // A failed preparation must stop before the layout is checked.
    {
        let logger = TestLogger::default();
        let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &library);
        assert!(!manager.inspect_prepared_crashpad_database(&empty_dir, None));
        assert!(logger.errors.borrow().is_empty());
    }

    // On an uninitialized directory, the guard is still live when the layout
    // error is logged, and it is released when inspection returns.
    {
        let guard_released = Rc::new(Cell::new(false));
        let released_during_error = Rc::new(Cell::new(true));
        let logger = ObservingLogger {
            guard_released: guard_released.clone(),
            released_during_error: released_during_error.clone(),
        };
        let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &library);
        let released = guard_released.clone();
        let sentinel = ScopedClosureRunner::new(Box::new(move || released.set(true)));
        assert!(!manager.inspect_prepared_crashpad_database(&empty_dir, Some(sentinel)));
        assert!(!released_during_error.get());
        assert!(guard_released.get());
    }

    // On an initialized database, the manager drops the guard before returning
    // and drops the database handle after the reports are loaded.
    {
        let db_path = temp.join("valid_db");
        assert!(library.initialize(&db_path).is_some());
        let logger = TestLogger::default();
        let mut manager = CrashpadDatabaseManager::new(&logger, &platform, &library);
        let guard_released = Rc::new(Cell::new(false));
        let released = guard_released.clone();
        let sentinel = ScopedClosureRunner::new(Box::new(move || released.set(true)));
        assert!(manager.inspect_prepared_crashpad_database(&db_path, Some(sentinel)));
        assert!(guard_released.get());
        assert!(!manager.enable_report_uploads());
    }
}
