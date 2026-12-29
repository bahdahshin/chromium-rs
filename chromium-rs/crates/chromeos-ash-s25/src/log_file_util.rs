// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/logging/log_file_util.{h,cc}`.
//!
//! The file operations use `std::fs` and `std::os::unix`, which are the
//! calls that the C++ makes on Linux and ChromeOS. The file path functions of
//! `base::FilePath` are ported as the private helpers of this file, on the
//! bytes of the path, since a path is not always UTF-8.
//!
//! The creation time of a file is its change time (`st_ctime`), as
//! `base::File::Info::creation_time` is on Linux.
//!
//! Log messages (`PLOG`, `DPLOG`) are not sent anywhere in this port, so the
//! reasons of the failures are not reported.

use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use chromeos_ash_s11::default_clock::DefaultClock;
use chromium_base::time::{Clock, Time, TimeDelta};

/// `kChronosHomeDir`: the directory where the logs cannot be symlinks.
const CHRONOS_HOME_DIR: &[u8] = b"/home/chronos/user/";

/// `kCommonDoubleExtensionSuffixes` of `file_path.cc`.
const COMMON_DOUBLE_EXTENSION_SUFFIXES: [&[u8]; 9] = [
    b"bz", b"bz2", b"gz", b"lz", b"lzma", b"lzo", b"xz", b"z", b"zst",
];

/// `kCommonDoubleExtensions` of `file_path.cc`.
const COMMON_DOUBLE_EXTENSIONS: [&[u8]; 1] = [b"user.js"];

fn path_bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
}

fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes))
}

/// `FilePath::IsEmptyOrSpecialCase`: true for "", "." and "..".
fn is_empty_or_special_case(path: &[u8]) -> bool {
    path.is_empty() || path == b"." || path == b".."
}

/// `FilePath::BaseName()`: the part after the last separator, without the
/// trailing separators. Returns the byte range of the base name.
fn base_name_range(path: &[u8]) -> std::ops::Range<usize> {
    if !path.is_empty() && path.iter().all(|&b| b == b'/') {
        // The root is its own base name.
        return 0..path.len();
    }
    let mut end = path.len();
    while end > 1 && path[end - 1] == b'/' {
        end -= 1;
    }
    let start = path[..end]
        .iter()
        .rposition(|&b| b == b'/')
        .map_or(0, |slash| slash + 1);
    start..end
}

/// `FinalExtensionSeparatorPosition`, on a base name.
fn final_extension_separator_position(path: &[u8]) -> Option<usize> {
    if path == b"." || path == b".." {
        return None;
    }
    path.iter().rposition(|&b| b == b'.')
}

/// `ExtensionSeparatorPosition`, on a base name. It also reads the common
/// double extensions, such as `.tar.gz`.
fn extension_separator_position(path: &[u8]) -> Option<usize> {
    let last_dot = final_extension_separator_position(path)?;
    // No extension, or the extension is the whole file name.
    if last_dot == 0 {
        return Some(0);
    }

    let penultimate_dot = path[..last_dot].iter().rposition(|&b| b == b'.');
    let last_separator = path[..last_dot].iter().rposition(|&b| b == b'/');
    let Some(penultimate_dot) = penultimate_dot else {
        return Some(last_dot);
    };
    if last_separator.is_some_and(|separator| penultimate_dot < separator) {
        return Some(last_dot);
    }

    for double_extension in COMMON_DOUBLE_EXTENSIONS {
        if path[penultimate_dot + 1..].eq_ignore_ascii_case(double_extension) {
            return Some(penultimate_dot);
        }
    }

    let extension = &path[last_dot + 1..];
    for suffix in COMMON_DOUBLE_EXTENSION_SUFFIXES {
        if extension.eq_ignore_ascii_case(suffix) {
            let distance = last_dot - penultimate_dot;
            if distance <= 5 && distance > 1 {
                return Some(penultimate_dot);
            }
        }
    }

    Some(last_dot)
}

/// `FilePath::Extension()`: the extension of the base name, with its dot, or
/// empty.
fn extension_of(path: &[u8]) -> &[u8] {
    let base = &path[base_name_range(path)];
    match extension_separator_position(base) {
        None => &[],
        Some(dot) => &base[dot..],
    }
}

/// `FilePath::RemoveExtension()`.
fn remove_extension(path: &[u8]) -> Vec<u8> {
    if extension_of(path).is_empty() {
        return path.to_vec();
    }
    let range = base_name_range(path);
    match extension_separator_position(&path[range.clone()]) {
        None => path.to_vec(),
        Some(dot) => path[..range.start + dot].to_vec(),
    }
}

