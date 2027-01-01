// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webrtc_logging/browser/log_cleanup_unittest.cc`.
//!
//! The C++ fixtures start a browser task environment. The functions ported
//! here do not post tasks, so the fixtures do not need one.

use std::fs::{self, File, FileTimes, OpenOptions};
use std::os::unix::fs::{symlink, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};
use components_send_tab_to_self_s1::text_log_list::{
    LogListReadResult, TextLogList, MAX_LOG_LIST_FILE_SIZE_BYTES,
};

use crate::log_cleanup::{
    delete_old_and_recent_web_rtc_log_files, delete_old_web_rtc_log_files, TIME_TO_KEEP_LOGS,
};

const O_NONBLOCK: i32 = 0o4000;

/// A directory that is removed when the value is dropped. It stands in for
/// `base::ScopedTempDir`.
struct ScopedTempDir(PathBuf);

impl ScopedTempDir {
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "webrtc_log_cleanup_test_{}_{}",
            std::process::id(),
            unique
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary directory");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `base::Time::Now()`.
fn now() -> Time {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(since_epoch.as_micros()).unwrap_or(0))
}

/// Converts a `base::Time` to a `SystemTime`.
fn to_system_time(time: Time) -> SystemTime {
    let micros = u64::try_from((time - Time::UNIX_EPOCH).in_micros()).expect("time after epoch");
    UNIX_EPOCH + Duration::from_micros(micros)
}

/// `base::FilePath`-style seconds since the Unix epoch of a `base::Time`.
fn seconds_since_unix_epoch(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_secs_f64()
}

/// `base::TouchFile`: sets the access and modification times.
fn touch_file(path: &Path, time: Time) {
    let file = OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open file to touch");
    let system_time = to_system_time(time);
    file.set_times(
        FileTimes::new()
            .set_accessed(system_time)
            .set_modified(system_time),
    )
    .expect("set file times");
}

/// `base::CreateTemporaryFileInDir`: creates a new empty file in `dir`.
fn create_temporary_file_in_dir(dir: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    loop {
        let name = format!(
            "tmp_{}_{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = dir.join(name);
        if OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .is_ok()
        {
            return path;
        }
    }
}

/// `base::PathExists`, which follows symbolic links.
fn path_exists(path: &Path) -> bool {
    path.exists()
}

/// `base::IsLink`.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

/// The log list path of a directory.
fn log_list_path_of(dir: &Path) -> PathBuf {
    TextLogList::get_webrtc_log_list_file_for_directory(dir)
}

/// Creates a FIFO with `mkfifo`, which the standard library does not offer.
fn make_fifo(path: &Path) {
    let status = Command::new("mkfifo")
        .arg("-m")
        .arg("600")
        .arg(path)
        .status()
        .expect("run mkfifo");
    assert!(status.success(), "mkfifo failed");
}

/// Fixture of `WebRtcLogCleanupTest`.
struct WebRtcLogCleanupFixture {
    dir: ScopedTempDir,
}

impl WebRtcLogCleanupFixture {
    fn new() -> Self {
        assert!(TIME_TO_KEEP_LOGS > TimeDelta::from_days(2));

        // Three files: one modified now, one a day younger than the keep
        // limit, and one a day older than the limit. The first two are kept and
        // the last one is deleted when old logs are deleted.
        let dir = ScopedTempDir::new();
        let _first = create_temporary_file_in_dir(dir.path());
        let second = create_temporary_file_in_dir(dir.path());
        let time_expect_to_keep = now() - TIME_TO_KEEP_LOGS + TimeDelta::from_days(1);
        touch_file(&second, time_expect_to_keep);
        let third = create_temporary_file_in_dir(dir.path());
        let time_expect_to_delete = now() - TIME_TO_KEEP_LOGS - TimeDelta::from_days(1);
        touch_file(&third, time_expect_to_delete);
        Self { dir }
    }

    fn verify_files(&self, expected_files: usize) {
        let mut file_counter = 0;
        for entry in fs::read_dir(self.dir.path())
            .expect("read directory")
            .filter_map(Result::ok)
        {
            let metadata = entry.metadata().expect("file metadata");
            if !metadata.is_file() {
                continue;
            }
            let modified = Time::from_time_t(std::os::unix::fs::MetadataExt::mtime(&metadata));
            assert!(now() - modified < TIME_TO_KEEP_LOGS);
            file_counter += 1;
        }
        assert_eq!(expected_files, file_counter);
    }
}

#[test]
fn delete_old_web_rtc_log_files_test() {
    let fixture = WebRtcLogCleanupFixture::new();
    delete_old_web_rtc_log_files(&[fixture.dir.path().to_path_buf()]);
    fixture.verify_files(2);
}

#[test]
fn delete_old_and_recent_web_rtc_log_files_test() {
    let fixture = WebRtcLogCleanupFixture::new();
    let delete_begin_time = now() - TimeDelta::from_days(1);
    delete_old_and_recent_web_rtc_log_files(&[fixture.dir.path().to_path_buf()], delete_begin_time);
    fixture.verify_files(1);
}

/// Fixture for the cleanup of entries from the index, whose log files have
/// already been deleted.
struct WebRtcTextLogIndexCleanupFixture {
    dir: ScopedTempDir,
    log_list_path: PathBuf,
}

impl WebRtcTextLogIndexCleanupFixture {
    fn new() -> Self {
        let dir = ScopedTempDir::new();
        let log_list_path = log_list_path_of(dir.path());
        Self { dir, log_list_path }
    }

    /// Creates the log list with `contents`. Call it only once per test.
    fn create_log_list_file_with_contents(&self, contents: &str) {
        assert!(!path_exists(&self.log_list_path));
        fs::write(&self.log_list_path, contents).expect("write log list");
        assert!(path_exists(&self.log_list_path));
    }

    fn dirs(&self) -> Vec<PathBuf> {
        vec![self.dir.path().to_path_buf()]
    }

    fn expect_contents(&self, expected_contents: &str) {
        assert!(path_exists(&self.log_list_path));
        let contents = fs::read(&self.log_list_path).expect("read log list");
        // The file may hold lines without a final newline, though the code
        // never writes them. The expected contents get one when they need it.
        let mut expected = expected_contents.as_bytes().to_vec();
        if expected.last().is_some_and(|&byte| byte != b'\n') {
            expected.push(b'\n');
        }
        assert_eq!(contents, expected);
    }
}

fn delete_begin_150() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs_f64(150.0)
}

