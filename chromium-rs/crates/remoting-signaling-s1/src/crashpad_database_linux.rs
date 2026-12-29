// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/crash/crashpad_database_linux.h` and `.cc`.
//!
//! The C++ calls `getuid()`, `setgroups()`, `getenv()`, `stat()` and the
//! temporary directory functions of `base`. The standard library has no safe
//! binding for `getuid()` or `setgroups()`, so the caller supplies those through
//! [`CrashpadPathEnvironment`] and [`CredentialSyscalls`]. [`StdEnvironment`] is
//! the implementation for a real process.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::os::unix::fs::DirBuilderExt;

use remoting_base_s1::branding::get_config_dir;
use remoting_base_s1::file_path_util_linux::get_var_lib_dir;
use remoting_base_s5::crash::crashpad_database_posix::{
    from_path, internal as posix_internal, to_path_buf, CredentialSyscalls,
};
use storage_browser_s1::file_path::FilePath;

/// The process facts that `ResolveCrashpadDatabasePath` reads.
pub trait CrashpadPathEnvironment {
    /// `getuid()`. `None` when the user id cannot be read.
    fn get_uid(&self) -> Option<u32>;

    /// `base::Environment::GetVar`. `None` when the variable is not set.
    fn get_var(&self, name: &str) -> Option<String>;

    /// `base::DirectoryExists`.
    fn directory_exists(&self, path: &FilePath) -> bool;

    /// `GetConfigDir()`. An empty path when the directory is unknown.
    fn get_config_dir(&self) -> FilePath;

    /// `base::GetTempDir`. `None` when there is no temporary directory.
    fn get_temp_dir(&self) -> Option<FilePath>;

    /// `base::CreateTemporaryDirInDir`: creates a new directory with a unique
    /// name that starts with `prefix`, with mode 0700, inside `parent`.
    fn create_temporary_dir_in_dir(&self, parent: &FilePath, prefix: &str) -> Option<FilePath>;
}

/// The environment of a real process.
#[derive(Debug, Clone, Copy, Default)]
pub struct StdEnvironment;

/// The user id from the `Uid:` line of `/proc/self/status`.
fn read_real_uid() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("Uid:"))?;
    line.split_whitespace().nth(1)?.parse::<u32>().ok()
}

impl CrashpadPathEnvironment for StdEnvironment {
    fn get_uid(&self) -> Option<u32> {
        read_real_uid()
    }

    fn get_var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn directory_exists(&self, path: &FilePath) -> bool {
        to_path_buf(path).is_dir()
    }

    fn get_config_dir(&self) -> FilePath {
        from_path(&get_config_dir())
    }

    fn get_temp_dir(&self) -> Option<FilePath> {
        Some(from_path(&std::env::temp_dir()))
    }

    fn create_temporary_dir_in_dir(&self, parent: &FilePath, prefix: &str) -> Option<FilePath> {
        const RANDOM_CHARS: &[u8] =
            b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        // Like mkdtemp, try again when the name is taken.
        for attempt in 0..100_u32 {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u32(attempt);
            let mut seed = hasher.finish();
            let mut name = prefix.as_bytes().to_vec();
            for _ in 0..6 {
                let index = (seed % RANDOM_CHARS.len() as u64) as usize;
                name.push(RANDOM_CHARS[index]);
                seed /= RANDOM_CHARS.len() as u64;
                seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            }
            let candidate = parent.append(&name);
            match std::fs::DirBuilder::new()
                .mode(0o700)
                .create(to_path_buf(&candidate))
            {
                Ok(()) => return Some(candidate),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => return None,
            }
        }
        None
    }
}

/// `GetUnifiedCrashpadDatabasePath`: the database that root and the
/// multi-process host use.
fn get_unified_crashpad_database_path() -> FilePath {
    from_path(&get_var_lib_dir()).append(b"crashpad")
}

/// `ThreadCountFromProcTaskLinkCount`: `/proc/self/task` has `.`, `..`, and
/// one link per thread. Returns `None` for fewer than two links. The C++ logs
/// an error for that case; this port does not log.
fn thread_count_from_proc_task_link_count(link_count: u64) -> Option<usize> {
    posix_internal::thread_count_from_proc_task_link_count(link_count)
}

