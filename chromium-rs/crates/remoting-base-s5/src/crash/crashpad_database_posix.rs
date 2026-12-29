// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/crash/crashpad_database_posix.{h,cc}`: the POSIX
//! credential switch, the trust checks of the database path, and the POSIX
//! platform hooks of the Crashpad database.
//!
//! ## Differences from the C++
//!
//! - The system calls (`geteuid`, `setegid`, `seteuid`, `setgroups`, `getgroups`
//!   and the others) are the trait [`CredentialSyscalls`]. The caller supplies
//!   them. `std` has no way to make these calls, so there is no system
//!   implementation here.
//! - `ScopedEffectiveCredentials::SwitchTo(uid, gid)` takes the system calls as
//!   a parameter: `ScopedEffectiveCredentials::switch_to`.
//! - The `CHECK` calls in the restore code are `assert!`s, and they panic.
//! - `LOG(ERROR)` and `PLOG` messages are left out, since logging is not ported.
//! - The Linux file `crashpad_database_linux.cc` is not in any slice. Its
//!   helpers that have a Linux meaning are ported below, from its source:
//!   [`internal::get_current_process_thread_count`],
//!   [`internal::rewrite_platform_ancestor_path`] and the thread count
//!   conversion. The path resolver is the closure passed to
//!   [`PosixCrashpadDatabasePlatform`].
//! - Paths are [`FilePath`]s, as in the C++. The platform trait of
//!   `remoting-host-s9` uses `std::path::Path`, so the conversions are at that
//!   boundary.

use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use remoting_host_s9::base::crash::crashpad_database_platform::{
    CrashpadDatabasePlatform, Logger, ScopedClosureRunner,
};
use storage_browser_s1::file_path::FilePath;

use super::crashpad_database_manager::normalize_crashpad_database_path;

/// The owner-write bits that group and others must not have: S_IWGRP | S_IWOTH.
const S_IWGRP: u32 = 0o020;
const S_IWOTH: u32 = 0o002;

/// `ScopedEffectiveCredentials::Syscalls`: the system calls of the credential
/// switch. The methods take `&self`, so that an implementation can keep its
/// state in a cell.
pub trait CredentialSyscalls {
    /// `geteuid()`.
    fn get_euid(&self) -> u32;

    /// `getegid()`.
    fn get_egid(&self) -> u32;

    /// The thread count of the process, or `None` if it cannot be read.
    fn get_thread_count(&self) -> Option<usize>;

    /// `getgroups()`, or `None` if it fails.
    fn get_groups(&self) -> Option<Vec<u32>>;

    /// `setgroups()`.
    fn set_groups(&self, groups: &[u32]) -> io::Result<()>;

    /// `setegid()`.
    fn set_egid(&self, gid: u32) -> io::Result<()>;

    /// `seteuid()`.
    fn set_euid(&self, uid: u32) -> io::Result<()>;
}

/// `ScopedEffectiveCredentials`: switches the effective credentials of the
/// process when it runs as root, and restores them when dropped.
pub struct ScopedEffectiveCredentials {
    orig_euid: u32,
    orig_egid: u32,
    orig_groups: Vec<u32>,
    // `None` when no switch was made, so that drop does nothing.
    syscalls: Option<Rc<dyn CredentialSyscalls>>,
}

impl ScopedEffectiveCredentials {
    /// A guard that restores nothing.
    fn no_switch() -> Self {
        Self {
            orig_euid: 0,
            orig_egid: 0,
            orig_groups: Vec::new(),
            syscalls: None,
        }
    }

