// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/services/yama.h` and `sandbox/linux/services/yama.cc`.
//!
//! Yama is a Linux security module that restricts `ptrace()`. The C++ calls
//! `prctl()`, `access()`, `open()` and `read()` directly. Safe Rust with std
//! has none of these, so they are the calls of [`YamaSystem`], which the caller
//! supplies. All the logic around them is here.

use sandbox_linux_s6::linux_prctl::{PR_SET_PTRACER, PR_SET_PTRACER_ANY};

/// `kProcfsKernelSysPath` of `yama.cc`: the directory that `access()` checks.
pub const PROC_SYS_KERNEL_DIR: &str = "/proc/sys/kernel/";

/// `kPtraceScopePath` of `yama.cc`: the file that holds the Yama scope, which
/// a [`YamaSystem`] reads.
pub const PTRACE_SCOPE_PATH: &str = "/proc/sys/kernel/yama/ptrace_scope";

/// `Yama::STATUS_KNOWN`: the status could be read.
pub const STATUS_KNOWN: i32 = 1 << 0;
/// `Yama::STATUS_PRESENT`: Yama is present in the kernel.
pub const STATUS_PRESENT: i32 = 1 << 1;
/// `Yama::STATUS_ENFORCING`: Yama is enforcing for the machine.
pub const STATUS_ENFORCING: i32 = 1 << 2;
/// `Yama::STATUS_STRICT_ENFORCING`: mode 2 or mode 3 of Yama. Ptrace could be
/// entirely denied, or restricted to `CAP_SYS_PTRACE` and `PTRACE_TRACEME`.
pub const STATUS_STRICT_ENFORCING: i32 = 1 << 3;

/// `ENOENT`, `EPERM`, `EINVAL` and `ENOSYS` in the generic Linux numbering,
/// which is the numbering of `asm-generic/errno-base.h` and `errno.h`.
const ENOENT: i32 = 2;
const EINVAL: i32 = 22;
const ENOSYS: i32 = 38;

/// The result of opening `/proc/sys/kernel/yama/ptrace_scope` and reading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtraceScopeFile {
    /// `open()` failed with this errno.
    OpenFailed(i32),
    /// `open()` worked, and `read()` of one byte returned this: the number of
    /// bytes read, and the byte. `Err` is the errno of a failed `read()`.
    Read(Result<(usize, u8), i32>),
}

/// The operating system calls that Yama needs. The caller supplies them, as
/// the C++ calls the kernel.
pub trait YamaSystem {
    /// `prctl(option, arg)`. Returns `Ok(())` if the call returned 0, and the
    /// errno otherwise.
    fn prctl(&self, option: i32, arg: u64) -> Result<(), i32>;

    /// `access(PROC_SYS_KERNEL_DIR, F_OK) == 0`.
    fn can_access_procfs_kernel_dir(&self) -> bool;

    /// Opens `PTRACE_SCOPE_PATH` read only and reads one byte from it.
    fn read_ptrace_scope(&self) -> PtraceScopeFile;
}

/// `sandbox::Yama`. The C++ class has no instances, so this type has none
/// either.
pub struct Yama(());

/// `SetYamaPtracersRestriction`: enables or disables the Yama ptracers
/// restrictions. Returns false if Yama is not present on this kernel.
///
/// # Panics
///
/// Panics if `prctl` fails with an errno other than `ENOSYS` or `EINVAL`,
/// as the C++ `CHECK` does.
fn set_yama_ptracers_restriction(sys: &dyn YamaSystem, enable_restrictions: bool) -> bool {
    let set_ptracer_arg = if enable_restrictions {
        0
    } else {
        PR_SET_PTRACER_ANY
    };

    match sys.prctl(PR_SET_PTRACER, set_ptracer_arg) {
        Ok(()) => true,
        Err(prctl_errno) => {
            // ENOSYS or EINVAL means Yama is not in the current kernel.
            assert!(
                ENOSYS == prctl_errno || EINVAL == prctl_errno,
                "prctl(PR_SET_PTRACER) failed with errno {prctl_errno}"
            );
            false
        }
    }
}

/// `CanAccessProcFS`: whether `/proc/sys/kernel/` can be accessed.
fn can_access_proc_fs(sys: &dyn YamaSystem) -> bool {
    sys.can_access_procfs_kernel_dir()
}

impl Yama {
    /// `Yama::RestrictPtracersToAncestors`: restricts who can `ptrace()` the
    /// current process to its ancestors. If this returns true, Yama is
    /// available on this kernel. Yama may not be enforcing at this time.
    pub fn restrict_ptracers_to_ancestors(sys: &dyn YamaSystem) -> bool {
        set_yama_ptracers_restriction(sys, true)
    }

    /// `Yama::DisableYamaRestrictions`: disables the Yama restrictions for the
    /// current process. This fails if Yama is not available on this kernel.
    /// The C++ says this is meant for testing only.
    pub fn disable_yama_restrictions(sys: &dyn YamaSystem) -> bool {
        set_yama_ptracers_restriction(sys, false)
    }

