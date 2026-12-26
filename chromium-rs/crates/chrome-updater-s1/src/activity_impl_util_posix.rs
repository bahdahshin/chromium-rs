// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/activity_impl_util_posix.h`, and of `GetActiveFile`
//! and `GetHomeDirPaths` from `activity_impl_util_linux.cc`.
//!
//! [`ActivityUtilPosix`] is the header's interface. [`PosixActivityUtil`] is the
//! implementation for Linux, and tests can supply their own.
//!
//! `base::GetHomeDir` is ported as [`get_home_dir`] without the ChromeOS branch,
//! which returns `/` when `SysInfo::IsRunningOnChromeOS()` is true. That check
//! reads the system's release information, and it is not ported.
//!
//! The branding names come from the generated `updater_branding.h`, which is not
//! in the source tree. [`COMPANY_SHORTNAME_STRING`] and
//! [`PRODUCT_FULLNAME_STRING`] stand in for them, and are the only place to
//! change them.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::updater_scope::UpdaterScope;

/// `COMPANY_SHORTNAME_STRING` of the branding. Stand-in value, see the module
/// documentation.
pub const COMPANY_SHORTNAME_STRING: &str = "Chromium";

/// `PRODUCT_FULLNAME_STRING` of the branding. Stand-in value, see the module
/// documentation.
pub const PRODUCT_FULLNAME_STRING: &str = "Chromium";

/// `GetActiveFile(home_dir, id)` of `activity_impl_util_linux.cc`: the active
/// file of the app `id` in `home_dir`, or `None` if `id` is not a plain file
/// name. `id` is rejected if it is empty, `.`, `..`, or contains a `/`.
pub fn get_active_file(home_dir: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || id == "." || id == ".." || id.contains('/') {
        return None;
    }
    Some(
        home_dir
            .join(".local")
            .join(COMPANY_SHORTNAME_STRING)
            .join(PRODUCT_FULLNAME_STRING)
            .join("Actives")
            .join(id),
    )
}

/// `base::GetHomeDir()` on Linux: `$HOME` if it is set and not empty. Otherwise
/// `$TMPDIR` if it is set and not empty, otherwise `/tmp`, as `GetTempDir` gives.
pub fn get_home_dir() -> PathBuf {
    if let Some(home) = non_empty_env("HOME") {
        return PathBuf::from(home);
    }
    if let Some(tmp) = non_empty_env("TMPDIR") {
        return PathBuf::from(tmp);
    }
    PathBuf::from("/tmp")
}

fn non_empty_env(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

/// `ReadHomeDirsFromPasswd()`: the sixth field of each line of `/etc/passwd`
/// that has seven colon-separated fields. Lines are trimmed of ASCII
/// whitespace, and empty lines and paths are dropped.
pub fn home_dirs_from_passwd(contents: &[u8]) -> Vec<PathBuf> {
    contents
        .split(|&byte| byte == b'\n')
        .map(<[u8]>::trim_ascii)
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let fields: Vec<&[u8]> = line.split(|&byte| byte == b':').collect();
            if fields.len() != 7 {
                return None;
            }
            let home = fields[5];
            (!home.is_empty()).then(|| PathBuf::from(OsStr::from_bytes(home)))
        })
        .collect()
}

/// `GetHomeDirPaths(scope)` on Linux: the home directory for a user install,
/// and the home directories listed in `/etc/passwd` for a system install.
/// `/etc/passwd` that cannot be read gives no directories.
pub fn get_home_dir_paths(scope: UpdaterScope) -> Vec<PathBuf> {
    match scope {
        UpdaterScope::User => vec![get_home_dir()],
        UpdaterScope::System => fs::read("/etc/passwd")
            .map(|contents| home_dirs_from_passwd(&contents))
            .unwrap_or_default(),
    }
}

/// The functions of `activity_impl_util_posix.h`.
pub trait ActivityUtilPosix {
    /// `GetHomeDirPaths(scope)`: the home directories of the users in `scope`.
    fn get_home_dir_paths(&self, scope: UpdaterScope) -> Vec<PathBuf>;

    /// `GetActiveFile(home_dir, id)`: the active file of the app `id` in
    /// `home_dir`, or `None` if `id` is not a valid file name.
    fn get_active_file(&self, home_dir: &Path, id: &str) -> Option<PathBuf>;
}

