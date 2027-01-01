// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webrtc_logging/browser/log_cleanup.h` and `.cc`.
//!
//! Only the POSIX branch of the C++ is ported. Each log directory is opened
//! with `O_DIRECTORY | O_NOFOLLOW`, and its entries are listed, checked and
//! deleted through that open directory (`/proc/self/fd/<fd>`), as the C++ does
//! with `fdopendir`, `fstatat` and `unlinkat`. The log list is read and written
//! with [`TextLogList`].

use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use chromium_base::time::{Time, TimeDelta};
use components_send_tab_to_self_s1::text_log_list::{LogListReadResult, TextLogList};

/// `webrtc_logging::kTimeToKeepLogs`: logs older than five days are deleted.
pub const TIME_TO_KEEP_LOGS: TimeDelta = TimeDelta::from_days(5);

/// `O_NOFOLLOW` of Linux. Its value depends on the architecture: 0100000 on
/// arm, aarch64, powerpc and powerpc64, and 0400000 elsewhere.
#[cfg(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
))]
const O_NOFOLLOW: i32 = 0o100000;
#[cfg(not(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
)))]
const O_NOFOLLOW: i32 = 0o400000;

/// `O_DIRECTORY` of Linux. Its value depends on the architecture: 0040000 on
/// arm, aarch64, powerpc and powerpc64, and 0200000 elsewhere.
#[cfg(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
))]
const O_DIRECTORY: i32 = 0o040000;
#[cfg(not(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
)))]
const O_DIRECTORY: i32 = 0o200000;

/// `base::Time::Now()`.
fn now() -> Time {
    crate::wall_clock_now()
}

/// `base::StringToDouble` on bytes. The whole input must be one decimal number
/// with an optional sign and exponent. Leading whitespace is refused, and so is
/// a value that saturates to infinity.
fn string_to_double(text: &[u8]) -> Option<f64> {
    let first = *text.first()?;
    if matches!(first, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        return None;
    }
    let normalized = normalize_decimal(text)?;
    let value: f64 = normalized.parse().ok()?;
    if value.is_infinite() {
        return None;
    }
    Some(value)
}

