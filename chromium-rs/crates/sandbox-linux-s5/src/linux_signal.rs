// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/system_headers/linux_signal.h`.
//!
//! The Linux signal numbers and flags differ on MIPS from the other
//! architectures, so each set of constants is chosen by the target. The C++
//! header checks each value against `<signal.h>` with `static_assert`. The
//! values for x86_64 were compared with `<signal.h>` on the build machine. The
//! MIPS values were taken from the C++ text and were not compared.
//!
//! Other targets do not compile, as the C++ header gives `#error` there.

#[cfg(not(any(
    target_arch = "x86",
    target_arch = "x86_64",
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "mips",
    target_arch = "mips64"
)))]
compile_error!("Unsupported platform");

#[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
mod numbers {
    pub const LINUX_SIGHUP: i32 = 1;
    pub const LINUX_SIGINT: i32 = 2;
    pub const LINUX_SIGQUIT: i32 = 3;
    pub const LINUX_SIGABRT: i32 = 6;
    pub const LINUX_SIGBUS: i32 = 7;
    pub const LINUX_SIGUSR1: i32 = 10;
    pub const LINUX_SIGSEGV: i32 = 11;
    pub const LINUX_SIGUSR2: i32 = 12;
    pub const LINUX_SIGPIPE: i32 = 13;
    pub const LINUX_SIGTERM: i32 = 15;
    pub const LINUX_SIGCHLD: i32 = 17;
    pub const LINUX_SIGSYS: i32 = 31;

    pub const LINUX_SIG_BLOCK: i32 = 0;
    pub const LINUX_SIG_UNBLOCK: i32 = 1;

    pub const LINUX_SA_SIGINFO: u32 = 4;
    pub const LINUX_SA_NODEFER: u32 = 0x4000_0000;
    pub const LINUX_SA_RESTART: u32 = 0x1000_0000;
}

#[cfg(any(target_arch = "mips", target_arch = "mips64"))]
mod numbers {
    pub const LINUX_SIGHUP: i32 = 1;
    pub const LINUX_SIGINT: i32 = 2;
    pub const LINUX_SIGQUIT: i32 = 3;
    pub const LINUX_SIGABRT: i32 = 6;
    pub const LINUX_SIGBUS: i32 = 10;
    pub const LINUX_SIGSEGV: i32 = 11;
    pub const LINUX_SIGSYS: i32 = 12;
    pub const LINUX_SIGPIPE: i32 = 13;
    pub const LINUX_SIGTERM: i32 = 15;
    pub const LINUX_SIGUSR1: i32 = 16;
    pub const LINUX_SIGUSR2: i32 = 17;
    pub const LINUX_SIGCHLD: i32 = 18;

    pub const LINUX_SIG_BLOCK: i32 = 1;
    pub const LINUX_SIG_UNBLOCK: i32 = 2;

    pub const LINUX_SA_SIGINFO: u32 = 0x0000_0008;
    pub const LINUX_SA_NODEFER: u32 = 0x4000_0000;
    pub const LINUX_SA_RESTART: u32 = 0x1000_0000;
}

pub use numbers::*;

/// `LINUX_SIG_DFL`: the handler address that means the default action.
pub const LINUX_SIG_DFL: usize = 0;

/// `_NSIG_WORDS` of the MIPS 32-bit signal set, which is an array of `unsigned
/// long`.
#[cfg(all(target_arch = "mips", target_pointer_width = "32"))]
pub const LINUX_NSIG_WORDS: usize = 4;

/// `_NSIG_WORDS` of the MIPS 64-bit signal set.
#[cfg(all(
    any(target_arch = "mips", target_arch = "mips64"),
    target_pointer_width = "64"
))]
pub const LINUX_NSIG_WORDS: usize = 2;

/// `LinuxSigSet`: the signal mask of the kernel. On MIPS it is an array of
/// `unsigned long` words.
#[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
pub type LinuxSigSet = u64;

/// `LinuxSigSet` on 32-bit MIPS.
#[cfg(all(target_arch = "mips", target_pointer_width = "32"))]
pub type LinuxSigSet = [u32; LINUX_NSIG_WORDS];

/// `LinuxSigSet` on 64-bit MIPS.
#[cfg(all(
    any(target_arch = "mips", target_arch = "mips64"),
    target_pointer_width = "64"
))]
pub type LinuxSigSet = [u64; LINUX_NSIG_WORDS];

/// The fields of `siginfo_t` that the sandbox reads. The C++ type is the whole
/// C structure `siginfo_t`. The other fields are not in this port.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinuxSigInfo {
    /// `si_pid`: the process that sent the signal or that changed state.
    pub si_pid: i32,
    /// `si_code`: for `SIGCHLD`, `CLD_EXITED` and the other states.
    pub si_code: i32,
    /// `si_status`: the exit status or the signal number.
    pub si_status: i32,
}

/// `struct LinuxSigAction` on MIPS, where the flags come first.
#[cfg(any(target_arch = "mips", target_arch = "mips64"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinuxSigAction {
    pub sa_flags: u32,
    /// `kernel_handler`: the handler address. `LINUX_SIG_DFL` is 0.
    pub kernel_handler: usize,
    pub sa_mask: LinuxSigSet,
}

/// `struct LinuxSigAction` on the other architectures.
#[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinuxSigAction {
    /// `kernel_handler`: the handler address. `LINUX_SIG_DFL` is 0.
    pub kernel_handler: usize,
    pub sa_flags: u32,
    /// `sa_restorer`: the address of the restorer function.
    pub sa_restorer: usize,
    pub sa_mask: LinuxSigSet,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_match_the_linux_values() {
        // On x86_64 and the other non-MIPS targets.
        #[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
        {
            assert_eq!(LINUX_SIGCHLD, 17);
            assert_eq!(LINUX_SIGSYS, 31);
            assert_eq!(LINUX_SIG_UNBLOCK, 1);
            assert_eq!(LINUX_SA_SIGINFO, 4);
            assert_eq!(LINUX_SA_NODEFER, 0x4000_0000);
            assert_eq!(LINUX_SA_RESTART, 0x1000_0000);
        }
        // On MIPS.
        #[cfg(any(target_arch = "mips", target_arch = "mips64"))]
        {
            assert_eq!(LINUX_SIGCHLD, 18);
            assert_eq!(LINUX_SIGSYS, 12);
            assert_eq!(LINUX_SIG_UNBLOCK, 2);
            assert_eq!(LINUX_SA_SIGINFO, 8);
        }
        assert_eq!(LINUX_SIGHUP, 1);
        assert_eq!(LINUX_SIG_DFL, 0);
    }

    #[test]
    fn sig_set_has_the_kernel_size() {
        #[cfg(not(any(target_arch = "mips", target_arch = "mips64")))]
        assert_eq!(size_of::<LinuxSigSet>(), 8);
    }
}