/// The Linux implementation of [`ActivityUtilPosix`].
#[derive(Clone, Copy, Debug, Default)]
pub struct PosixActivityUtil;

impl ActivityUtilPosix for PosixActivityUtil {
    fn get_home_dir_paths(&self, scope: UpdaterScope) -> Vec<PathBuf> {
        get_home_dir_paths(scope)
    }

    fn get_active_file(&self, home_dir: &Path, id: &str) -> Option<PathBuf> {
        get_active_file(home_dir, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `kHomeDir` of the C++ test.
    const HOME_DIR: &str = "/home/user";

    #[test]
    fn get_active_file_returns_expected_active_file_path() {
        let app_id = "COM.GOOGLE.CHROME";
        let expected = Path::new(HOME_DIR)
            .join(".local")
            .join(COMPANY_SHORTNAME_STRING)
            .join(PRODUCT_FULLNAME_STRING)
            .join("Actives")
            .join(app_id);
        assert_eq!(get_active_file(Path::new(HOME_DIR), app_id), Some(expected));
    }

    #[test]
    fn get_active_file_rejects_traversal_components() {
        let home = Path::new(HOME_DIR);
        assert_eq!(get_active_file(home, ".."), None);
        assert_eq!(get_active_file(home, "../etc/shadow"), None);
        assert_eq!(get_active_file(home, "a/../b"), None);
        assert_eq!(get_active_file(home, "a/b/../../../c"), None);
        assert_eq!(get_active_file(home, ""), None);
        assert_eq!(get_active_file(home, "."), None);
    }

    #[test]
    fn get_active_file_rejects_absolute_paths() {
        let home = Path::new(HOME_DIR);
        assert_eq!(get_active_file(home, "/"), None);
        assert_eq!(get_active_file(home, "/etc/shadow"), None);
        assert_eq!(get_active_file(home, "/a"), None);
        assert_eq!(get_active_file(home, "/a/b"), None);
    }

    #[test]
    fn get_active_file_rejects_subdirectories() {
        assert_eq!(get_active_file(Path::new(HOME_DIR), "a/b"), None);
    }

    #[test]
    fn passwd_gives_the_sixth_field_of_seven_field_lines() {
        let contents = b"root:x:0:0:root:/root:/bin/bash\n\
            \n\
            user:x:1000:1000::/home/user:/bin/sh\n\
            short:x:1:1:/home/short\n\
            eight:x:1:1::/home/eight:/bin/sh:extra\n\
            nohome:x:2:2::  :/bin/sh\n\
            emptyhome:x:3:3::::/bin/sh\n";
        // The field of spaces is kept, as the C++ keeps whitespace in fields.
        assert_eq!(
            home_dirs_from_passwd(contents),
            vec![
                PathBuf::from("/root"),
                PathBuf::from("/home/user"),
                PathBuf::from("  ")
            ]
        );
    }

    #[test]
    fn passwd_trims_lines_and_keeps_field_whitespace() {
        let contents = b"  user:x:1:1::/home/user:/bin/sh \r\n";
        assert_eq!(
            home_dirs_from_passwd(contents),
            vec![PathBuf::from("/home/user")]
        );
        // Whitespace inside a field is kept, so a home directory with a space
        // in its name is returned as it is.
        let spaced = b"u:x:1:1::/home/a b:/bin/sh\n";
        assert_eq!(
            home_dirs_from_passwd(spaced),
            vec![PathBuf::from("/home/a b")]
        );
    }

    #[test]
    fn passwd_accepts_bytes_that_are_not_utf8() {
        let contents = b"u:x:1:1::/home/\xff\xfe:/bin/sh\n";
        assert_eq!(
            home_dirs_from_passwd(contents),
            vec![PathBuf::from(OsStr::from_bytes(b"/home/\xff\xfe"))]
        );
    }

    #[test]
    fn empty_passwd_gives_no_directories() {
        assert!(home_dirs_from_passwd(b"").is_empty());
        assert!(home_dirs_from_passwd(b"\n \n").is_empty());
    }

    #[test]
    fn home_dir_is_never_empty() {
        assert!(!get_home_dir().as_os_str().is_empty());
    }
}