#[test]
fn older_lines_not_deleted() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let contents = "100.1,report_id_1,local_id_1,101.1\n\
                    100.2,report_id_2,local_id_2,101.2\n\
                    100.3,report_id_3,local_id_3,101.3";
    fixture.create_log_list_file_with_contents(contents);

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents(contents);
}

#[test]
fn lines_in_deletion_time_range_deleted() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let contents = "160.1,report_id_1,local_id_1,161.1\n\
                    100.2,report_id_2,local_id_2,101.2\n\
                    160.3,report_id_3,local_id_3,161.3";
    fixture.create_log_list_file_with_contents(contents);

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("100.2,report_id_2,local_id_2,101.2\n");
}

#[test]
fn expired_lines_deleted() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let now = now();

    let expired_capture_timestamp_line = format!(
        "{},report_id_3,local_id_3,101.3\n",
        seconds_since_unix_epoch(now - TimeDelta::from_hours(1))
    );

    let not_expired_line = format!(
        "{},report_id_2,local_id_2,{}\n",
        seconds_since_unix_epoch(now - TimeDelta::from_hours(2)),
        seconds_since_unix_epoch(now - TimeDelta::from_hours(3))
    );

    // Only happens if the clock is changed in between.
    let expired_upload_timestamp_line = format!(
        "100.1,report_id_1,local_id_1,{}\n",
        seconds_since_unix_epoch(now - TimeDelta::from_hours(4))
    );

    let contents = format!(
        "{expired_capture_timestamp_line}{not_expired_line}{expired_upload_timestamp_line}"
    );
    fixture.create_log_list_file_with_contents(&contents);

    delete_old_web_rtc_log_files(&fixture.dirs());

    fixture.expect_contents(&not_expired_line);
}

#[test]
fn all_lines_deleted_sanity() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let contents = "160.1,report_id_1,local_id_1,161.1\n\
                    160.2,report_id_2,local_id_2,161.2\n\
                    160.3,report_id_3,local_id_3,161.3";
    fixture.create_log_list_file_with_contents(contents);

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn empty_lines_removed() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let contents = "100.1,report_id_1,local_id_1,101.1\n\
                    \n\n\
                    100.2,report_id_2,local_id_2,101.2\n\
                    \n\
                    100.3,report_id_3,local_id_3,101.3\n\
                    \n\n\n\n\n\n\n";
    fixture.create_log_list_file_with_contents(contents);

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents(
        "100.1,report_id_1,local_id_1,101.1\n\
         100.2,report_id_2,local_id_2,101.2\n\
         100.3,report_id_3,local_id_3,101.3\n",
    );
}