/// `SetSupplementaryGroups`: `setgroups()` through `syscalls`. The C++ returns
/// 0 or -1, which is `Ok(())` or the error here.
pub fn set_supplementary_groups(
    syscalls: &dyn CredentialSyscalls,
    groups: &[u32],
) -> io::Result<()> {
    syscalls.set_groups(groups)
}

/// `GetCurrentProcessThreadCount`: the number of threads from the link count of
/// `/proc/self/task`. `None` when that directory cannot be read.
pub fn get_current_process_thread_count() -> Option<usize> {
    posix_internal::get_current_process_thread_count()
}

/// `internal::ThreadCountFromProcTaskLinkCountForTesting`. Only tests may call
/// it.
///
/// # Panics
///
/// Panics when `is_test` is false (`CHECK_IS_TEST`).
pub fn thread_count_from_proc_task_link_count_for_testing(
    link_count: u64,
    is_test: bool,
) -> Option<usize> {
    assert!(is_test, "CHECK_IS_TEST: only tests may call this function");
    thread_count_from_proc_task_link_count(link_count)
}

/// `RewritePlatformAncestorPath`: on Linux the path is used as it is.
pub fn rewrite_platform_ancestor_path(
    normalized_prefix: &FilePath,
    normalized_path: &FilePath,
) -> FilePath {
    posix_internal::rewrite_platform_ancestor_path(normalized_prefix, normalized_path)
}

