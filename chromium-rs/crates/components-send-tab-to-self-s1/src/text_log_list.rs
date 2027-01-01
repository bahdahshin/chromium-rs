// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webrtc_logging/browser/text_log_list.h` and `.cc`.
//!
//! Only the Linux and ChromeOS side is ported: the file is opened with
//! `O_NOFOLLOW | O_NONBLOCK`, as the POSIX branch of the C++ does.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// `webrtc_logging::kMaxLogListFileSizeBytes`. Generous upper bound for the log
/// list file size.
pub const MAX_LOG_LIST_FILE_SIZE_BYTES: u64 = 1_000_000;

const WEBRTC_EXTENSION_API_LOG_DIRECTORY: &str = "WebRTC Logs";
const WEBRTC_WEB_API_LOG_DIRECTORY: &str = "WebRTC Web API Logs";
const WEBRTC_LOG_LIST_FILENAME: &str = "Log List";

/// `webrtc_logging::ApiType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiType {
    Extension,
    Web,
}

/// `webrtc_logging::LogListReadResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogListReadResult {
    /// Existing regular file was read into `contents`.
    Read,
    /// File does not exist (and is not a symlink).
    NotFound,
    /// Path is a symlink (possibly dangling) or another replaceable non-regular
    /// file such as a FIFO. `contents` is left empty so the caller can
    /// overwrite it atomically.
    NonRegularReplaceable,
    /// Parent directory is a symlink, path is a directory, or an existing
    /// regular file could not be opened or read, or it exceeded
    /// `MAX_LOG_LIST_FILE_SIZE_BYTES`. The caller should leave the file
    /// untouched.
    Error,
}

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

/// `O_NONBLOCK` of Linux on the architectures this port targets. It is not
/// compared with a system header in this tree.
const O_NONBLOCK: i32 = 0o4000;

/// `webrtc_logging::TextLogList`: static helpers for the WebRTC text log list.
pub struct TextLogList;

/// `base::IsLink`: whether the path is a symbolic link, possibly dangling.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

impl TextLogList {
    /// Gets the directory for the log files of one API type in a browser
    /// context's directory.
    pub fn get_webrtc_log_directory_for_browser_context_path(
        browser_context_path: &Path,
        api_type: ApiType,
    ) -> PathBuf {
        debug_assert!(!browser_context_path.as_os_str().is_empty());
        browser_context_path.join(match api_type {
            ApiType::Web => WEBRTC_WEB_API_LOG_DIRECTORY,
            ApiType::Extension => WEBRTC_EXTENSION_API_LOG_DIRECTORY,
        })
    }

    /// Gets the log directories of all API types in a browser context's
    /// directory.
    pub fn get_webrtc_log_directories_for_browser_context_path(
        browser_context_path: &Path,
    ) -> Vec<PathBuf> {
        debug_assert!(!browser_context_path.as_os_str().is_empty());
        vec![
            browser_context_path.join(WEBRTC_EXTENSION_API_LOG_DIRECTORY),
            browser_context_path.join(WEBRTC_WEB_API_LOG_DIRECTORY),
        ]
    }

    /// Gets the path of the log list file in a directory.
    pub fn get_webrtc_log_list_file_for_directory(dir: &Path) -> PathBuf {
        debug_assert!(!dir.as_os_str().is_empty());
        dir.join(WEBRTC_LOG_LIST_FILENAME)
    }

    /// Reads `log_list_path` into `contents` without following symlinks and
    /// without blocking on FIFOs.
    pub fn read_log_list_file(log_list_path: &Path, contents: &mut Vec<u8>) -> LogListReadResult {
        contents.clear();
        if log_list_path.as_os_str().is_empty() || log_list_path.parent().is_some_and(is_link) {
            return LogListReadResult::Error;
        }
        // Best-effort, racy pre-check. O_NOFOLLOW below is the real guard.
        if is_link(log_list_path) {
            return LogListReadResult::NonRegularReplaceable;
        }

        // `base::File` cannot open with O_NONBLOCK, which keeps a FIFO from
        // blocking open() until a writer appears.
        use std::os::unix::fs::OpenOptionsExt;
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW | O_NONBLOCK)
            .open(log_list_path)
        {
            Ok(file) => file,
            Err(error) => {
                if is_link(log_list_path) {
                    return LogListReadResult::NonRegularReplaceable;
                }
                return if error.kind() == io::ErrorKind::NotFound {
                    LogListReadResult::NotFound
                } else {
                    LogListReadResult::Error
                };
            }
        };

        let Ok(metadata) = file.metadata() else {
            return LogListReadResult::Error;
        };
        use std::os::unix::fs::FileTypeExt;
        if metadata.file_type().is_fifo() {
            return LogListReadResult::NonRegularReplaceable;
        }
        if !metadata.is_file() {
            return LogListReadResult::Error;
        }