#[test]
fn sanity_empty_file() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn sanity_file_with_one_empty_line() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

// SingleLineSanity and CanRemoveAllLines together show that the following
// tests can use a single line without passing by mistake.
#[test]
fn single_line_sanity() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let contents = "100.1,report_id_1,local_id_1,101.1\n";
    fixture.create_log_list_file_with_contents(contents);

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents(contents);
}

#[test]
fn can_remove_all_lines() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("200.1,report_id_1,local_id_1,201.1\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn lines_without_upload_date_considered_valid() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let contents = ",report_id_1,local_id_1,101.1\n";
    fixture.create_log_list_file_with_contents(contents);

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents(contents);
}

#[test]
fn lines_without_report_id_considered_valid() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let contents = "100.1,,local_id_1,101.1\n";
    fixture.create_log_list_file_with_contents(contents);

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents(contents);
}

#[test]
fn lines_without_local_id_considered_valid() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let contents = "100.1,report_id_1,,101.1\n";
    fixture.create_log_list_file_with_contents(contents);

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents(contents);
}

#[test]
fn lines_without_capture_date_considered_invalid() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("100.1,report_id_1,local_id_1,\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn can_be_considered_obsolete_due_to_capture_date() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents(",report_id_1,local_id_1,161.1\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn can_be_considered_obsolete_due_to_upload_date() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("160.1,report_id_1,local_id_1,101.1\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn lines_with_too_few_tokens_considered_invalid() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("100.1,report_id_1,local_id_1\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn lines_with_too_many_tokens_considered_invalid_empty_version() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("100.1,report_id_1,local_id_1,101.1,\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn lines_with_too_many_tokens_considered_invalid_non_empty_version() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("100.1,report_id_1,local_id_1,101.1,102\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn lines_with_unparsable_upload_date_considered_invalid() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("100.1.2,report_id_1,local_id_1,101.1\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn lines_with_unparsable_capture_date_considered_invalid() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("100.1,report_id_1,local_id_1,101.1.2\n");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    fixture.expect_contents("");
}

#[test]
fn leaves_oversized_log_list_untouched() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let oversized_contents =
        "a".repeat(usize::try_from(MAX_LOG_LIST_FILE_SIZE_BYTES + 1).expect("size fits in usize"));
    fixture.create_log_list_file_with_contents(&oversized_contents);
    let log_file = fixture.dir.path().join("123.gz");
    fs::write(&log_file, "log").expect("write log file");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    assert!(!path_exists(&log_file));
    let actual_contents = fs::read(&fixture.log_list_path).expect("read log list");
    assert_eq!(oversized_contents.len(), actual_contents.len());
    assert_eq!(oversized_contents.as_bytes(), actual_contents.as_slice());
}

#[test]
fn deleting_log_file_clears_its_local_id() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fixture.create_log_list_file_with_contents("100.2,report_id_2,local_id_2,101.2\n");
    let log_file = fixture.dir.path().join("local_id_2.gz");
    fs::write(&log_file, "log").expect("write log file");

    // The file, modified now, is in the deletion range. The index line, with
    // timestamps 100.2 and 101.2, is not, so it stays with its id cleared.
    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    assert!(!path_exists(&log_file));
    fixture.expect_contents("100.2,report_id_2,,101.2\n");
}

#[test]
fn leaves_unreadable_log_list_untouched() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let contents = "200.1,report_id_1,local_id_1,201.1\n";
    fixture.create_log_list_file_with_contents(contents);
    fs::set_permissions(&fixture.log_list_path, fs::Permissions::from_mode(0o000))
        .expect("chmod log list");
    // chmod 000 does not block reads for root, so the check is skipped then.
    if File::open(&fixture.log_list_path).is_ok() {
        eprintln!("skipped: chmod 000 does not block reads when running as root");
        return;
    }
    let log_file = fixture.dir.path().join("123.gz");
    fs::write(&log_file, "log").expect("write log file");

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    assert!(!path_exists(&log_file));
    fs::set_permissions(&fixture.log_list_path, fs::Permissions::from_mode(0o600))
        .expect("chmod log list");
    fixture.expect_contents(contents);
}