/// `ResolveCrashpadDatabasePath`: the crash database of this process.
///
/// Root uses the unified database. Other processes use, in order, the
/// `crd_crashpad` directory under `$XDG_RUNTIME_DIR` (or `/run/user/<uid>`) if
/// that directory exists, then `crashpad` in the config directory, and then,
/// when `allow_create_temp_dir` is true, a new directory in the temporary
/// directory. Returns an empty path when none of these is available. When the
/// user id cannot be read, the result is also an empty path.
pub fn resolve_crashpad_database_path(
    env: &dyn CrashpadPathEnvironment,
    allow_create_temp_dir: bool,
) -> FilePath {
    let Some(uid) = env.get_uid() else {
        return FilePath::new();
    };
    if uid == 0 {
        // Used by the daemon process or the elevated start-host process.
        return get_unified_crashpad_database_path();
    }

    // 4-tier cascading resolution for non-root processes (e.g. single-process
    // ME2ME host, IT2ME Native Messaging Host).
    let xdg_runtime_dir = match env.get_var("XDG_RUNTIME_DIR") {
        Some(dir) if !dir.is_empty() => dir,
        // $XDG_RUNTIME_DIR may not be available yet on the desktop process. For
        // modern Linux systems using systemd, it is always /run/user/<uid>.
        _ => format!("/run/user/{uid}"),
    };
    let xdg_runtime_dir_path = FilePath::from_utf8_unsafe(&xdg_runtime_dir);
    if env.directory_exists(&xdg_runtime_dir_path) {
        return xdg_runtime_dir_path.append(b"crd_crashpad");
    }

    let config_dir = env.get_config_dir();
    if !config_dir.is_empty() {
        return config_dir.append(b"crashpad");
    }

    if !allow_create_temp_dir {
        return FilePath::new();
    }

    // Fall back to a unique, secure temporary directory if XDG_RUNTIME_DIR is
    // missing. This is needed by the early start-host flow before the user has
    // logged in. A new directory per process session means that crash reports
    // from earlier process runs are not uploaded.
    if let Some(temp_dir) = env.get_temp_dir() {
        if let Some(unique_temp_dir) = env.create_temporary_dir_in_dir(&temp_dir, "crd_crashpad.") {
            return unique_temp_dir;
        }
    }

    FilePath::new()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;

    /// A process environment with fixed answers.
    #[derive(Default)]
    struct FakeEnvironment {
        uid: Option<u32>,
        vars: HashMap<String, String>,
        existing_dirs: Vec<String>,
        config_dir: FilePath,
        temp_dir: Option<FilePath>,
        created_dirs: RefCell<Vec<String>>,
    }

    impl CrashpadPathEnvironment for FakeEnvironment {
        fn get_uid(&self) -> Option<u32> {
            self.uid
        }

        fn get_var(&self, name: &str) -> Option<String> {
            self.vars.get(name).cloned()
        }

        fn directory_exists(&self, path: &FilePath) -> bool {
            self.existing_dirs
                .iter()
                .any(|dir| dir.as_bytes() == path.value())
        }

        fn get_config_dir(&self) -> FilePath {
            self.config_dir.clone()
        }

        fn get_temp_dir(&self) -> Option<FilePath> {
            self.temp_dir.clone()
        }

        fn create_temporary_dir_in_dir(&self, parent: &FilePath, prefix: &str) -> Option<FilePath> {
            let created = parent.append(format!("{prefix}fake").as_bytes());
            self.created_dirs
                .borrow_mut()
                .push(String::from_utf8_lossy(created.value()).into_owned());
            Some(created)
        }
    }

    fn path(text: &str) -> FilePath {
        FilePath::from_utf8_unsafe(text)
    }

    #[test]
    fn root_uses_unified_database() {
        let env = FakeEnvironment {
            uid: Some(0),
            ..Default::default()
        };
        assert_eq!(
            resolve_crashpad_database_path(&env, true).value(),
            b"/var/lib/chrome-remote-desktop/crashpad"
        );
    }

    #[test]
    fn unknown_uid_gives_empty_path() {
        let env = FakeEnvironment::default();
        assert!(resolve_crashpad_database_path(&env, true).is_empty());
    }

    #[test]
    fn xdg_runtime_dir_is_used_when_it_exists() {
        let env = FakeEnvironment {
            uid: Some(1000),
            vars: HashMap::from([("XDG_RUNTIME_DIR".to_string(), "/run/user/42".to_string())]),
            existing_dirs: vec!["/run/user/42".to_string()],
            config_dir: path("/home/u/.config/crd"),
            ..Default::default()
        };
        assert_eq!(
            resolve_crashpad_database_path(&env, true).value(),
            b"/run/user/42/crd_crashpad"
        );
    }

    #[test]
    fn empty_xdg_runtime_dir_falls_back_to_run_user_uid() {
        let env = FakeEnvironment {
            uid: Some(1000),
            vars: HashMap::from([("XDG_RUNTIME_DIR".to_string(), String::new())]),
            existing_dirs: vec!["/run/user/1000".to_string()],
            ..Default::default()
        };
        assert_eq!(
            resolve_crashpad_database_path(&env, false).value(),
            b"/run/user/1000/crd_crashpad"
        );
    }

    #[test]
    fn missing_xdg_directory_falls_back_to_config_dir() {
        let env = FakeEnvironment {
            uid: Some(1000),
            config_dir: path("/home/u/.config/crd"),
            ..Default::default()
        };
        assert_eq!(
            resolve_crashpad_database_path(&env, false).value(),
            b"/home/u/.config/crd/crashpad"
        );
    }

    #[test]
    fn no_config_dir_and_no_temp_allowed_gives_empty_path() {
        let env = FakeEnvironment {
            uid: Some(1000),
            temp_dir: Some(path("/tmp")),
            ..Default::default()
        };
        assert!(resolve_crashpad_database_path(&env, false).is_empty());
        assert!(env.created_dirs.borrow().is_empty());
    }

    #[test]
    fn falls_back_to_unique_temp_dir_when_allowed() {
        let env = FakeEnvironment {
            uid: Some(1000),
            temp_dir: Some(path("/tmp")),
            ..Default::default()
        };
        assert_eq!(
            resolve_crashpad_database_path(&env, true).value(),
            b"/tmp/crd_crashpad.fake"
        );
        assert_eq!(*env.created_dirs.borrow(), vec!["/tmp/crd_crashpad.fake"]);
    }

    #[test]
    fn no_temp_dir_gives_empty_path() {
        let env = FakeEnvironment {
            uid: Some(1000),
            ..Default::default()
        };
        assert!(resolve_crashpad_database_path(&env, true).is_empty());
    }

    #[test]
    fn thread_count_from_link_count() {
        assert_eq!(thread_count_from_proc_task_link_count(0), None);
        assert_eq!(thread_count_from_proc_task_link_count(1), None);
        assert_eq!(thread_count_from_proc_task_link_count(2), Some(0));
        assert_eq!(thread_count_from_proc_task_link_count(5), Some(3));
        assert_eq!(
            thread_count_from_proc_task_link_count_for_testing(7, true),
            Some(5)
        );
    }

    #[test]
    #[should_panic(expected = "CHECK_IS_TEST")]
    fn thread_count_for_testing_requires_test() {
        let _ = thread_count_from_proc_task_link_count_for_testing(7, false);
    }
}