/// Checks that `text` is a decimal number and returns it in a form that Rust
/// parses. Returns `None` if the whole input is not a number.
fn normalize_decimal(text: &[u8]) -> Option<String> {
    let mut i = 0;
    let mut out = String::new();
    if let Some(&sign @ (b'+' | b'-')) = text.first() {
        if sign == b'-' {
            out.push('-');
        }
        i = 1;
    }
    let int_start = i;
    while i < text.len() && text[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = &text[int_start..i];
    let mut frac_digits: &[u8] = &[];
    if i < text.len() && text[i] == b'.' {
        i += 1;
        let frac_start = i;
        while i < text.len() && text[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = &text[frac_start..i];
    }
    if int_digits.is_empty() && frac_digits.is_empty() {
        return None;
    }
    out.push_str(if int_digits.is_empty() {
        "0"
    } else {
        std::str::from_utf8(int_digits).ok()?
    });
    out.push('.');
    out.push_str(if frac_digits.is_empty() {
        "0"
    } else {
        std::str::from_utf8(frac_digits).ok()?
    });
    if i < text.len() && matches!(text[i], b'e' | b'E') {
        i += 1;
        out.push('e');
        if let Some(&sign @ (b'+' | b'-')) = text.get(i) {
            out.push(char::from(sign));
            i += 1;
        }
        let exp_start = i;
        while i < text.len() && text[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_start {
            return None;
        }
        out.push_str(std::str::from_utf8(&text[exp_start..i]).ok()?);
    }
    if i != text.len() {
        return None;
    }
    Some(out)
}

/// `base::Time::FromSecondsSinceUnixEpoch`.
fn time_from_seconds_since_unix_epoch(seconds: f64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_secs_f64(seconds)
}

/// Position of the first `needle` at or after `from`.
fn find_byte(haystack: &[u8], needle: u8, from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .iter()
        .position(|&byte| byte == needle)
        .map(|offset| offset + from)
}

/// Tokenizes a line of the log index. Returns the capture time and the
/// optional upload time, or `None` if the line is not valid. The line has the
/// form `<upload time>,<report id>,<local id>,<capture time>`, where the upload
/// time and the two ids may be empty.
fn read_line_from_index(line: &[u8]) -> Option<(Time, Option<Time>)> {
    // Parse the upload time. It may be empty.
    let mut token_start = 0;
    let mut token_end = find_byte(line, b',', 0)?;
    let has_upload_time = token_end > token_start;
    let upload_time_double = if has_upload_time {
        Some(string_to_double(&line[token_start..token_end])?)
    } else {
        None
    };

    // Skip the report id. It may be empty.
    token_start = token_end + 1;
    if token_start >= line.len() {
        return None;
    }
    token_end = find_byte(line, b',', token_start)?;

    // Skip the local id. It may be empty.
    token_start = token_end + 1;
    if token_start >= line.len() {
        return None;
    }
    token_end = find_byte(line, b',', token_start)?;

    // Parse the capture time. It may not be empty.
    token_start = token_end + 1;
    if token_start >= line.len() {
        return None;
    }
    let capture_time_double = string_to_double(&line[token_start..])?;

    Some((
        time_from_seconds_since_unix_epoch(capture_time_double),
        upload_time_double.map(time_from_seconds_since_unix_epoch),
    ))
}

/// Removes the entries of obsolete logs from the log index and returns the
/// index that remains. Only valid lines that are not obsolete are copied, each
/// followed by a newline.
///
/// * If `delete_begin_time` is `Time::MAX`, the older entries are removed, and
///   the newer ones are kept. The age limit is [`TIME_TO_KEEP_LOGS`].
/// * Otherwise the logs are deleted from `delete_begin_time` until the present
///   moment: a line is kept only if its newer timestamp is before
///   `delete_begin_time`.
fn remove_obsolete_entries_from_log_index(
    log_index: &[u8],
    delete_begin_time: Time,
    now: Time,
) -> Vec<u8> {
    let mut new_log_index = Vec::new();
    let mut pos = 0;
    while pos < log_index.len() {
        // Move to the beginning of the next non-empty line.
        match log_index[pos..].iter().position(|&byte| byte != b'\n') {
            Some(offset) => pos += offset,
            None => break,
        }

        let line_end = find_byte(log_index, b'\n', pos).unwrap_or(log_index.len());
        let line = &log_index[pos..line_end];

        if let Some((capture_time, upload_time)) = read_line_from_index(line) {
            let line_retained = if delete_begin_time == Time::MAX {
                let older_timestamp = match upload_time {
                    Some(upload) => capture_time.min(upload),
                    None => capture_time,
                };
                let file_age = now - older_timestamp;
                file_age <= TIME_TO_KEEP_LOGS
            } else {
                let newer_timestamp = match upload_time {
                    Some(upload) => capture_time.max(upload),
                    None => capture_time,
                };
                newer_timestamp < delete_begin_time
            };

            if line_retained {
                new_log_index.extend_from_slice(line);
                new_log_index.push(b'\n');
            }
        }

        pos = line_end + 1;
    }
    new_log_index
}

/// Whether a log file is deleted. It is deleted if it is older than
/// [`TIME_TO_KEEP_LOGS`], or if it was modified after `delete_begin_time`
/// (unless that is `Time::MAX`).
fn should_delete_log_file(last_modified: Time, now: Time, delete_begin_time: Time) -> bool {
    let file_age = now - last_modified;
    file_age > TIME_TO_KEEP_LOGS
        || (delete_begin_time != Time::MAX && last_modified > delete_begin_time)
}

/// Removes the local id of a deleted log file from the log list. The id is the
/// file name without its final extension. A name that is not ASCII has no id,
/// and nothing is removed, as `FilePath::MaybeAsASCII` gives an empty string.
fn remove_local_id_from_log_list(log_file_name: &[u8], log_list: &mut Vec<u8>) {
    let id = match log_file_name.iter().rposition(|&byte| byte == b'.') {
        Some(dot) if dot > 0 => &log_file_name[..dot],
        _ => log_file_name,
    };
    if id.is_empty() || !id.is_ascii() {
        return;
    }
    if let Some(id_pos) = log_list.windows(id.len()).position(|window| window == id) {
        log_list.drain(id_pos..id_pos + id.len());
    }
}

/// Deletes the old log files of one directory, and the recent ones if
/// `delete_begin_time` is not `Time::MAX`, and updates its log list.
fn delete_old_and_recent_in_directory(log_dir: &Path, delete_begin_time: Time) {
    // A symbolic link is never followed, and a missing directory is skipped.
    let Ok(dir) = OpenOptions::new()
        .read(true)
        .custom_flags(O_DIRECTORY | O_NOFOLLOW)
        .open(log_dir)
    else {
        return;
    };

    let now = now();

    let log_list_path = TextLogList::get_webrtc_log_list_file_for_directory(log_dir);
    let mut log_list = Vec::new();
    let update_log_list = match TextLogList::read_log_list_file(&log_list_path, &mut log_list) {
        LogListReadResult::Read | LogListReadResult::NonRegularReplaceable => true,
        LogListReadResult::NotFound | LogListReadResult::Error => false,
    };

    // The entries are reached through the open directory, not through its path.
    let dir_path = PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()));
    let Ok(entries) = fs::read_dir(&dir_path) else {
        // The log list is left untouched. It is retried on the next cleanup.
        return;
    };

    let log_list_name: &[u8] = log_list_path
        .file_name()
        .map(OsStr::as_bytes)
        .unwrap_or_default();

    // Collect the entries to delete first, so that the directory is not
    // changed while it is listed.
    let mut files_to_delete: Vec<OsString> = Vec::new();
    for entry in entries.map_while(Result::ok) {
        let name = entry.file_name();
        if name.as_bytes() == log_list_name {
            continue;
        }
        // Only regular files are deleted. Symbolic links, FIFOs and sockets
        // are skipped, as the metadata is read without following links.
        let Ok(metadata) = fs::symlink_metadata(dir_path.join(&name)) else {
            continue;
        };
        if !metadata.file_type().is_file() {
            continue;
        }
        let last_modified = Time::from_time_t(metadata.mtime());
        if should_delete_log_file(last_modified, now, delete_begin_time) {
            files_to_delete.push(name);
        }
    }

    for name in &files_to_delete {
        // A file that is already gone is not an error. Other failures are
        // ignored too, as the C++ only logs them.
        let _ = fs::remove_file(dir_path.join(name));
        remove_local_id_from_log_list(name.as_bytes(), &mut log_list);
    }

    if update_log_list {
        let new_log_list =
            remove_obsolete_entries_from_log_index(&log_list, delete_begin_time, now);
        // A failed write is ignored, as the C++ only logs it.
        let _ = TextLogList::write_log_list_file(&log_list_path, &new_log_list);
    }
}

/// `webrtc_logging::DeleteOldWebRtcLogFiles`: deletes the log files older than
/// [`TIME_TO_KEEP_LOGS`] in all directories of `log_dirs`, and updates their
/// log lists. Must be called where blocking is allowed.
pub fn delete_old_web_rtc_log_files(log_dirs: &[PathBuf]) {
    delete_old_and_recent_web_rtc_log_files(log_dirs, Time::MAX);
}

/// `webrtc_logging::DeleteOldAndRecentWebRtcLogFiles`: deletes the log files
/// older than [`TIME_TO_KEEP_LOGS`], and those modified after
/// `delete_begin_time`, in all directories of `log_dirs`. It also updates their
/// log lists. If `delete_begin_time` is `Time::MAX`, no recent log is deleted,
/// and the function equals [`delete_old_web_rtc_log_files`]. Must be called
/// where blocking is allowed.
pub fn delete_old_and_recent_web_rtc_log_files(log_dirs: &[PathBuf], delete_begin_time: Time) {
    for log_dir in log_dirs {
        delete_old_and_recent_in_directory(log_dir, delete_begin_time);
    }
}