/// `FilePath::ReplaceExtension()`.
fn replace_extension(path: &[u8], extension: &[u8]) -> Vec<u8> {
    let range = base_name_range(path);
    if is_empty_or_special_case(&path[range]) {
        return Vec::new();
    }
    let no_extension = remove_extension(path);
    // A new extension that is empty or a dot only removes the extension.
    if extension.is_empty() || extension == b"." {
        return no_extension;
    }
    let mut result = no_extension;
    if extension[0] != b'.' {
        result.push(b'.');
    }
    result.extend_from_slice(extension);
    result
}

/// `FilePath::InsertBeforeExtension()`, for a non-empty suffix.
fn insert_before_extension(path: &[u8], suffix: &[u8]) -> Vec<u8> {
    if suffix.is_empty() {
        return path.to_vec();
    }
    let range = base_name_range(path);
    if is_empty_or_special_case(&path[range]) {
        return Vec::new();
    }
    let mut result = remove_extension(path);
    result.extend_from_slice(suffix);
    result.extend_from_slice(extension_of(path));
    result
}

/// The calendar date and time of a UTC timestamp, as `Time::UTCExplode`
/// gives them, without the microseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Exploded {
    year: i64,
    month: i64,
    day_of_month: i64,
    hour: i64,
    minute: i64,
    second: i64,
}

/// Explodes the whole seconds since the Unix epoch, in UTC. The calendar
/// computation is the proleptic Gregorian one.
fn utc_explode(seconds: i64) -> Exploded {
    let days = seconds.div_euclid(86_400);
    let rem = seconds.rem_euclid(86_400);

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day_of_month = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    Exploded {
        year,
        month,
        day_of_month,
        hour: rem / 3_600,
        minute: (rem % 3_600) / 60,
        second: rem % 60,
    }
}

