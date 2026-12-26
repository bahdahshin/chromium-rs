// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/user_session_eligibility.h` and `.cc`.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

/// `uid_t` of the superuser.
const ROOT_UID: u32 = 0;
/// The first uid that is not reserved for system accounts.
const MIN_REGULAR_USER_UID: u32 = 1000;
/// The `nobody` account.
const NOBODY_UID: u32 = 65534;

/// Whether a desktop session may run for the user with uid `uid`.
///
/// The superuser never gets one. A greeter session may run for a system
/// account. Other sessions need a regular user, and not `nobody`.
pub fn is_uid_allowed_for_desktop_session(uid: u32, is_greeter: bool) -> bool {
    if uid == ROOT_UID {
        return false;
    }
    if is_greeter {
        return true;
    }
    uid >= MIN_REGULAR_USER_UID && uid != NOBODY_UID
}

/// Whether `shell` is a login shell that is one of `valid_shells`.
///
/// Shells named `nologin` or `false` are never valid, even when they are
/// listed. The C++ `FilePath` comparison is on the path string, so the
/// comparison here is on the `OsStr` of the path, not on its components.
pub fn is_valid_login_shell(shell: &Path, valid_shells: &[PathBuf]) -> bool {
    if shell.as_os_str().is_empty() {
        return false;
    }
    // Some systems list these in /etc/shells (for example for FTP-only
    // accounts), but they never provide an interactive login.
    match shell.file_name() {
        Some(name) if name == OsStr::new("nologin") || name == OsStr::new("false") => {
            return false;
        }
        _ => {}
    }
    valid_shells
        .iter()
        .any(|valid| valid.as_os_str() == shell.as_os_str())
}

/// The source of the login shells that are listed for users. In C++ the list
/// comes from libc `setusershell()` and `getusershell()`, which std does not
/// have, so the caller supplies it.
pub trait UserShellSource {
    /// Returns every entry of the shell list, in order.
    fn user_shells(&mut self) -> Vec<PathBuf>;
}

/// Returns the login shells that the source lists.
///
/// The C++ function opens the list, reads it to the end and closes it. The
/// trait method does those steps.
pub fn get_valid_login_shells(source: &mut dyn UserShellSource) -> Vec<PathBuf> {
    source.user_shells()
}

/// The shell list of the host, read from `/etc/shells`.
///
/// This is the list that libc `getusershell()` gives on Linux. Lines that
/// start with `#` and empty lines are skipped, and trailing white space is
/// removed from each entry. If the file cannot be read, the list is the two
/// default shells, `/bin/sh` and `/bin/csh`.
pub struct EtcShellsSource;

/// The path of the shell list of the host.
const ETC_SHELLS_PATH: &str = "/etc/shells";

impl UserShellSource for EtcShellsSource {
    fn user_shells(&mut self) -> Vec<PathBuf> {
        match std::fs::read(ETC_SHELLS_PATH) {
            Ok(contents) => parse_shells(&contents),
            Err(_) => vec![PathBuf::from("/bin/sh"), PathBuf::from("/bin/csh")],
        }
    }
}

/// Parses the text of a shell list. Entries are bytes, since a path need not
/// be UTF-8.
fn parse_shells(contents: &[u8]) -> Vec<PathBuf> {
    contents
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.starts_with(b"#"))
        .map(|line| {
            let end = line
                .iter()
                .rposition(|byte| !byte.is_ascii_whitespace())
                .map_or(0, |last| last + 1);
            line[..end].to_vec()
        })
        .filter(|entry| !entry.is_empty())
        .map(|entry| PathBuf::from(OsString::from_vec(entry)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_valid_shells() -> Vec<PathBuf> {
        vec![PathBuf::from("/bin/bash"), PathBuf::from("/usr/bin/zsh")]
    }

    #[test]
    fn root_is_rejected() {
        assert!(!is_uid_allowed_for_desktop_session(0, false));
    }

    #[test]
    fn root_greeter_is_rejected() {
        assert!(!is_uid_allowed_for_desktop_session(0, true));
    }

    #[test]
    fn system_account_is_rejected() {
        assert!(!is_uid_allowed_for_desktop_session(999, false));
    }

    #[test]
    fn system_account_greeter_is_allowed() {
        assert!(is_uid_allowed_for_desktop_session(999, true));
    }

    #[test]
    fn nobody_is_rejected() {
        assert!(!is_uid_allowed_for_desktop_session(65534, false));
    }

    #[test]
    fn nobody_greeter_is_allowed() {
        assert!(is_uid_allowed_for_desktop_session(65534, true));
    }

    #[test]
    fn regular_user_is_allowed() {
        assert!(is_uid_allowed_for_desktop_session(1000, false));
    }

    #[test]
    fn listed_shell_is_valid() {
        assert!(is_valid_login_shell(
            Path::new("/bin/bash"),
            &test_valid_shells()
        ));
    }

    #[test]
    fn unlisted_shell_is_invalid() {
        assert!(!is_valid_login_shell(
            Path::new("/usr/sbin/nologin"),
            &test_valid_shells()
        ));
    }

    #[test]
    fn empty_shell_is_invalid() {
        assert!(!is_valid_login_shell(Path::new(""), &test_valid_shells()));
    }

    #[test]
    fn listed_nologin_shell_is_invalid() {
        let mut valid_shells = test_valid_shells();
        valid_shells.push(PathBuf::from("/usr/sbin/nologin"));

        assert!(!is_valid_login_shell(
            Path::new("/usr/sbin/nologin"),
            &valid_shells
        ));
    }

    #[test]
    fn listed_false_shell_is_invalid() {
        let mut valid_shells = test_valid_shells();
        valid_shells.push(PathBuf::from("/bin/false"));

        assert!(!is_valid_login_shell(
            Path::new("/bin/false"),
            &valid_shells
        ));
    }

    #[test]
    fn listed_nologin_shell_with_trailing_slash_is_invalid() {
        let mut valid_shells = test_valid_shells();
        valid_shells.push(PathBuf::from("/usr/sbin/nologin/"));

        assert!(!is_valid_login_shell(
            Path::new("/usr/sbin/nologin/"),
            &valid_shells
        ));
    }

    struct FakeShells(Vec<PathBuf>);

    impl UserShellSource for FakeShells {
        fn user_shells(&mut self) -> Vec<PathBuf> {
            self.0.clone()
        }
    }

    #[test]
    fn get_valid_login_shells_returns_the_source_list() {
        let mut source = FakeShells(test_valid_shells());
        assert_eq!(test_valid_shells(), get_valid_login_shells(&mut source));
    }

    #[test]
    fn get_valid_login_shells_returns_absolute_paths() {
        // The result depends on the host's /etc/shells, so only check that
        // every entry is an absolute path.
        for shell in get_valid_login_shells(&mut EtcShellsSource) {
            assert!(shell.is_absolute(), "{}", shell.display());
        }
    }

    #[test]
    fn parse_shells_skips_comments_blank_lines_and_trailing_space() {
        let text = b"# a comment\n/bin/sh\n\n   \n/bin/bash \t\r\n#/bin/zsh\n/usr/bin/fish";
        assert_eq!(
            parse_shells(text),
            vec![
                PathBuf::from("/bin/sh"),
                PathBuf::from("/bin/bash"),
                PathBuf::from("/usr/bin/fish"),
            ]
        );
    }

    #[test]
    fn parse_shells_keeps_bytes_that_are_not_utf8() {
        let text = b"/bin/\xff\n";
        assert_eq!(
            parse_shells(text),
            vec![PathBuf::from(OsString::from_vec(b"/bin/\xff".to_vec()))]
        );
    }
}
