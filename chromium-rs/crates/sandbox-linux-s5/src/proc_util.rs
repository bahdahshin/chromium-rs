// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/services/proc_util.{h,cc}`.
//!
//! The C++ code opens `self/fd/` with `openat` relative to a directory file
//! descriptor. Safe std has no `openat`, so the same directory is reached
//! through `/proc/self/fd/<proc_fd>`, which the kernel resolves to the
//! directory that the descriptor holds. The file descriptor table is read
//! through `std::fs::read_dir`.
//!
//! `read_dir` opens a directory descriptor of its own while it lists the
//! table. That descriptor is the one that the C++ calls `proc_self_fd`. It is
//! skipped here by its link target, which is the fd table directory of this
//! process.
//!
//! Where the C++ PCHECKs or CHECKs a system call, the port panics at the same
//! point, and documents it with `# Panics`.

use std::fs::{self, File};
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// The prefix of the paths of the stale links that the C++ skips.
const STALE_PREFIX: &str = "/google/cog/";

/// `ProcUtil`: functions that look at the file descriptors of the process
/// through `/proc`. The C++ class cannot be constructed.
pub struct ProcUtil;

/// The directory of the file descriptor table of this process, as a link
/// target. This is what a directory descriptor on it reads as.
fn fd_table_directory() -> PathBuf {
    PathBuf::from(format!("/proc/{}/fd", std::process::id()))
}

/// The path of the `self/fd/` directory, reached through `proc_fd`.
fn self_fd_directory_path(proc_fd: RawFd) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{proc_fd}/self/fd"))
}

/// Opens the directory of the list of the file descriptors of this process
/// through `proc_fd`. The C++ PCHECKs the result.
///
/// # Panics
///
/// Panics when the directory cannot be listed.
fn list_self_fd_directory(proc_fd: RawFd) -> fs::ReadDir {
    match fs::read_dir(self_fd_directory_path(proc_fd)) {
        Ok(entries) => entries,
        Err(error) => panic!("PCHECK: cannot open self/fd/ through fd {proc_fd}: {error}"),
    }
}

/// Whether the entry is the directory descriptor that `read_dir` holds. The C++
/// code skips `proc_self_fd` by its number. Here the descriptor is found by its
/// link target.
fn is_fd_table_handle(path: &Path) -> bool {
    match fs::read_link(path) {
        Ok(target) => target == fd_table_directory(),
        Err(_) => false,
    }
}

/// The number of a file descriptor, from the name of its entry. The C++ CHECKs
/// that the name is a number.
///
/// # Panics
///
/// Panics when the name is not a number.
fn fd_number(name: &std::ffi::OsStr) -> i32 {
    match name.to_str().and_then(|text| text.parse::<i32>().ok()) {
        Some(number) => number,
        None => panic!("CHECK failed: {name:?} is not a file descriptor number"),
    }
}

/// Opens the `/proc/` directory. The C++ opens it with `O_DIRECTORY`, and the
/// port checks that the opened file is a directory.
///
/// # Panics
///
/// Panics when the directory cannot be opened.
fn open_proc_directory() -> File {
    match File::open("/proc/") {
        Ok(file) => {
            let is_dir = file.metadata().map(|metadata| metadata.is_dir());
            if matches!(is_dir, Ok(true)) {
                file
            } else {
                panic!("PCHECK: /proc/ is not a directory")
            }
        }
        Err(error) => panic!("PCHECK: cannot open /proc/: {error}"),
    }
}