/// The creation time of a file: its change time, with microseconds.
fn creation_time_of(metadata: &fs::Metadata) -> Time {
    let micros = metadata
        .ctime()
        .saturating_mul(1_000_000)
        .saturating_add(metadata.ctime_nsec() / 1_000);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `RotateLogFile`: renames the log file at `target_path` to a name with the
/// timestamp of its creation, so that a new log file can be started. Returns
/// `true` when there was nothing to rotate, or when the rename worked.
///
/// # Panics
///
/// Panics when `target_path` is empty, as `DCHECK(!target_path.empty())`
/// does in a debug build.
pub fn rotate_log_file(target_path: &Path) -> bool {
    debug_assert!(!target_path.as_os_str().is_empty());

    // If the old log file doesn't exist, do nothing.
    if !target_path.exists() {
        return true;
    }

    // Retrieve the creation time of the old log file. Opening a file that
    // exists is not a failure of the file system, so the open error is the
    // failure of the rotation.
    let info = match fs::File::open(target_path).and_then(|file| file.metadata()) {
        Ok(metadata) => metadata,
        // On failure, keep using the same file.
        Err(_) => return false,
    };

    // Generate the rotated log path name from the creation time.
    // (eg. "/home/chrome/user/log/chrome_220102-030405")
    let mut timestamp = creation_time_of(&info);
    let mut rotated_path = generate_timestamped_name(target_path, timestamp);

    // Rare case: if the target path already exists, generate the alternative
    // by incrementing the timestamp. This may happen when Chrome restarts
    // multiple times in a second.
    while rotated_path.exists() {
        timestamp = timestamp + TimeDelta::from_secs(1);
        rotated_path = generate_timestamped_name(target_path, timestamp);
    }

    // Rename the old log file: `target_path` => `rotated_path`.
    // The rename is not a move between file systems, since the logic depends
    // on the change time of the file, which a move between file systems
    // changes.
    fs::rename(target_path, &rotated_path).is_ok()
}

/// `SetUpSymlinkIfNeeded`, with the time of the new log as a parameter.
fn set_up_symlink_at(symlink_path: &Path, new_log: bool, now: Time) -> PathBuf {
    debug_assert!(!symlink_path.as_os_str().is_empty());

    // For backward compatibility, set up a .../chrome symlink to
    // .../chrome.LATEST as needed. This code needs to run only after the
    // migration (i.e. the addition of chrome.LATEST).
    if extension_of(path_bytes(symlink_path)) == b".LATEST" {
        let extensionless_path = path_from_bytes(replace_extension(path_bytes(symlink_path), b""));
        let existing_target = fs::read_link(&extensionless_path);
        let extensionless_symlink_exists = existing_target.is_ok();
        let target_path = existing_target.unwrap_or_default();
        if target_path != symlink_path {
            // No link, or wrong link. Clean up. After cleaning up, create the
            // symlink. Failures are only logged in the C++.
            if extensionless_symlink_exists {
                let _ = fs::remove_file(&extensionless_path);
            }
            let _ = std::os::unix::fs::symlink(symlink_path, &extensionless_path);
        }
    }

    // If not starting a new log, then just log through the existing symlink,
    // but if the symlink doesn't exist, create it.
    //
    // If starting a new log, then rename the old symlink as
    // symlink_path.PREVIOUS and make a new symlink to a fresh log file.
    let existing_target = fs::read_link(symlink_path);
    let symlink_exists = existing_target.is_ok();
    if let Ok(target_path) = &existing_target {
        if !new_log {
            return target_path.clone();
        }
    }

    // Remove any extension before time-stamping.
    let stem = path_from_bytes(remove_extension(path_bytes(symlink_path)));
    let target_path = generate_timestamped_name(&stem, now);

    if symlink_exists {
        let previous_symlink_path =
            path_from_bytes(replace_extension(path_bytes(symlink_path), b".PREVIOUS"));
        // Rename symlink to .PREVIOUS. This replaces an existing symlink, as
        // the rename(2) syscall does. A failure is only logged in the C++.
        let _ = fs::rename(symlink_path, &previous_symlink_path);
    }

    // If all went well, the symlink no longer exists. Recreate it.
    let relative_target_path = path_from_bytes(
        path_bytes(&target_path)[base_name_range(path_bytes(&target_path))].to_vec(),
    );
    // A failure is only logged in the C++.
    let _ = std::os::unix::fs::symlink(&relative_target_path, symlink_path);
    target_path
}

/// `SetUpSymlinkIfNeeded`: sets up the `.LATEST` symlink of a log, and returns
/// the path of the log file to write to.
pub fn set_up_symlink_if_needed(symlink_path: &Path, new_log: bool) -> PathBuf {
    set_up_symlink_at(symlink_path, new_log, DefaultClock.now())
}

/// `RemoveSymlinkAndLog`: removes the symlink `link_path`, and the log file
/// `target_path` when it is not the link. Failures are only logged in the C++.
pub fn remove_symlink_and_log(link_path: &Path, target_path: &Path) {
    let _ = fs::remove_file(link_path);
    if path_bytes(target_path) != path_bytes(link_path) {
        let _ = fs::remove_file(target_path);
    }
}

/// `SetUpLogFile`: the path of the log file to write to. On a file system
/// without symlinks, the log is rotated instead.
pub fn set_up_log_file(target_path: &Path, new_log: bool) -> PathBuf {
    let supports_symlinks =
        !(target_path.is_absolute() && path_bytes(target_path).starts_with(CHRONOS_HOME_DIR));

    if supports_symlinks {
        // As for now, the original log rotation logic is kept on the file
        // system which supports symlinks.
        return set_up_symlink_if_needed(target_path, new_log);
    }

    // The file system has no symlinks, so the rotation logic without symlinks
    // is used. Without a new log, the same log file is kept.
    if !new_log {
        return target_path.to_path_buf();
    }

    // For backward compatibility, ignore a ".LATEST" extension the way
    // `set_up_symlink_if_needed` does.
    let bare_path = if extension_of(path_bytes(target_path)) == b".LATEST" {
        path_from_bytes(replace_extension(path_bytes(target_path), b""))
    } else {
        target_path.to_path_buf()
    };

    // Try to rotate the log. A failure is only logged in the C++, and the same
    // log file is kept.
    let _ = rotate_log_file(&bare_path);
    bare_path
}

/// `GenerateTimestampedName`: inserts `_YYMMDD-HHMMSS` in UTC before the
/// extension of `base_path`.
pub fn generate_timestamped_name(base_path: &Path, timestamp: Time) -> PathBuf {
    let exploded = utc_explode(timestamp.to_time_t());
    let suffix = format!(
        "_{:02}{:02}{:02}-{:02}{:02}{:02}",
        exploded.year % 100,
        exploded.month,
        exploded.day_of_month,
        exploded.hour,
        exploded.minute,
        exploded.second
    );
    path_from_bytes(insert_before_extension(
        path_bytes(base_path),
        suffix.as_bytes(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A temporary directory, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "log_file_util_test_{}_{}_{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed),
                nanos
            ));
            let _ = fs::create_dir_all(&path);
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn creation_time(path: &Path) -> Time {
        let metadata = fs::File::open(path).and_then(|file| file.metadata());
        creation_time_of(&metadata.unwrap_or_else(|_| panic!("no file at {path:?}")))
    }

    fn is_match_timestamped(name: &str, prefix: &str, suffix: &str) -> bool {
        // Matches `^<prefix>_\d+-\d+<suffix>$`.
        let Some(rest) = name.strip_prefix(prefix) else {
            return false;
        };
        let Some(rest) = rest.strip_prefix("_") else {
            return false;
        };
        let Some(rest) = rest.strip_suffix(suffix) else {
            return false;
        };
        let Some((date, time)) = rest.split_once('-') else {
            return false;
        };
        !date.is_empty()
            && !time.is_empty()
            && date.bytes().all(|b| b.is_ascii_digit())
            && time.bytes().all(|b| b.is_ascii_digit())
    }

    #[test]
    fn timestamped_name() {
        let path = PathBuf::from("xy.zzy");
        let timestamped = generate_timestamped_name(&path, DefaultClock.now());
        let name = timestamped.to_string_lossy().into_owned();
        assert!(is_match_timestamped(&name, "xy", ".zzy"), "{name}");
    }

    #[test]
    fn timestamped_name_is_in_utc() {
        // 2022-01-02 03:04:05 UTC.
        let timestamp = Time::UNIX_EPOCH + TimeDelta::from_secs(1_641_092_645);
        let name = generate_timestamped_name(Path::new("chrome.LATEST"), timestamp);
        assert_eq!(name, PathBuf::from("chrome_220102-030405.LATEST"));
        let epoch = generate_timestamped_name(Path::new("chrome-test-log"), Time::UNIX_EPOCH);
        assert_eq!(epoch, PathBuf::from("chrome-test-log_700101-000000"));
    }

    #[test]
    fn set_up_symlink() {
        let temp_dir = TempDir::new();
        let temp_dir_path = temp_dir.path();
        let bare_symlink_path = temp_dir_path.join("chrome-test-log");
        let latest_symlink_path = temp_dir_path.join("chrome-test-log.LATEST");
        let previous_symlink_path = temp_dir_path.join("chrome-test-log.PREVIOUS");

        // Start from a legacy situation, where "chrome-test-log" is a symlink
        // pointing to the latest log, which has a time-stamped name from a
        // while ago.
        let old_target_path = generate_timestamped_name(&bare_symlink_path, Time::UNIX_EPOCH);
        std::os::unix::fs::symlink(&old_target_path, &bare_symlink_path)
            .expect("the symlink is created");

        // Call the testee with the new symlink path, as if starting a new
        // session.
        set_up_symlink_if_needed(&latest_symlink_path, true);

        // We now expect:
        //
        // chrome-test-log --> chrome-test-log.LATEST
        // chrome-test-log.LATEST --> <new time-stamped path>
        // no chrome-test-log.PREVIOUS on the legacy transition.
        let target = fs::read_link(&bare_symlink_path).expect("a link");
        assert_eq!(target, latest_symlink_path);

        let latest_target = fs::read_link(&latest_symlink_path).expect("a link");
        assert_ne!(latest_target, old_target_path);
        let latest_name = latest_target.to_string_lossy().into_owned();
        assert!(
            is_match_timestamped(&latest_name, "chrome-test-log", ""),
            "{latest_name}"
        );

        // Simulate one more session cycle.
        set_up_symlink_if_needed(&latest_symlink_path, true);

        // The .PREVIOUS link points to the previous target of .LATEST.
        let previous = fs::read_link(&previous_symlink_path).expect("a link");
        assert_eq!(previous, latest_target);
        let latest_target = fs::read_link(&latest_symlink_path).expect("a link");
        let latest_name = latest_target.to_string_lossy().into_owned();
        assert!(
            is_match_timestamped(&latest_name, "chrome-test-log", ""),
            "{latest_name}"
        );
    }

    #[test]
    fn set_up_symlink_without_new_log_keeps_the_target() {
        let temp_dir = TempDir::new();
        let latest = temp_dir.path().join("chrome.LATEST");
        let first = set_up_symlink_if_needed(&latest, true);
        let again = set_up_symlink_if_needed(&latest, false);
        assert_eq!(
            again,
            first.file_name().map(PathBuf::from).unwrap_or_default()
        );
    }

    #[test]
    fn rotate_log_files() {
        let log1_content = b"log#1\n";
        let temp_dir = TempDir::new();
        let log_path_latest = temp_dir.path().join("chrome-test-log");

        // Prepare the latest log file.
        fs::write(&log_path_latest, log1_content).expect("the file is written");
        let creation = creation_time(&log_path_latest);

        // Generate the log file path which is rotated to.
        let expected_rotated_path = generate_timestamped_name(&log_path_latest, creation);

        // Check the condition before rotation.
        assert!(log_path_latest.exists());
        assert!(!expected_rotated_path.exists());

        // Simulate the rotation.
        assert!(rotate_log_file(&log_path_latest));

        // Check the conditions after rotation: the log file and the rotated
        // log file.
        assert!(!log_path_latest.exists());
        assert!(expected_rotated_path.exists());
        let buffer = fs::read(&expected_rotated_path).expect("the file is read");
        assert_eq!(buffer, log1_content);
    }

    #[test]
    fn rotate_log_files_no_file() {
        let temp_dir = TempDir::new();
        let log_path_latest = temp_dir.path().join("chrome-test-log");

        // Nothing is in the directory before the rotation.
        assert!(!log_path_latest.exists());
        let entries = fs::read_dir(temp_dir.path())
            .map(Iterator::count)
            .unwrap_or(0);
        assert_eq!(entries, 0);

        // Simulate the rotation.
        assert!(rotate_log_file(&log_path_latest));

        // Nothing happens: the directory is still empty.
        assert!(!log_path_latest.exists());
        let entries = fs::read_dir(temp_dir.path())
            .map(Iterator::count)
            .unwrap_or(0);
        assert_eq!(entries, 0);
    }

    #[test]
    fn rotate_log_files_existing() {
        let latest_log_content = b"log#1\n";
        let old_log_content = b"log#2\n";
        let temp_dir = TempDir::new();
        let log_path_latest = temp_dir.path().join("chrome-test-log");

        // Prepare the latest log file.
        fs::write(&log_path_latest, latest_log_content).expect("the file is written");
        let creation = creation_time(&log_path_latest);

        let exist_log_path = generate_timestamped_name(&log_path_latest, creation);
        fs::write(&exist_log_path, old_log_content).expect("the file is written");

        let rotated_log_path =
            generate_timestamped_name(&log_path_latest, creation + TimeDelta::from_secs(1));

        // The latest log file exists, and the first candidate does already
        // exist, but the second candidate does not.
        assert!(log_path_latest.exists());
        assert!(exist_log_path.exists());
        assert!(!rotated_log_path.exists());

        // Simulate one more session cycle.
        assert!(rotate_log_file(&log_path_latest));

        // The log file is renamed to the second candidate.
        assert!(!log_path_latest.exists());
        assert!(exist_log_path.exists());
        assert!(rotated_log_path.exists());

        // The first candidate is kept.
        assert_eq!(fs::read(&exist_log_path).expect("read"), old_log_content);
        // The second candidate is the previous latest log.
        assert_eq!(
            fs::read(&rotated_log_path).expect("read"),
            latest_log_content
        );
    }

    #[test]
    fn remove_symlink_and_log_removes_both() {
        let temp_dir = TempDir::new();
        let link = temp_dir.path().join("chrome");
        let target = temp_dir.path().join("chrome_220102-030405");
        fs::write(&target, b"log").expect("the file is written");
        std::os::unix::fs::symlink(&target, &link).expect("the symlink is created");

        remove_symlink_and_log(&link, &target);

        assert!(fs::symlink_metadata(&link).is_err());
        assert!(!target.exists());
    }

    #[test]
    fn helpers_follow_base_file_path() {
        assert_eq!(extension_of(b"xy.zzy"), b".zzy");
        assert_eq!(extension_of(b"chrome"), b"");
        assert_eq!(extension_of(b"dir.d/chrome"), b"");
        assert_eq!(extension_of(b"foo.tar.gz"), b".tar.gz");
        assert_eq!(extension_of(b"foo.user.js"), b".user.js");
        assert_eq!(extension_of(b".bashrc"), b".bashrc");
        assert_eq!(remove_extension(b"foo.tar.gz"), b"foo");
        assert_eq!(replace_extension(b"chrome.LATEST", b""), b"chrome");
        assert_eq!(
            replace_extension(b"chrome.LATEST", b".PREVIOUS"),
            b"chrome.PREVIOUS"
        );
        assert_eq!(
            replace_extension(b"chrome", b"PREVIOUS"),
            b"chrome.PREVIOUS"
        );
        assert_eq!(insert_before_extension(b"xy.zzy", b"_1"), b"xy_1.zzy");
        assert_eq!(insert_before_extension(b"xy", b"_1"), b"xy_1");
        assert_eq!(base_name_range(b"/a/b/"), 3..4);
        assert_eq!(base_name_range(b"/"), 0..1);
    }
}