    /// `ScopedEffectiveCredentials::SwitchTo` and `SwitchToImpl`: switches to
    /// `uid` and `gid` through `syscalls`. Returns `None` if the switch is
    /// refused or fails. When the process is not root, or when the target is
    /// root's own GID, the switch is a no-op and the guard restores nothing.
    ///
    /// Switching credentials changes the whole process, so the process must be
    /// single-threaded. Otherwise this returns `None`.
    pub fn switch_to(
        uid: u32,
        gid: u32,
        syscalls: Rc<dyn CredentialSyscalls>,
    ) -> Option<ScopedEffectiveCredentials> {
        let orig_euid = syscalls.get_euid();
        if orig_euid != 0 {
            return Some(Self::no_switch());
        }
        let orig_egid = syscalls.get_egid();
        if uid == 0 && gid == orig_egid {
            return Some(Self::no_switch());
        }
        if uid != 0 && gid == 0 {
            // Refusing to switch to a non-root UID with GID 0.
            return None;
        }
        if !is_single_thread_count(syscalls.get_thread_count()) {
            return None;
        }
        let orig_groups = syscalls.get_groups()?;
        if syscalls.set_groups(&[]).is_err() {
            return None;
        }
        if syscalls.set_egid(gid).is_err() {
            // Restore the supplementary groups before the effective GID: on
            // macOS, `setgroups()` overwrites the effective GID.
            restore_groups_and_egid(syscalls.as_ref(), &orig_groups, orig_egid);
            return None;
        }
        if uid != 0 && syscalls.set_euid(uid).is_err() {
            restore_groups_and_egid(syscalls.as_ref(), &orig_groups, orig_egid);
            return None;
        }
        Some(Self {
            orig_euid,
            orig_egid,
            orig_groups,
            syscalls: Some(syscalls),
        })
    }
}

/// The restore steps that `SwitchToImpl` and the destructor share. Each step
/// is a CHECK in the C++.
///
/// # Panics
///
/// Panics if a system call fails, as `PCHECK` does.
fn restore_groups_and_egid(syscalls: &dyn CredentialSyscalls, orig_groups: &[u32], orig_egid: u32) {
    assert!(
        syscalls.set_groups(orig_groups).is_ok(),
        "failed to restore supplementary groups"
    );
    assert!(
        syscalls.set_egid(orig_egid).is_ok(),
        "failed to restore effective GID"
    );
}

impl Drop for ScopedEffectiveCredentials {
    /// Restores the credentials of the process.
    ///
    /// # Panics
    ///
    /// Panics if a system call fails, as `PCHECK` does.
    fn drop(&mut self) {
        let Some(syscalls) = self.syscalls.take() else {
            return;
        };
        if syscalls.get_euid() != self.orig_euid {
            assert!(
                syscalls.set_euid(self.orig_euid).is_ok(),
                "failed to restore effective UID"
            );
        }
        // Restore the supplementary groups before the effective GID, as above.
        restore_groups_and_egid(syscalls.as_ref(), &self.orig_groups, self.orig_egid);
    }
}

/// `IsSingleThreadCount`: true only for exactly one thread. An unknown count is
/// false.
pub fn is_single_thread_count(thread_count: Option<usize>) -> bool {
    thread_count == Some(1)
}

/// `IsSingleThreadedForTesting`: whether the process has one thread.
pub fn is_single_threaded_for_testing() -> bool {
    is_single_thread_count(internal::get_current_process_thread_count())
}

/// `IsSingleThreadCountForTesting`.
pub fn is_single_thread_count_for_testing(thread_count: Option<usize>) -> bool {
    is_single_thread_count(thread_count)
}

/// `IsTrustedCrashpadDatabaseOwnerAndMode`: root-owned directories must not be
/// group- or world-writable. Non-root directories must not have GID 0 and must
/// not be world-writable.
pub fn is_trusted_crashpad_database_owner_and_mode(uid: u32, gid: u32, mode: u32) -> bool {
    if uid == 0 {
        return (mode & (S_IWGRP | S_IWOTH)) == 0;
    }
    gid != 0 && (mode & S_IWOTH) == 0
}

