// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/services/namespace_utils.{h,cc}`.
//!
//! The C++ writes to `/proc` files with `open`, `write` and `close`, so that
//! the functions can run between `fork` and `exec`. The port uses
//! `std::fs::OpenOptions`, which performs the same three calls. The Linux
//! clone flags are the values of `<linux/sched.h>`.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// `CLONE_NEWUSER` from `<linux/sched.h>`.
pub const CLONE_NEWUSER: i32 = 0x1000_0000;
/// `CLONE_NEWPID` from `<linux/sched.h>`.
pub const CLONE_NEWPID: i32 = 0x2000_0000;
/// `CLONE_NEWNET` from `<linux/sched.h>`.
pub const CLONE_NEWNET: i32 = 0x4000_0000;
/// `CLONE_NEWNS` from `<linux/sched.h>`.
pub const CLONE_NEWNS: i32 = 0x0002_0000;
/// `CLONE_NEWIPC` from `<linux/sched.h>`.
pub const CLONE_NEWIPC: i32 = 0x0800_0000;
/// `CLONE_NEWUTS` from `<linux/sched.h>`.
pub const CLONE_NEWUTS: i32 = 0x0400_0000;

/// `generic_id_t`: `uid_t` and `gid_t` are the same type.
pub type GenericIdT = u32;

const PROC_SELF_SETGROUPS: &str = "/proc/self/setgroups";

/// `NamespaceUtils`: utility functions for using Linux namespaces. The C++
/// class cannot be constructed, so the port has free functions in this module.
pub struct NamespaceUtils;

/// The calls of `sandbox::Credentials` that this file needs. The C++ class is
/// not ported, and its real check forks into a new user namespace, which safe
/// std cannot do (see `lib.rs`). The real implementation takes this trait.
pub trait Credentials {
    /// `Credentials::CanCreateProcessInNewUserNS()`: whether a process can be
    /// created in a new user namespace.
    fn can_create_process_in_new_user_ns(&self) -> bool;
}

/// Whether `path` exists. This is the `base::PathExists` of the C++ code.
fn path_exists(path: &str) -> bool {
    fs::metadata(Path::new(path)).is_ok()
}