impl ProcUtil {
    /// `ProcUtil::CountOpenFds`: the number of file descriptors that the
    /// process has open, except `proc_fd`, which is a descriptor of `/proc/`.
    ///
    /// # Panics
    ///
    /// Panics when the descriptor table cannot be read (`PCHECK`), or when an
    /// entry of the table is not a number (`CHECK`). A negative `proc_fd` is
    /// checked only in debug builds (`DCHECK`).
    pub fn count_open_fds(proc_fd: RawFd) -> i32 {
        debug_assert!(proc_fd >= 0, "DCHECK_LE(0, proc_fd) failed");
        let mut count = 0;
        for entry in list_self_fd_directory(proc_fd) {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => panic!("PCHECK: cannot read the fd table: {error}"),
            };
            let fd_num = fd_number(&entry.file_name());
            if fd_num == proc_fd || is_fd_table_handle(&entry.path()) {
                continue;
            }
            count += 1;
        }
        count
    }

    /// `ProcUtil::HasOpenDirectory(int proc_fd)`: whether the process has an
    /// open directory, which is a capability for system calls such as
    /// `openat`. The file descriptor `proc_fd` is not looked at. It is a
    /// descriptor of `/proc/` that the caller keeps.
    ///
    /// Entries that are stale links of the `/google/cog/` path are skipped, as
    /// the C++ does.
    ///
    /// # Panics
    ///
    /// Panics when `proc_fd` is negative, or when the descriptor table cannot
    /// be read, or when an entry cannot be examined for another reason.
    #[must_use]
    pub fn has_open_directory_with_fd(proc_fd: RawFd) -> bool {
        assert!(proc_fd >= 0, "CHECK_LE(0, proc_fd) failed");
        for entry in list_self_fd_directory(proc_fd) {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => panic!("PCHECK: cannot read the fd table: {error}"),
            };
            let fd_num = fd_number(&entry.file_name());
            if fd_num == proc_fd || is_fd_table_handle(&entry.path()) {
                continue;
            }
            let path = entry.path();
            let metadata = match fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    // A stale symlink is skipped if it points into /google/cog/.
                    let is_link = entry.file_type().is_ok_and(|t| t.is_symlink());
                    if error.kind() == io::ErrorKind::StaleNetworkFileHandle && is_link {
                        if let Ok(target) = fs::read_link(&path) {
                            if target
                                .as_os_str()
                                .as_bytes()
                                .starts_with(STALE_PREFIX.as_bytes())
                            {
                                continue;
                            }
                        }
                    }
                    panic!("PCHECK: cannot stat a file descriptor: {error}");
                }
            };
            if metadata.is_dir() {
                return true;
            }
        }
        // No open unmanaged directories found.
        false
    }

    /// `ProcUtil::HasOpenDirectory()`: as [`Self::has_open_directory_with_fd`],
    /// with a descriptor of `/proc/` that this function opens and closes.
    ///
    /// # Panics
    ///
    /// Panics when `/proc/` cannot be opened, as the C++ CHECK does.
    #[must_use]
    pub fn has_open_directory() -> bool {
        let proc_fd = open_proc_directory();
        Self::has_open_directory_with_fd(proc_fd.as_raw_fd())
    }

    /// `ProcUtil::OpenProc`: opens `/proc/`.
    ///
    /// # Panics
    ///
    /// Panics when `/proc/` cannot be opened, as the C++ PCHECK does.
    pub fn open_proc() -> File {
        open_proc_directory()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The tests count file descriptors of the process, so they run one at a
    /// time. Another test that opens a file would change the count.
    static FD_TESTS: Mutex<()> = Mutex::new(());

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        FD_TESTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn count_open_fds() {
        let _guard = lock();
        let proc_fd = File::open("/proc/").unwrap_or_else(|e| panic!("{e}"));
        let fd_count = ProcUtil::count_open_fds(proc_fd.as_raw_fd());
        let fd = File::open("/dev/null").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(fd_count + 1, ProcUtil::count_open_fds(proc_fd.as_raw_fd()));
        drop(fd);
        assert_eq!(fd_count, ProcUtil::count_open_fds(proc_fd.as_raw_fd()));
    }

    #[test]
    fn has_open_directory() {
        let _guard = lock();
        // No open directory should exist at startup.
        assert!(!ProcUtil::has_open_directory());
        {
            // Have a "/proc" file descriptor around.
            let _proc_fd = File::open("/proc/").unwrap_or_else(|e| panic!("{e}"));
            assert!(ProcUtil::has_open_directory());
        }
        assert!(!ProcUtil::has_open_directory());
    }

    #[test]
    fn has_open_directory_with_fd() {
        let _guard = lock();
        let proc_fd = File::open("/proc/").unwrap_or_else(|e| panic!("{e}"));
        let fd = proc_fd.as_raw_fd();

        // Don't pass |proc_fd|, an open directory (proc_fd) should be detected.
        assert!(ProcUtil::has_open_directory());
        // Pass |proc_fd| and no open directory should be detected.
        assert!(!ProcUtil::has_open_directory_with_fd(fd));

        {
            // Have a directory file descriptor around.
            let _open_directory = File::open("/proc/self/").unwrap_or_else(|e| panic!("{e}"));
            assert!(ProcUtil::has_open_directory_with_fd(fd));
        }

        // The "/proc/self/" file descriptor is closed now, |proc_fd| is the
        // only directory file descriptor open.
        assert!(!ProcUtil::has_open_directory_with_fd(fd));
    }

    #[test]
    fn open_proc_gives_a_directory() {
        let _guard = lock();
        let proc_dir = ProcUtil::open_proc();
        assert!(proc_dir.metadata().is_ok_and(|m| m.is_dir()));
    }
}