    /// `Yama::GetStatus`: the status of Yama for the machine, as a bitmask of
    /// the `STATUS_` constants. Returns 0 if `/proc/sys/kernel/` cannot be
    /// accessed.
    ///
    /// # Panics
    ///
    /// Panics if the `read()` of `ptrace_scope` does not return one byte, as
    /// the C++ `PCHECK` does, and if the value of the file is not `0` to `3`,
    /// as the C++ `NOTREACHED` does.
    pub fn get_status(sys: &dyn YamaSystem) -> i32 {
        if !can_access_proc_fs(sys) {
            return 0;
        }

        let (num_read, yama_scope_value) = match sys.read_ptrace_scope() {
            PtraceScopeFile::OpenFailed(open_errno) => {
                // The C++ DCHECKs this errno. The status is known, and Yama is
                // not present.
                debug_assert_eq!(ENOENT, open_errno);
                return STATUS_KNOWN;
            }
            PtraceScopeFile::Read(Ok(result)) => result,
            PtraceScopeFile::Read(Err(read_errno)) => {
                panic!("read of ptrace_scope failed with errno {read_errno}")
            }
        };
        assert_eq!(1, num_read, "read of ptrace_scope did not return one byte");

        match yama_scope_value {
            b'0' => STATUS_KNOWN | STATUS_PRESENT,
            b'1' => STATUS_KNOWN | STATUS_PRESENT | STATUS_ENFORCING,
            b'2' | b'3' => {
                STATUS_KNOWN | STATUS_PRESENT | STATUS_ENFORCING | STATUS_STRICT_ENFORCING
            }
            other => panic!("unexpected value {other} of ptrace_scope"),
        }
    }

    /// `Yama::IsPresent`: whether `STATUS_PRESENT` is in [`Yama::get_status`].
    pub fn is_present(sys: &dyn YamaSystem) -> bool {
        Self::get_status(sys) & STATUS_PRESENT != 0
    }