/// `HasTrustedCrashpadDatabaseAncestorsImpl`: checks the ancestors of
/// `database_path`, starting at `root_prefix`. The path must have no `..`, and
/// each directory from `root_prefix` to the parent must be a real directory
/// (not a symlink) that is owned by root, or by `target_uid`, with the write
/// permissions checked as in the C++.
fn has_trusted_crashpad_database_ancestors_impl(
    database_path: &FilePath,
    target_uid: u32,
    root_prefix: &FilePath,
) -> bool {
    if database_path.is_empty()
        || database_path.references_parent()
        || root_prefix.is_empty()
        || root_prefix.references_parent()
    {
        return false;
    }
    let mut normalized = normalize_crashpad_database_path(database_path);
    if !normalized.is_absolute() {
        let Some(cwd) = current_directory() else {
            return false;
        };
        normalized = normalize_crashpad_database_path(&cwd.append(normalized.value()));
    }
    let normalized_prefix = normalize_crashpad_database_path(root_prefix);
    if !normalized.is_absolute()
        || normalized.references_parent()
        || !normalized_prefix.is_absolute()
        || normalized_prefix.references_parent()
    {
        return false;
    }
    normalized = normalize_crashpad_database_path(&internal::rewrite_platform_ancestor_path(
        &normalized_prefix,
        &normalized,
    ));
    if normalized.is_empty() || !normalized.is_absolute() || normalized.references_parent() {
        return false;
    }
    let components = normalized.get_components();
    let prefix_components = normalized_prefix.get_components();
    if components.is_empty()
        || components.first().map(Vec::as_slice) != Some(b"/".as_slice())
        || prefix_components.is_empty()
        || !components.starts_with(&prefix_components)
    {
        return false;
    }
    let mut current = normalized_prefix.clone();
    // The C++ starts at the last prefix component, so the prefix itself is
    // checked too. Components are appended only after the prefix.
    let prefix_len = prefix_components.len();
    for i in (prefix_len - 1)..components.len().saturating_sub(1) {
        if i >= prefix_len {
            let Some(component) = components.get(i) else {
                return false;
            };
            if component.as_slice() == b"." {
                continue;
            }
            current = current.append(component);
        }
        let Ok(st) = fs::symlink_metadata(to_path_buf(&current)) else {
            return false;
        };
        if !st.is_dir() {
            return false;
        }
        let mode = st.mode();
        if st.uid() == 0 {
            if (mode & (S_IWGRP | S_IWOTH)) != 0 {
                return false;
            }
        } else if target_uid != 0 && st.uid() == target_uid {
            if (mode & S_IWOTH) != 0 {
                return false;
            }
        } else {
            return false;
        }
    }
    true
}

/// `HasTrustedCrashpadDatabaseAncestors`: starts the checks at `/`.
pub fn has_trusted_crashpad_database_ancestors(database_path: &FilePath, target_uid: u32) -> bool {
    has_trusted_crashpad_database_ancestors_impl(
        database_path,
        target_uid,
        &FilePath::from_utf8_unsafe("/"),
    )
}

/// `HasTrustedCrashpadDatabaseAncestorsForTesting`: starts the checks at
/// `root_prefix`.
pub fn has_trusted_crashpad_database_ancestors_for_testing(
    database_path: &FilePath,
    target_uid: u32,
    root_prefix: &FilePath,
) -> bool {
    has_trusted_crashpad_database_ancestors_impl(database_path, target_uid, root_prefix)
}

/// `IsInitializedCrashpadDatabase`: the database directory exists, has the
/// right permissions, and contains the subdirectories `new`, `pending`,
/// `completed` and `attachments`, each with the same owner.
pub fn is_initialized_crashpad_database(database_path: &FilePath) -> bool {
    if database_path.is_empty() {
        return false;
    }
    let normalized_path = normalize_crashpad_database_path(database_path);
    let Ok(root_st) = fs::symlink_metadata(to_path_buf(&normalized_path)) else {
        return false;
    };
    if !root_st.is_dir() {
        return false;
    }
    let forbidden_mode = if root_st.uid() == 0 {
        S_IWGRP | S_IWOTH
    } else {
        S_IWOTH
    };
    if (root_st.mode() & forbidden_mode) != 0 {
        return false;
    }
    let is_matching_subdir = |name: &[u8]| {
        let path = normalized_path.append(name);
        match fs::symlink_metadata(to_path_buf(&path)) {
            Ok(st) => st.is_dir() && st.uid() == root_st.uid() && (st.mode() & forbidden_mode) == 0,
            Err(_) => false,
        }
    };
    is_matching_subdir(b"new")
        && is_matching_subdir(b"pending")
        && is_matching_subdir(b"completed")
        && is_matching_subdir(b"attachments")
}

/// `base::GetCurrentDirectory`, or `None` if it fails.
fn current_directory() -> Option<FilePath> {
    let cwd = std::env::current_dir().ok()?;
    Some(from_path(&cwd))
}

/// Converts a path to a [`FilePath`], keeping its bytes.
pub fn from_path(path: &Path) -> FilePath {
    FilePath::from_bytes(path.as_os_str().as_bytes().to_vec())
}

