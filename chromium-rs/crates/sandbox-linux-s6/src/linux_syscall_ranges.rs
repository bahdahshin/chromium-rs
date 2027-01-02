// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/bpf_dsl/linux_syscall_ranges.h`.
//!
//! The ranges of system call numbers, for the architectures whose ranges are
//! fixed in the header: x86_64, x86 and 32-bit ARM with EABI. The MIPS and
//! AArch64 ranges depend on kernel headers that are not in this port, so they
//! are not defined here. The C++ `#error` for other architectures becomes a
//! compile error.

#[cfg(any(target_arch = "x86_64", target_arch = "x86"))]
mod arch {
    /// First valid system call number.
    pub const MIN_SYSCALL: u32 = 0;
    /// Last valid public system call number.
    pub const MAX_PUBLIC_SYSCALL: u32 = 1024;
    /// Last valid system call number.
    pub const MAX_SYSCALL: u32 = MAX_PUBLIC_SYSCALL;
}

#[cfg(target_arch = "arm")]
mod arch {
    /// First valid system call number.
    pub const MIN_SYSCALL: u32 = 0;
    /// Last valid public system call number.
    pub const MAX_PUBLIC_SYSCALL: u32 = MIN_SYSCALL + 1024;
    /// First ARM private system call number.
    pub const MIN_PRIVATE_SYSCALL: u32 = 0xf0000;
    /// Last ARM private system call number.
    pub const MAX_PRIVATE_SYSCALL: u32 = MIN_PRIVATE_SYSCALL + 16;
    /// First system call private to the kernel (the ghost syscall).
    pub const MIN_GHOST_SYSCALL: u32 = MIN_PRIVATE_SYSCALL + 0xfff0;
    /// Last system call number.
    pub const MAX_SYSCALL: u32 = MIN_GHOST_SYSCALL + 4;
}

pub use arch::*;