        // Read at most one byte more than the limit, to see whether the file is
        // too large.
        let mut limited = file.take(MAX_LOG_LIST_FILE_SIZE_BYTES + 1);
        if limited.read_to_end(contents).is_err()
            || contents.len() as u64 > MAX_LOG_LIST_FILE_SIZE_BYTES
        {
            contents.clear();
            return LogListReadResult::Error;
        }
        LogListReadResult::Read
    }

    /// Atomically writes `contents` to `log_list_path` after verifying that its
    /// parent directory is not a symbolic link.
    ///
    /// The data goes to a new file with mode 0600 in the same directory, which
    /// is synced and then renamed over the log list file.
    pub fn write_log_list_file(log_list_path: &Path, contents: &[u8]) -> bool {
        if log_list_path.as_os_str().is_empty() || log_list_path.parent().is_some_and(is_link) {
            return false;
        }
        write_file_atomically(log_list_path, contents).is_ok()
    }
}

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Writes the data to a new temporary file next to `path`, then renames it over
/// `path`. The temporary file is removed if a step fails.
fn write_file_atomically(path: &Path, contents: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    let mut temp_path = None;
    let mut file = None;
    for _ in 0..100 {
        let mut name = file_name.to_os_string();
        name.push(format!(
            ".tmp{}_{}",
            std::process::id(),
            TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let candidate = path.with_file_name(name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&candidate)
        {
            Ok(opened) => {
                temp_path = Some(candidate);
                file = Some(opened);
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    let (Some(temp_path), Some(mut file)) = (temp_path, file) else {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "no free temporary name",
        ));
    };

    let result = write_and_sync(&mut file, contents).and_then(|()| {
        drop(file);
        fs::rename(&temp_path, path)
    });
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

fn write_and_sync(file: &mut File, contents: &[u8]) -> io::Result<()> {
    file.write_all(contents)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_webrtc_log_directory_for_browser_context_path() {
        let browser_context_path = Path::new("/tmp/browser_context");
        assert_eq!(
            TextLogList::get_webrtc_log_directory_for_browser_context_path(
                browser_context_path,
                ApiType::Web
            ),
            browser_context_path.join("WebRTC Web API Logs")
        );
        assert_eq!(
            TextLogList::get_webrtc_log_directory_for_browser_context_path(
                browser_context_path,
                ApiType::Extension
            ),
            browser_context_path.join("WebRTC Logs")
        );
    }

    #[test]
    fn get_webrtc_log_directories_for_browser_context_path() {
        let browser_context_path = Path::new("/tmp/browser_context");
        let log_dirs =
            TextLogList::get_webrtc_log_directories_for_browser_context_path(browser_context_path);
        assert_eq!(log_dirs.len(), 2);
        assert!(log_dirs.contains(&browser_context_path.join("WebRTC Logs")));
        assert!(log_dirs.contains(&browser_context_path.join("WebRTC Web API Logs")));
    }

    #[test]
    fn get_webrtc_log_list_file_for_directory() {
        let log_dir = Path::new("/tmp/browser_context/WebRTC Logs");
        assert_eq!(
            TextLogList::get_webrtc_log_list_file_for_directory(log_dir),
            log_dir.join("Log List")
        );
    }

    /// Makes a new empty directory under the system temporary directory.
    fn unique_temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("{name}_{}_{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("create the temporary directory");
        dir
    }

    /// `ReadLogListFileHandlesFifoWithOpenWriterAndDirectory`. The FIFO is made
    /// by the `mkfifo` program, since the standard library has no function for
    /// it.
    #[test]
    fn read_log_list_file_handles_fifo_with_open_writer_and_directory() {
        use std::os::unix::fs::OpenOptionsExt;

        let dir = unique_temp_dir("text_log_list_fifo_test");
        let log_list_path = TextLogList::get_webrtc_log_list_file_for_directory(&dir);

        // A FIFO with a writer held open must return NonRegularReplaceable
        // rather than failing with EAGAIN.
        let status = std::process::Command::new("mkfifo")
            .arg(&log_list_path)
            .status()
            .expect("run mkfifo");
        assert!(status.success());
        let writer = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(O_NONBLOCK)
            .open(&log_list_path)
            .expect("open the FIFO for writing");
        let mut contents = Vec::new();
        assert_eq!(
            TextLogList::read_log_list_file(&log_list_path, &mut contents),
            LogListReadResult::NonRegularReplaceable
        );
        assert!(contents.is_empty());
        drop(writer);

        // A directory at Log List must return Error.
        fs::remove_file(&log_list_path).expect("remove the FIFO");
        fs::create_dir(&log_list_path).expect("create a directory at the log list path");
        assert_eq!(
            TextLogList::read_log_list_file(&log_list_path, &mut contents),
            LogListReadResult::Error
        );
        assert!(contents.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