/// Calls `call` again while it fails with `EINTR`, which is `HANDLE_EINTR` of
/// the C++ code. Other errors are returned at once.
fn retry_on_interrupted<T>(mut call: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    loop {
        match call() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}

/// One `write` of `bytes`, repeated only when it fails with `EINTR`. It
/// succeeds only when that write wrote all of `bytes`: a short write is not
/// retried and is a failure.
fn write_once_retrying_interrupted<W: Write>(writer: &mut W, bytes: &[u8]) -> bool {
    match retry_on_interrupted(|| writer.write(bytes)) {
        Ok(written) => written == bytes.len(),
        Err(_) => false,
    }
}

impl NamespaceUtils {
    /// `NamespaceUtils::WriteToIdMapFile`: writes a uid or gid mapping from
    /// `id` to `id` in `map_file`, as the line `"<id> <id> 1\n"`. Returns
    /// `true` only when the whole line was written by one `write` call.
    ///
    /// The ids are printed with `%d` by `SafeSPrintf`. The argument is a
    /// `uid_t`, which is `unsigned int`, so `SafeSPrintf` prints it as an
    /// unsigned value: an id above `i32::MAX` is printed as a positive number.
    ///
    /// Returns `false` when the file cannot be opened or written.
    #[must_use]
    pub fn write_to_id_map_file(map_file: &str, id: GenericIdT) -> bool {
        let mut file = match retry_on_interrupted(|| OpenOptions::new().write(true).open(map_file))
        {
            Ok(file) => file,
            Err(_) => return false,
        };
        // `"%d %d 1\n"` of the C++ code, with unsigned ids.
        let mapping = format!("{id} {id} 1\n");
        // A single `write` call, as in the C++ code. A short write is a
        // failure.
        write_once_retrying_interrupted(&mut file, mapping.as_bytes())
    }

    /// `NamespaceUtils::KernelSupportsUnprivilegedNamespace`: whether
    /// unprivileged namespaces of the type `namespace_type` are supported.
    /// `namespace_type` must be one of the `CLONE_NEW*` values of this
    /// module.
    ///
    /// This relies on `/proc`, so it does not work from inside a sandbox.
    ///
    /// # Panics
    ///
    /// Panics (`NOTREACHED`) when `namespace_type` is not a known namespace
    /// type.
    #[must_use]
    pub fn kernel_supports_unprivileged_namespace(namespace_type: i32) -> bool {
        // As of Linux 3.8, /proc/self/ns/* files exist for all namespace
        // types. Since user namespaces were added in 3.8, it is OK to rely on
        // the existence of /proc/self/ns/*.
        if !path_exists("/proc/self/ns/user") {
            return false;
        }
        let path = match namespace_type {
            CLONE_NEWUSER => return true,
            CLONE_NEWIPC => "/proc/self/ns/ipc",
            CLONE_NEWNET => "/proc/self/ns/net",
            CLONE_NEWNS => "/proc/self/ns/mnt",
            CLONE_NEWPID => "/proc/self/ns/pid",
            CLONE_NEWUTS => "/proc/self/ns/uts",
            _ => panic!("NOTREACHED: unknown namespace type {namespace_type}"),
        };
        path_exists(path)
    }

    /// `NamespaceUtils::KernelSupportsDenySetgroups`: whether the kernel
    /// supports denying `setgroups` in a user namespace.
    #[must_use]
    pub fn kernel_supports_deny_setgroups() -> bool {
        path_exists(PROC_SELF_SETGROUPS)
    }

    /// `NamespaceUtils::DenySetgroups`: disables `setgroups()` within the
    /// current user namespace. Returns `true` only when the whole word
    /// `deny` was written by one `write` call.
    #[must_use]
    pub fn deny_setgroups() -> bool {
        let mut file =
            match retry_on_interrupted(|| OpenOptions::new().write(true).open(PROC_SELF_SETGROUPS))
            {
                Ok(file) => file,
                Err(_) => return false,
            };
        const DENY: &[u8] = b"deny";
        write_once_retrying_interrupted(&mut file, DENY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// A folder under the temporary folder, unique to one test, which is
    /// removed when the guard is dropped, also when the test panics.
    struct ScratchDir(std::path::PathBuf);

    impl ScratchDir {
        fn new() -> Self {
            let n = COUNTER.fetch_add(1, Ordering::SeqCst);
            let dir = std::env::temp_dir().join(format!(
                "sandbox-linux-s6-namespace-utils-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create the test folder");
            ScratchDir(dir)
        }

        /// A file of this folder, with the given name.
        fn path(&self, name: &str) -> std::path::PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn clone_flag_values() {
        assert_eq!(CLONE_NEWUSER, 0x1000_0000);
        assert_eq!(CLONE_NEWPID, 0x2000_0000);
        assert_eq!(CLONE_NEWNET, 0x4000_0000);
        assert_eq!(CLONE_NEWNS, 0x0002_0000);
        assert_eq!(CLONE_NEWIPC, 0x0800_0000);
        assert_eq!(CLONE_NEWUTS, 0x0400_0000);
    }

    #[test]
    fn write_to_id_map_file_writes_mapping_line() {
        let dir = ScratchDir::new();
        let path = dir.path("uid_map");
        fs::write(&path, b"").expect("create the map file");
        let path_str = path.to_str().expect("utf-8 path");
        assert!(NamespaceUtils::write_to_id_map_file(path_str, 1000));
        assert_eq!(fs::read(&path).expect("read"), b"1000 1000 1\n");
    }

    #[test]
    fn write_to_id_map_file_prints_large_ids_as_unsigned() {
        let dir = ScratchDir::new();
        let path = dir.path("gid_map");
        fs::write(&path, b"").expect("create the map file");
        let path_str = path.to_str().expect("utf-8 path");
        // The ids are `unsigned int` in C++, and SafeSPrintf's `%d` prints an
        // unsigned argument without a sign (`Arg(unsigned int)` is `UINT`).
        assert!(NamespaceUtils::write_to_id_map_file(path_str, u32::MAX));
        assert_eq!(fs::read(&path).expect("read"), b"4294967295 4294967295 1\n");
    }

    #[test]
    fn write_to_id_map_file_fails_for_missing_file() {
        let dir = ScratchDir::new();
        let path = dir.path("missing_map");
        let path_str = path.to_str().expect("utf-8 path");
        assert!(!NamespaceUtils::write_to_id_map_file(path_str, 5));
        assert!(!path.exists());
    }

    /// A `Credentials` whose answer is fixed.
    struct FakeCredentials {
        can_create_process_in_new_user_ns: bool,
    }

    impl Credentials for FakeCredentials {
        fn can_create_process_in_new_user_ns(&self) -> bool {
            self.can_create_process_in_new_user_ns
        }
    }

    /// The assertion of `NamespaceUtils.KernelSupportsUnprivilegedNamespace`:
    /// when a process can be created in a new user namespace, the kernel
    /// supports unprivileged user namespaces. The converse is not required,
    /// because creating a user namespace can fail for other reasons.
    fn check_kernel_supports_unprivileged_namespace(credentials: &dyn Credentials) {
        let can_create_user_ns = credentials.can_create_process_in_new_user_ns();
        let supports_user_ns =
            NamespaceUtils::kernel_supports_unprivileged_namespace(CLONE_NEWUSER);
        if can_create_user_ns {
            assert!(supports_user_ns);
        }
    }

    #[test]
    fn kernel_supports_unprivileged_namespace_when_creation_is_possible() {
        let credentials = FakeCredentials {
            can_create_process_in_new_user_ns: true,
        };
        check_kernel_supports_unprivileged_namespace(&credentials);
    }

    #[test]
    fn kernel_supports_unprivileged_namespace_when_creation_is_not_possible() {
        let credentials = FakeCredentials {
            can_create_process_in_new_user_ns: false,
        };
        check_kernel_supports_unprivileged_namespace(&credentials);
        // The other namespace types are queried without a panic.
        for namespace_type in [
            CLONE_NEWIPC,
            CLONE_NEWNET,
            CLONE_NEWNS,
            CLONE_NEWPID,
            CLONE_NEWUSER,
            CLONE_NEWUTS,
        ] {
            let _ = NamespaceUtils::kernel_supports_unprivileged_namespace(namespace_type);
        }
    }

    /// A writer that fails or writes as scripted, and counts its calls.
    struct ScriptedWriter {
        script: std::collections::VecDeque<Result<usize, io::ErrorKind>>,
        calls: usize,
        written: Vec<u8>,
    }

    impl Write for ScriptedWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.calls += 1;
            match self.script.pop_front() {
                Some(Ok(n)) => {
                    self.written.extend_from_slice(&buf[..n.min(buf.len())]);
                    Ok(n)
                }
                Some(Err(kind)) => Err(io::Error::from(kind)),
                None => panic!("the writer was called more often than scripted"),
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn retry_on_interrupted_repeats_only_interrupted_calls() {
        let mut results = std::collections::VecDeque::from([
            Err(io::ErrorKind::Interrupted),
            Err(io::ErrorKind::Interrupted),
            Ok(7usize),
        ]);
        let mut calls = 0;
        let result = retry_on_interrupted(|| {
            calls += 1;
            match results.pop_front() {
                Some(Ok(n)) => Ok(n),
                Some(Err(kind)) => Err(io::Error::from(kind)),
                None => panic!("called more often than scripted"),
            }
        });
        assert_eq!(result.expect("the third call succeeds"), 7);
        assert_eq!(calls, 3);
    }

    #[test]
    fn retry_on_interrupted_returns_other_errors_at_once() {
        let mut calls = 0;
        let result: io::Result<()> = retry_on_interrupted(|| {
            calls += 1;
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        });
        assert_eq!(
            result.expect_err("the error is returned").kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(calls, 1);
    }

    #[test]
    fn write_once_retries_eintr_and_accepts_a_whole_write() {
        let mut writer = ScriptedWriter {
            script: [Err(io::ErrorKind::Interrupted), Ok(4)].into(),
            calls: 0,
            written: Vec::new(),
        };
        assert!(write_once_retrying_interrupted(&mut writer, b"deny"));
        assert_eq!(writer.calls, 2);
        assert_eq!(writer.written, b"deny");
    }

    #[test]
    fn write_once_does_not_retry_a_short_write() {
        let mut writer = ScriptedWriter {
            script: [Ok(3)].into(),
            calls: 0,
            written: Vec::new(),
        };
        assert!(!write_once_retrying_interrupted(&mut writer, b"deny"));
        assert_eq!(writer.calls, 1);
        assert_eq!(writer.written, b"den");
    }

    #[test]
    fn write_once_fails_for_a_write_error() {
        let mut writer = ScriptedWriter {
            script: [Err(io::ErrorKind::BrokenPipe)].into(),
            calls: 0,
            written: Vec::new(),
        };
        assert!(!write_once_retrying_interrupted(&mut writer, b"deny"));
        assert_eq!(writer.calls, 1);
    }
}