/// Converts a [`FilePath`] to a `PathBuf`, keeping its bytes.
pub fn to_path_buf(path: &FilePath) -> PathBuf {
    PathBuf::from(std::ffi::OsStr::from_bytes(path.value()))
}

/// The POSIX parts of `remoting::internal`, which the C++ defines in the Linux
/// file.
pub mod internal {
    use std::fs;
    use std::os::unix::fs::MetadataExt;

    use storage_browser_s1::file_path::FilePath;

    /// `ThreadCountFromProcTaskLinkCount`: `/proc/self/task` has `.`, `..`, and
    /// one link per thread. Returns `None` for fewer than two links.
    pub fn thread_count_from_proc_task_link_count(link_count: u64) -> Option<usize> {
        if link_count < 2 {
            return None;
        }
        usize::try_from(link_count - 2).ok()
    }

    /// `GetCurrentProcessThreadCount`: the thread count from the link count of
    /// `/proc/self/task`.
    pub fn get_current_process_thread_count() -> Option<usize> {
        let task_stat = fs::metadata("/proc/self/task").ok()?;
        thread_count_from_proc_task_link_count(task_stat.nlink())
    }

    /// `RewritePlatformAncestorPath`: on Linux, the path is used as it is.
    pub fn rewrite_platform_ancestor_path(
        _normalized_prefix: &FilePath,
        normalized_path: &FilePath,
    ) -> FilePath {
        normalized_path.clone()
    }
}

/// `internal::PrepareDatabaseForInspection`: checks the database directory and
/// adopts the credentials of its owner when the process is root. The returned
/// guard restores the credentials when it is dropped. Returns `None`, and logs
/// the reason through `logger`, if the database cannot be prepared.
pub fn prepare_database_for_inspection(
    normalized_path: &FilePath,
    logger: &dyn Logger,
    syscalls: Rc<dyn CredentialSyscalls>,
) -> Option<ScopedClosureRunner> {
    let st = match fs::symlink_metadata(to_path_buf(normalized_path)) {
        Ok(st) if st.is_dir() => st,
        _ => {
            logger.log_error(&format!(
                "Crash database directory does not exist: {}",
                String::from_utf8_lossy(normalized_path.value())
            ));
            return None;
        }
    };
    if syscalls.get_euid() == 0
        && (!has_trusted_crashpad_database_ancestors(normalized_path, st.uid())
            || !is_trusted_crashpad_database_owner_and_mode(st.uid(), st.gid(), st.mode()))
    {
        logger.log_error(&format!(
            "Refusing to inspect crash database with untrusted path or permissions as root: {}",
            String::from_utf8_lossy(normalized_path.value())
        ));
        return None;
    }
    let Some(creds) = ScopedEffectiveCredentials::switch_to(st.uid(), st.gid(), syscalls) else {
        logger.log_error(&format!(
            "Unable to adopt owner credentials for crash database: {}",
            String::from_utf8_lossy(normalized_path.value())
        ));
        return None;
    };
    // The closure owns the guard, so dropping the runner restores the credentials.
    Some(ScopedClosureRunner::new(Box::new(move || drop(creds))))
}

/// The POSIX platform hooks of the Crashpad database. The path resolver is the
/// platform's own, and it is passed in: on Linux it is in a file that no slice
/// has.
pub struct PosixCrashpadDatabasePlatform<R>
where
    R: Fn(bool) -> FilePath,
{
    resolve: R,
    syscalls: Rc<dyn CredentialSyscalls>,
}

impl<R> PosixCrashpadDatabasePlatform<R>
where
    R: Fn(bool) -> FilePath,
{
    /// Creates the hooks with the platform's resolver and system calls.
    pub fn new(resolve: R, syscalls: Rc<dyn CredentialSyscalls>) -> Self {
        Self { resolve, syscalls }
    }
}

impl<R> CrashpadDatabasePlatform for PosixCrashpadDatabasePlatform<R>
where
    R: Fn(bool) -> FilePath,
{
    fn resolve_crashpad_database_path(&self, allow_create_temp_dir: bool) -> PathBuf {
        to_path_buf(&(self.resolve)(allow_create_temp_dir))
    }

    fn prepare_database_for_inspection(
        &self,
        normalized_path: &Path,
        logger: &dyn Logger,
    ) -> Option<ScopedClosureRunner> {
        prepare_database_for_inspection(&from_path(normalized_path), logger, self.syscalls.clone())
    }
}
