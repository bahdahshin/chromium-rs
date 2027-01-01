// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/system_headers/linux_seccomp.h`.
//!
//! The C++ header defines each constant only when the system headers do not
//! have it. The values are the ones the header gives, which are the values of
//! the Linux kernel ABI. The seccomp structures have the layout of the kernel
//! structures and are `repr(C)`.
//!
//! The `SECCOMP_IOCTL_*` numbers use the Linux `_IOC` encoding. The port
//! computes them with [`ioc`] from the same direction, type and size as the C
//! macros, and the tests check them against the values a C compiler gives.

use std::mem::size_of;

// For audit.h.
pub const EM_ARM: u32 = 40;
pub const EM_386: u32 = 3;
pub const EM_X86_64: u32 = 62;
pub const EM_MIPS: u32 = 8;
pub const EM_AARCH64: u32 = 183;

/// `__AUDIT_ARCH_64BIT`.
pub const AUDIT_ARCH_64BIT: u32 = 0x8000_0000;
/// `__AUDIT_ARCH_LE`.
pub const AUDIT_ARCH_LE: u32 = 0x4000_0000;

pub const AUDIT_ARCH_ARM: u32 = EM_ARM | AUDIT_ARCH_LE;
pub const AUDIT_ARCH_I386: u32 = EM_386 | AUDIT_ARCH_LE;
pub const AUDIT_ARCH_X86_64: u32 = EM_X86_64 | AUDIT_ARCH_64BIT | AUDIT_ARCH_LE;
pub const AUDIT_ARCH_MIPSEL: u32 = EM_MIPS | AUDIT_ARCH_LE;
pub const AUDIT_ARCH_MIPSEL64: u32 = EM_MIPS | AUDIT_ARCH_64BIT | AUDIT_ARCH_LE;
pub const AUDIT_ARCH_AARCH64: u32 = EM_AARCH64 | AUDIT_ARCH_64BIT | AUDIT_ARCH_LE;

// For prctl.h.
pub const PR_SET_SECCOMP: i32 = 22;
pub const PR_GET_SECCOMP: i32 = 21;
pub const PR_SET_NO_NEW_PRIVS: i32 = 38;
pub const PR_GET_NO_NEW_PRIVS: i32 = 39;
pub const PR_SET_SPECULATION_CTRL: i32 = 53;
pub const PR_GET_SPECULATION_CTRL: i32 = 52;
pub const PR_SPEC_INDIRECT_BRANCH: u32 = 1;
pub const PR_SPEC_PRCTL: u32 = 1 << 0;
pub const PR_SPEC_FORCE_DISABLE: u32 = 1 << 3;

/// `IPC_64`.
pub const IPC_64: u32 = 0x0100;

// In order to build with older tool chains, the C++ avoids including
// `<linux/seccomp.h>` and defines the kernel ABI itself.
pub const SECCOMP_MODE_DISABLED: u32 = 0;
pub const SECCOMP_MODE_STRICT: u32 = 1;
/// The C++ comment says "User user-supplied filter".
pub const SECCOMP_MODE_FILTER: u32 = 2;

pub const SECCOMP_SET_MODE_STRICT: u32 = 0;
pub const SECCOMP_SET_MODE_FILTER: u32 = 1;
pub const SECCOMP_GET_NOTIF_SIZES: u32 = 3;

pub const SECCOMP_FILTER_FLAG_TSYNC: u32 = 1;
pub const SECCOMP_FILTER_FLAG_SPEC_ALLOW: u32 = 1 << 2;
pub const SECCOMP_FILTER_FLAG_NEW_LISTENER: u32 = 1 << 3;
pub const SECCOMP_FILTER_FLAG_TSYNC_ESRCH: u32 = 1 << 4;

pub const SECCOMP_ADDFD_FLAG_SETFD: u32 = 1 << 0;