    /// `Yama::IsEnforcing`: whether `STATUS_ENFORCING` is in
    /// [`Yama::get_status`].
    pub fn is_enforcing(sys: &dyn YamaSystem) -> bool {
        Self::get_status(sys) & STATUS_ENFORCING != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A fake kernel. It records the `prctl` calls and answers the other calls
    /// with the values it is given.
    struct FakeYama {
        prctl_result: Result<(), i32>,
        procfs_accessible: bool,
        ptrace_scope: PtraceScopeFile,
        prctl_calls: Cell<Vec<(i32, u64)>>,
    }

    impl FakeYama {
        fn new(ptrace_scope: PtraceScopeFile) -> Self {
            Self {
                prctl_result: Ok(()),
                procfs_accessible: true,
                ptrace_scope,
                prctl_calls: Cell::new(Vec::new()),
            }
        }

        fn with_scope_byte(byte: u8) -> Self {
            Self::new(PtraceScopeFile::Read(Ok((1, byte))))
        }
    }

    impl YamaSystem for FakeYama {
        fn prctl(&self, option: i32, arg: u64) -> Result<(), i32> {
            let mut calls = self.prctl_calls.take();
            calls.push((option, arg));
            self.prctl_calls.set(calls);
            self.prctl_result
        }

        fn can_access_procfs_kernel_dir(&self) -> bool {
            self.procfs_accessible
        }

        fn read_ptrace_scope(&self) -> PtraceScopeFile {
            self.ptrace_scope
        }
    }

    /// The kernel of the machine that runs the tests, read with std. It is the
    /// port of `Yama.GetStatus`, which checks the real machine. `prctl` needs
    /// libc, and `get_status` does not call it.
    struct MachineYama;

    impl YamaSystem for MachineYama {
        fn prctl(&self, _option: i32, _arg: u64) -> Result<(), i32> {
            Err(ENOSYS)
        }

        fn can_access_procfs_kernel_dir(&self) -> bool {
            std::fs::metadata(PROC_SYS_KERNEL_DIR).is_ok()
        }

        fn read_ptrace_scope(&self) -> PtraceScopeFile {
            use std::io::Read;
            let mut file = match std::fs::File::open(PTRACE_SCOPE_PATH) {
                Ok(file) => file,
                Err(error) => {
                    return PtraceScopeFile::OpenFailed(error.raw_os_error().unwrap_or(0));
                }
            };
            let mut byte = [0u8; 1];
            match file.read(&mut byte) {
                Ok(num_read) => PtraceScopeFile::Read(Ok((num_read, byte[0]))),
                Err(error) => PtraceScopeFile::Read(Err(error.raw_os_error().unwrap_or(0))),
            }
        }
    }

    #[test]
    fn get_status_of_the_machine_is_consistent() {
        let sys = MachineYama;
        let status1 = Yama::get_status(&sys);
        assert!((0..=15).contains(&status1), "not a bitmask: {status1}");
        assert_eq!(status1, Yama::get_status(&sys));
        assert_ne!(STATUS_KNOWN & status1, 0, "the status is not known");
        if status1 & STATUS_STRICT_ENFORCING != 0 {
            assert_ne!(status1 & STATUS_ENFORCING, 0);
        }
        if status1 & STATUS_ENFORCING != 0 {
            assert_ne!(status1 & STATUS_PRESENT, 0);
        }
        assert_eq!(Yama::is_enforcing(&sys), status1 & STATUS_ENFORCING != 0);
        assert_eq!(Yama::is_present(&sys), status1 & STATUS_PRESENT != 0);
    }

    #[test]
    fn status_bits_have_the_cpp_values() {
        assert_eq!(STATUS_KNOWN, 1);
        assert_eq!(STATUS_PRESENT, 2);
        assert_eq!(STATUS_ENFORCING, 4);
        assert_eq!(STATUS_STRICT_ENFORCING, 8);
    }

    #[test]
    fn get_status_maps_each_scope_value() {
        let cases = [
            (b'0', STATUS_KNOWN | STATUS_PRESENT),
            (b'1', STATUS_KNOWN | STATUS_PRESENT | STATUS_ENFORCING),
            (
                b'2',
                STATUS_KNOWN | STATUS_PRESENT | STATUS_ENFORCING | STATUS_STRICT_ENFORCING,
            ),
            (
                b'3',
                STATUS_KNOWN | STATUS_PRESENT | STATUS_ENFORCING | STATUS_STRICT_ENFORCING,
            ),
        ];
        for (byte, expected) in cases {
            let sys = FakeYama::with_scope_byte(byte);
            assert_eq!(Yama::get_status(&sys), expected, "scope byte {byte}");
        }
    }

    #[test]
    fn get_status_is_zero_without_procfs_access() {
        let mut sys = FakeYama::with_scope_byte(b'1');
        sys.procfs_accessible = false;
        assert_eq!(Yama::get_status(&sys), 0);
    }

    #[test]
    fn get_status_is_known_and_not_present_when_the_file_is_missing() {
        let sys = FakeYama::new(PtraceScopeFile::OpenFailed(ENOENT));
        assert_eq!(Yama::get_status(&sys), STATUS_KNOWN);
        assert!(!Yama::is_present(&sys));
        assert!(!Yama::is_enforcing(&sys));
    }

    #[test]
    #[should_panic(expected = "read of ptrace_scope failed")]
    fn get_status_panics_when_read_fails() {
        let sys = FakeYama::new(PtraceScopeFile::Read(Err(5)));
        Yama::get_status(&sys);
    }

    #[test]
    #[should_panic(expected = "did not return one byte")]
    fn get_status_panics_when_read_returns_no_byte() {
        let sys = FakeYama::new(PtraceScopeFile::Read(Ok((0, b'1'))));
        Yama::get_status(&sys);
    }

    #[test]
    #[should_panic(expected = "unexpected value")]
    fn get_status_panics_on_an_unknown_scope_value() {
        let sys = FakeYama::with_scope_byte(b'7');
        Yama::get_status(&sys);
    }

    #[test]
    fn helpers_agree_with_the_status_bits() {
        for byte in *b"0123" {
            let sys = FakeYama::with_scope_byte(byte);
            let status = Yama::get_status(&sys);
            assert_eq!(Yama::is_present(&sys), status & STATUS_PRESENT != 0);
            assert_eq!(Yama::is_enforcing(&sys), status & STATUS_ENFORCING != 0);
        }
    }

    #[test]
    fn restrict_sets_the_ptracer_to_none() {
        let sys = FakeYama::with_scope_byte(b'1');
        assert!(Yama::restrict_ptracers_to_ancestors(&sys));
        assert_eq!(sys.prctl_calls.take(), vec![(PR_SET_PTRACER, 0)]);
    }

    #[test]
    fn disable_sets_the_ptracer_to_any() {
        let sys = FakeYama::with_scope_byte(b'1');
        assert!(Yama::disable_yama_restrictions(&sys));
        assert_eq!(
            sys.prctl_calls.take(),
            vec![(PR_SET_PTRACER, PR_SET_PTRACER_ANY)]
        );
    }

    #[test]
    fn restrict_reports_false_when_yama_is_not_in_the_kernel() {
        for errno in [ENOSYS, EINVAL] {
            let mut sys = FakeYama::with_scope_byte(b'0');
            sys.prctl_result = Err(errno);
            assert!(!Yama::restrict_ptracers_to_ancestors(&sys));
            assert!(!Yama::disable_yama_restrictions(&sys));
        }
    }

    #[test]
    #[should_panic(expected = "prctl(PR_SET_PTRACER) failed")]
    fn restrict_panics_on_another_errno() {
        let mut sys = FakeYama::with_scope_byte(b'0');
        sys.prctl_result = Err(1);
        Yama::restrict_ptracers_to_ancestors(&sys);
    }
}