#[test]
fn replaces_fifo_at_log_list_path_without_hanging() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    make_fifo(&fixture.log_list_path);

    delete_old_web_rtc_log_files(&fixture.dirs());

    let metadata = fs::symlink_metadata(&fixture.log_list_path).expect("lstat log list");
    assert!(metadata.is_file());
    fixture.expect_contents("");

    // Also with a writer held open on the FIFO, where a non-blocking read
    // would fail with EAGAIN without the FIFO check.
    fs::remove_file(&fixture.log_list_path).expect("remove log list");
    make_fifo(&fixture.log_list_path);
    let _writer = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_NONBLOCK)
        .open(&fixture.log_list_path)
        .expect("open FIFO writer");

    delete_old_web_rtc_log_files(&fixture.dirs());

    let metadata = fs::symlink_metadata(&fixture.log_list_path).expect("lstat log list");
    assert!(metadata.is_file());
    fixture.expect_contents("");
}

#[test]
fn ignores_directory_at_log_list_path() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    fs::create_dir(&fixture.log_list_path).expect("create directory");

    let mut contents = Vec::new();
    assert_eq!(
        LogListReadResult::Error,
        TextLogList::read_log_list_file(&fixture.log_list_path, &mut contents)
    );

    delete_old_web_rtc_log_files(&fixture.dirs());

    assert!(fixture.log_list_path.is_dir());
}

#[test]
fn does_not_follow_symlink_entry_inside_log_directory() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let victim_dir = ScopedTempDir::new();
    let old_external_file = victim_dir.path().join("old_external_file");
    fs::write(&old_external_file, "important external data").expect("write external file");
    let old_time = now() - TIME_TO_KEEP_LOGS - TimeDelta::from_days(2);
    touch_file(&old_external_file, old_time);

    let old_regular_file = fixture.dir.path().join("old_log.gz");
    fs::write(&old_regular_file, "old log data").expect("write old log");
    touch_file(&old_regular_file, old_time);

    let symlink_entry = fixture.dir.path().join("symlink_log.gz");
    symlink(&old_external_file, &symlink_entry).expect("create symlink");

    // A recent delete_begin_time puts the new symlink's own timestamp in the
    // deletion window. It survives only because it is not a regular file.
    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), now() - TimeDelta::from_hours(1));

    assert!(!path_exists(&old_regular_file));
    assert!(path_exists(&old_external_file));
    // The symlink entry itself is skipped, not deleted.
    assert!(is_link(&symlink_entry));
}

#[test]
fn does_not_follow_symlink_for_log_list() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let victim_dir = ScopedTempDir::new();
    let victim_file = victim_dir.path().join("victim_file");
    let victim_contents = "100.1,report_id_1,local_id_1,101.1\n\
                           200.1,report_id_2,local_id_2,201.1\n";
    fs::write(&victim_file, victim_contents).expect("write victim file");
    symlink(&victim_file, &fixture.log_list_path).expect("create symlink");
    assert!(is_link(&fixture.log_list_path));

    delete_old_and_recent_web_rtc_log_files(&fixture.dirs(), delete_begin_150());

    assert!(!is_link(&fixture.log_list_path));
    fixture.expect_contents("");

    let actual_victim_contents = fs::read_to_string(&victim_file).expect("read victim file");
    assert_eq!(victim_contents, actual_victim_contents);
}

#[test]
fn does_not_follow_dangling_symlink_for_log_list() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let victim_dir = ScopedTempDir::new();
    let victim_file = victim_dir.path().join("nonexistent_victim");
    symlink(&victim_file, &fixture.log_list_path).expect("create symlink");
    assert!(is_link(&fixture.log_list_path));

    delete_old_web_rtc_log_files(&fixture.dirs());

    assert!(!is_link(&fixture.log_list_path));
    assert!(!path_exists(&victim_file));
    fixture.expect_contents("");
}

#[test]
fn does_not_follow_directory_symlink() {
    let fixture = WebRtcTextLogIndexCleanupFixture::new();
    let victim_dir = ScopedTempDir::new();
    let old_victim_file = victim_dir.path().join("old_file");
    fs::write(&old_victim_file, "important data").expect("write victim file");
    let old_time = now() - TIME_TO_KEEP_LOGS - TimeDelta::from_days(2);
    touch_file(&old_victim_file, old_time);

    let symlink_log_dir = fixture.dir.path().join("symlink_dir");
    symlink(victim_dir.path(), &symlink_log_dir).expect("create directory symlink");
    assert!(is_link(&symlink_log_dir));

    delete_old_web_rtc_log_files(&[symlink_log_dir]);

    assert!(path_exists(&old_victim_file));
}