/// `struct arch_seccomp_data`. In the future, if fields are added to these
/// structs and then accessed, they might be out of bounds on an older kernel.
/// Before a field is added, the C++ comment asks for a note that it may be
/// unsafe to access it on older kernels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArchSeccompData {
    pub nr: i32,
    pub arch: u32,
    pub instruction_pointer: u64,
    pub args: [u64; 6],
}

/// `struct seccomp_notif_sizes`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeccompNotifSizes {
    pub seccomp_notif: u16,
    pub seccomp_notif_resp: u16,
    pub seccomp_data: u16,
}

/// `struct seccomp_notif`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeccompNotif {
    pub id: u64,
    pub pid: u32,
    pub flags: u32,
    pub data: ArchSeccompData,
}

/// `struct seccomp_notif_resp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeccompNotifResp {
    pub id: u64,
    pub val: i64,
    pub error: i32,
    pub flags: u32,
}

/// `struct seccomp_notif_addfd`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeccompNotifAddfd {
    pub id: u64,
    pub flags: u32,
    pub srcfd: u32,
    pub newfd: u32,
    pub newfd_flags: u32,
}

// Return values supported for BPF filter programs. The "illegal"
// SECCOMP_RET_INVALID is not supported by the kernel. It should only be used
// internally, and would result in the kernel killing the process.
//
// The C++ header has these values in its `#ifndef SECCOMP_RET_KILL` branch.
// Without system headers, that branch is the one taken.
pub const SECCOMP_RET_KILL: u32 = 0x0000_0000;
pub const SECCOMP_RET_INVALID: u32 = 0x0001_0000;
pub const SECCOMP_RET_TRAP: u32 = 0x0003_0000;
pub const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
pub const SECCOMP_RET_USER_NOTIF: u32 = 0x7fc0_0000;
pub const SECCOMP_RET_TRACE: u32 = 0x7ff0_0000;
pub const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
pub const SECCOMP_RET_ACTION: u32 = 0xffff_0000;
pub const SECCOMP_RET_DATA: u32 = 0x0000_ffff;

/// `SECCOMP_IOC_MAGIC`: the character `'!'`.
pub const SECCOMP_IOC_MAGIC: u32 = b'!' as u32;

/// The `_IOC` encoding of Linux: the direction in the top two bits, then the
/// size of the argument (14 bits), the type and the number. `dir` is 0 for
/// `_IO`, 1 for `_IOW`, 2 for `_IOR` and 3 for `_IOWR`.
pub const fn ioc(dir: u32, ioc_type: u32, nr: u32, size: usize) -> u32 {
    (dir << 30) | ((size as u32) << 16) | (ioc_type << 8) | nr
}

/// `SECCOMP_IO(nr)`.
pub const fn seccomp_io(nr: u32) -> u32 {
    ioc(0, SECCOMP_IOC_MAGIC, nr, 0)
}

/// `SECCOMP_IOR(nr, type)`, with `size` the size of `type`.
pub const fn seccomp_ior(nr: u32, size: usize) -> u32 {
    ioc(2, SECCOMP_IOC_MAGIC, nr, size)
}

/// `SECCOMP_IOW(nr, type)`, with `size` the size of `type`.
pub const fn seccomp_iow(nr: u32, size: usize) -> u32 {
    ioc(1, SECCOMP_IOC_MAGIC, nr, size)
}

/// `SECCOMP_IOWR(nr, type)`, with `size` the size of `type`.
pub const fn seccomp_iowr(nr: u32, size: usize) -> u32 {
    ioc(3, SECCOMP_IOC_MAGIC, nr, size)
}

