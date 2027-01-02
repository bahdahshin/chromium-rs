// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/system_headers/i386_linux_ucontext.h`.
//!
//! The structures of the i386 user context of Linux, as breakpad and the
//! PNaCl toolchain declare them. The C `unsigned long` fields are `u32`,
//! because they describe the 32-bit i386 layout.
//!
//! The C++ union of `uc_sigmask` and `kernel_sigmask` has a `sigset_t` member.
//! Its type is the system's `sigset_t`, which is not in the tree. The port keeps
//! only the `kernel_sigmask` view, `[u32; 2]`, which is the Linux ABI size.

use std::ffi::c_void;

/// `stack_t` of this header: the signal stack.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackT {
    /// `ss_sp`: the base of the stack.
    pub ss_sp: *mut c_void,
    /// `ss_flags`.
    pub ss_flags: i32,
    /// `ss_size`.
    pub ss_size: usize,
}

/// `struct _libc_fpreg`: an 80-bit floating-point register.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LibcFpreg {
    /// The significand, in four 16-bit words.
    pub significand: [u16; 4],
    /// The exponent.
    pub exponent: u16,
}

/// `struct _libc_fpstate`: the simple floating-point state, as `FNSTENV`
/// stores it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibcFpstate {
    pub cw: u32,
    pub sw: u32,
    pub tag: u32,
    pub ipoff: u32,
    pub cssel: u32,
    pub dataoff: u32,
    pub datasel: u32,
    pub st: [LibcFpreg; 8],
    pub status: u32,
}

/// `greg_t`.
pub type GregT = u32;

/// `mcontext_t`: the machine context.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct McontextT {
    pub gregs: [u32; 19],
    /// `fpregs`: a pointer to the floating-point state.
    pub fpregs: *mut LibcFpstate,
    pub oldmask: u32,
    pub cr2: u32,
}

/// The indices of `gregs`, the `REG_*` enum.
pub const REG_GS: usize = 0;
/// `REG_FS`.
pub const REG_FS: usize = 1;
/// `REG_ES`.
pub const REG_ES: usize = 2;
/// `REG_DS`.
pub const REG_DS: usize = 3;
/// `REG_EDI`.
pub const REG_EDI: usize = 4;
/// `REG_ESI`.
pub const REG_ESI: usize = 5;
/// `REG_EBP`.
pub const REG_EBP: usize = 6;
/// `REG_ESP`.
pub const REG_ESP: usize = 7;
/// `REG_EBX`.
pub const REG_EBX: usize = 8;
/// `REG_EDX`.
pub const REG_EDX: usize = 9;
/// `REG_ECX`.
pub const REG_ECX: usize = 10;
/// `REG_EAX`.
pub const REG_EAX: usize = 11;
/// `REG_TRAPNO`.
pub const REG_TRAPNO: usize = 12;
/// `REG_ERR`.
pub const REG_ERR: usize = 13;
/// `REG_EIP`.
pub const REG_EIP: usize = 14;
/// `REG_CS`.
pub const REG_CS: usize = 15;
/// `REG_EFL`.
pub const REG_EFL: usize = 16;
/// `REG_UESP`.
pub const REG_UESP: usize = 17;
/// `REG_SS`.
pub const REG_SS: usize = 18;

/// `ucontext_t`: the user context of a signal handler.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UcontextT {
    pub uc_flags: u32,
    /// `uc_link`: the context to resume when this one returns.
    pub uc_link: *mut UcontextT,
    pub uc_stack: StackT,
    pub uc_mcontext: McontextT,
    /// The view of the union `uc_sigmask` / `kernel_sigmask`, as the kernel
    /// fills it: two 32-bit words.
    pub kernel_sigmask: [u32; 2],
    pub fpregs_mem: LibcFpstate,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_indices_are_in_the_order_of_the_enum() {
        let regs = [
            REG_GS, REG_FS, REG_ES, REG_DS, REG_EDI, REG_ESI, REG_EBP, REG_ESP, REG_EBX, REG_EDX,
            REG_ECX, REG_EAX, REG_TRAPNO, REG_ERR, REG_EIP, REG_CS, REG_EFL, REG_UESP, REG_SS,
        ];
        for (index, reg) in regs.iter().enumerate() {
            assert_eq!(*reg, index);
        }
        assert_eq!(regs.len(), 19);
    }

    #[test]
    fn general_registers_array_has_one_entry_per_register() {
        let mcontext = McontextT {
            gregs: [0; 19],
            fpregs: std::ptr::null_mut(),
            oldmask: 0,
            cr2: 0,
        };
        assert_eq!(mcontext.gregs.len(), REG_SS + 1);
    }
}
