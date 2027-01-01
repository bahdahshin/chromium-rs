// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/process_singleton_lock_posix.{h,cc}`.

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use chromium_base::strings::string_to_int;

/// `kProcessSingletonLockDelimiter`: separates the host name from the process id
/// in the target of the lock symlink.
pub const PROCESS_SINGLETON_LOCK_DELIMITER: u8 = b'-';

/// The operating system call that [`parse_process_singleton_lock`] needs.
pub trait SymbolicLinks {
    /// `base::ReadSymbolicLink`: the target of `path`, or `None` if it fails.
    fn read_symbolic_link(&self, path: &Path) -> Option<PathBuf>;
}

/// The host name and process id that a lock symlink names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessSingletonLock {
    /// `hostname`. The target is bytes, so the host name is too.
    pub hostname: Vec<u8>,
    /// `pid`: -1 if the target has no process id that parses.
    pub pid: i32,
}

/// `ParseProcessSingletonLock`. Returns `None` when the link cannot be read or
/// its target is empty. When the target has no delimiter, the host name is empty
/// and the process id is -1.
pub fn parse_process_singleton_lock(
    links: &dyn SymbolicLinks,
    path: &Path,
) -> Option<ProcessSingletonLock> {
    let target = links.read_symbolic_link(path).unwrap_or_default();
    let real_path = target.as_os_str().as_bytes();
    if real_path.is_empty() {
        return None;
    }

    // If the path is not a symbolic link, or does not hold what is expected,
    // the result has no host name and no process id.
    let Some(pos) = real_path
        .iter()
        .rposition(|&byte| byte == PROCESS_SINGLETON_LOCK_DELIMITER)
    else {
        return Some(ProcessSingletonLock {
            hostname: Vec::new(),
            pid: -1,
        });
    };

    let hostname = real_path[..pos].to_vec();
    let pid_str = &real_path[pos + 1..];
    let pid = std::str::from_utf8(pid_str)
        .ok()
        .and_then(string_to_int::<i32>)
        .unwrap_or(-1);
    Some(ProcessSingletonLock { hostname, pid })
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStrExt;

    use super::*;

    struct FakeLinks(Option<PathBuf>);

    impl SymbolicLinks for FakeLinks {
        fn read_symbolic_link(&self, _path: &Path) -> Option<PathBuf> {
            self.0.clone()
        }
    }

    fn parse(target: Option<&str>) -> Option<ProcessSingletonLock> {
        let links = FakeLinks(target.map(PathBuf::from));
        parse_process_singleton_lock(&links, Path::new("/lock"))
    }

    #[test]
    fn host_and_pid() {
        assert_eq!(
            parse(Some("myhost-1234")),
            Some(ProcessSingletonLock {
                hostname: b"myhost".to_vec(),
                pid: 1234,
            })
        );
    }

    #[test]
    fn last_delimiter_splits() {
        assert_eq!(
            parse(Some("a-b-7")),
            Some(ProcessSingletonLock {
                hostname: b"a-b".to_vec(),
                pid: 7,
            })
        );
    }

    #[test]
    fn no_delimiter_gives_empty_host_and_minus_one() {
        assert_eq!(
            parse(Some("plainname")),
            Some(ProcessSingletonLock {
                hostname: Vec::new(),
                pid: -1,
            })
        );
    }

    #[test]
    fn unreadable_or_empty_link_fails() {
        assert_eq!(parse(None), None);
        assert_eq!(parse(Some("")), None);
    }

    #[test]
    fn pid_that_does_not_parse_is_minus_one() {
        assert_eq!(parse(Some("h-abc")).map(|l| l.pid), Some(-1));
        assert_eq!(parse(Some("h-")).map(|l| l.pid), Some(-1));
        assert_eq!(parse(Some("h-+42")).map(|l| l.pid), Some(42));
        assert_eq!(parse(Some("h- 42")).map(|l| l.pid), Some(-1));
    }

    #[test]
    fn host_bytes_are_kept() {
        let links = FakeLinks(Some(PathBuf::from(std::ffi::OsStr::from_bytes(b"\xffh-3"))));
        let lock = parse_process_singleton_lock(&links, Path::new("/lock"));
        assert_eq!(
            lock,
            Some(ProcessSingletonLock {
                hostname: b"\xffh".to_vec(),
                pid: 3,
            })
        );
    }
}