/// `SECCOMP_IOCTL_NOTIF_RECV`.
pub const SECCOMP_IOCTL_NOTIF_RECV: u32 = seccomp_iowr(0, size_of::<SeccompNotif>());
/// `SECCOMP_IOCTL_NOTIF_SEND`.
pub const SECCOMP_IOCTL_NOTIF_SEND: u32 = seccomp_iowr(1, size_of::<SeccompNotifResp>());
/// `SECCOMP_IOCTL_NOTIF_ID_VALID`. The C++ comment says that this is an `_IOR`
/// number, which is kept for the kernels that expect it.
pub const SECCOMP_IOCTL_NOTIF_ID_VALID: u32 = seccomp_ior(2, size_of::<u64>());
/// `SECCOMP_IOCTL_NOTIF_ADDFD`. On success, the return value is the fd number
/// of the remote process.
pub const SECCOMP_IOCTL_NOTIF_ADDFD: u32 = seccomp_iow(3, size_of::<SeccompNotifAddfd>());

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn structure_sizes_match_the_kernel_layout() {
        assert_eq!(size_of::<ArchSeccompData>(), 64);
        assert_eq!(size_of::<SeccompNotif>(), 80);
        assert_eq!(size_of::<SeccompNotifResp>(), 24);
        assert_eq!(size_of::<SeccompNotifAddfd>(), 24);
        assert_eq!(size_of::<SeccompNotifSizes>(), 6);
    }

    #[test]
    fn arch_seccomp_data_offsets() {
        assert_eq!(offset_of!(ArchSeccompData, nr), 0);
        assert_eq!(offset_of!(ArchSeccompData, arch), 4);
        assert_eq!(offset_of!(ArchSeccompData, instruction_pointer), 8);
        assert_eq!(offset_of!(ArchSeccompData, args), 16);
    }

    #[test]
    fn audit_arch_values() {
        assert_eq!(AUDIT_ARCH_ARM, 0x4000_0028);
        assert_eq!(AUDIT_ARCH_I386, 0x4000_0003);
        assert_eq!(AUDIT_ARCH_X86_64, 0xc000_003e);
        assert_eq!(AUDIT_ARCH_MIPSEL, 0x4000_0008);
        assert_eq!(AUDIT_ARCH_MIPSEL64, 0xc000_0008);
        assert_eq!(AUDIT_ARCH_AARCH64, 0xc000_00b7);
    }

    #[test]
    fn prctl_and_ipc_values() {
        assert_eq!(IPC_64, 0x100);
        assert_eq!(PR_SET_SPECULATION_CTRL, 53);
        assert_eq!(PR_GET_SPECULATION_CTRL, 52);
        assert_eq!(PR_SPEC_INDIRECT_BRANCH, 1);
        assert_eq!(PR_SPEC_FORCE_DISABLE, 8);
        assert_eq!(SECCOMP_ADDFD_FLAG_SETFD, 1);
    }

    #[test]
    fn ioctl_numbers_match_the_c_macros() {
        // Compiled with the C macros of the C++ header, on x86_64 Linux.
        assert_eq!(SECCOMP_IOCTL_NOTIF_RECV, 0xc050_2100);
        assert_eq!(SECCOMP_IOCTL_NOTIF_SEND, 0xc018_2101);
        assert_eq!(SECCOMP_IOCTL_NOTIF_ID_VALID, 0x8008_2102);
        assert_eq!(SECCOMP_IOCTL_NOTIF_ADDFD, 0x4018_2103);
    }

    #[test]
    fn ret_values_and_modes() {
        assert_eq!(SECCOMP_RET_KILL, 0);
        assert_eq!(SECCOMP_RET_INVALID, 0x0001_0000);
        assert_eq!(SECCOMP_RET_ALLOW, 0x7fff_0000);
        assert_eq!(SECCOMP_RET_ACTION & SECCOMP_RET_DATA, 0);
        assert_eq!(SECCOMP_MODE_FILTER, 2);
        assert_eq!(SECCOMP_SET_MODE_FILTER, 1);
        assert_eq!(SECCOMP_GET_NOTIF_SIZES, 3);
        assert_eq!(seccomp_io(5), 0x2100 | 5);
    }
}
