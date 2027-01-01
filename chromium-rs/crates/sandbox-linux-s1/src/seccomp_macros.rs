// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/bpf_dsl/seccomp_macros.h`.
//!
//! The C++ header is a set of macros that pick, for the target, the audit
//! architecture and the places of the system call number, the arguments and
//! the instruction pointer in a signal context (`ucontext_t`, the `SECCOMP_*`
//! macros) and in the registers of a process (`regs_struct`, the
//! `SECCOMP_PT_*` macros).
//!
//! The Rust port has no `ucontext_t` or `user_regs_struct`, because it uses
//! `std` only. Instead, a register set is a slice of `u64` values, and a
//! [`RegisterSlots`] gives the index of each register in that slice for one
//! architecture. Every architecture of the C++ header is here, and `UCONTEXT`
//! and `USER_REGS` are those of the target, as the C++ preprocessor picks them.

use crate::linux_seccomp::ArchSeccompData;
use std::mem::offset_of;

/// `SECCOMP_MAX_PROGRAM_SIZE`: `1 << 30`. The C++ comment says that the limit
/// is low enough to ease requirements on some data types.
pub const SECCOMP_MAX_PROGRAM_SIZE: usize = 1 << 30;

/// `SECCOMP_NR_IDX`: the offset of the system call number.
pub const SECCOMP_NR_IDX: usize = offset_of!(ArchSeccompData, nr);
/// `SECCOMP_ARCH_IDX`: the offset of the audit architecture.
pub const SECCOMP_ARCH_IDX: usize = offset_of!(ArchSeccompData, arch);
/// `SECCOMP_IP_MSB_IDX`: the offset of the upper 32 bits of the instruction
/// pointer.
pub const SECCOMP_IP_MSB_IDX: usize = offset_of!(ArchSeccompData, instruction_pointer) + 4;
/// `SECCOMP_IP_LSB_IDX`: the offset of the lower 32 bits of the instruction
/// pointer.
pub const SECCOMP_IP_LSB_IDX: usize = offset_of!(ArchSeccompData, instruction_pointer);

/// `SECCOMP_ARG_MSB_IDX(nr)`: the offset of the upper 32 bits of argument `nr`.
pub const fn seccomp_arg_msb_idx(nr: usize) -> usize {
    offset_of!(ArchSeccompData, args) + 8 * nr + 4
}

/// `SECCOMP_ARG_LSB_IDX(nr)`: the offset of the lower 32 bits of argument `nr`.
pub const fn seccomp_arg_lsb_idx(nr: usize) -> usize {
    offset_of!(ArchSeccompData, args) + 8 * nr
}

/// The index of each register of one architecture in a register slice.
///
/// `ip` is `None` when the C++ macro reads the instruction pointer from a
/// field of the context, and not from an entry of the register array. The
/// caller then reads that field. `parm` holds the registers of
/// `SECCOMP_PARM1`, `SECCOMP_PARM2` and so on, in order, so its length is the
/// number of argument registers of the architecture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegisterSlots {
    pub result: usize,
    pub syscall: usize,
    pub ip: Option<usize>,
    pub parm: &'static [usize],
}

impl RegisterSlots {
    /// `SECCOMP_RESULT` or `SECCOMP_PT_RESULT`.
    pub fn result(&self, regs: &[u64]) -> Option<u64> {
        regs.get(self.result).copied()
    }

    /// `SECCOMP_SYSCALL` or `SECCOMP_PT_SYSCALL`.
    pub fn syscall(&self, regs: &[u64]) -> Option<u64> {
        regs.get(self.syscall).copied()
    }

    /// `SECCOMP_IP` or `SECCOMP_PT_IP`. Gives `None` when the architecture
    /// keeps the instruction pointer outside the register array.
    pub fn ip(&self, regs: &[u64]) -> Option<u64> {
        regs.get(self.ip?).copied()
    }

    /// `SECCOMP_PARMn` or `SECCOMP_PT_PARMn`, with `n` counted from 1. Gives
    /// `None` for an `n` that the architecture has no register for.
    pub fn parm(&self, regs: &[u64], n: usize) -> Option<u64> {
        let slot = *self.parm.get(n.checked_sub(1)?)?;
        regs.get(slot).copied()
    }
}

/// Reads memory of the stack of the process. The MIPS macros
/// `SECCOMP_STACKPARM` read the arguments 5 to 8 of a 32-bit process from the
/// stack, and the port has no raw memory access, so the caller gives it.
pub trait StackMemory {
    /// Reads one 32-bit word (a C `long` on 32-bit MIPS) at `address`. Gives
    /// `None` when the address cannot be read.
    fn read_word(&self, address: u64) -> Option<u64>;
}

/// `SECCOMP_STACKPARM(_ctx, n)` on 32-bit MIPS: `((long *)sp)[n]`, where `sp`
/// is register 29 of the context. `n` is the index of the word, from 0.
pub fn mips32_stack_word<M: StackMemory>(sp: u64, memory: &M, n: u64) -> Option<u64> {
    memory.read_word(sp.checked_add(n.checked_mul(4)?)?)
}

/// `SECCOMP_PARM5` to `SECCOMP_PARM8` of 32-bit MIPS, which are stack words 4
/// to 7. Gives `None` for any other `n`.
pub fn mips32_stack_parm<M: StackMemory>(sp: u64, memory: &M, parm: usize) -> Option<u64> {
    if !(5..=8).contains(&parm) {
        return None;
    }
    mips32_stack_word(sp, memory, (parm - 1) as u64)
}

/// The x86 (i386) registers. `REG_*` are the indices of `gregs` in glibc's
/// `sys/ucontext.h`, which was compared with the header in this machine.
/// `regs_struct` is `user_regs_struct` of `sys/user.h`, in the i386 branch.
pub mod i386 {
    use super::RegisterSlots;
    use crate::linux_seccomp::AUDIT_ARCH_I386;

    pub const SECCOMP_ARCH: u32 = AUDIT_ARCH_I386;

    pub const REG_EDI: usize = 4;
    pub const REG_ESI: usize = 5;
    pub const REG_EBP: usize = 6;
    pub const REG_EBX: usize = 8;
    pub const REG_EDX: usize = 9;
    pub const REG_ECX: usize = 10;
    pub const REG_EAX: usize = 11;
    pub const REG_EIP: usize = 14;

    pub const UCONTEXT: RegisterSlots = RegisterSlots {
        result: REG_EAX,
        syscall: REG_EAX,
        ip: Some(REG_EIP),
        parm: &[REG_EBX, REG_ECX, REG_EDX, REG_ESI, REG_EDI, REG_EBP],
    };

    // Positions of the fields of `user_regs_struct`.
    pub const USER_EBX: usize = 0;
    pub const USER_ECX: usize = 1;
    pub const USER_EDX: usize = 2;
    pub const USER_ESI: usize = 3;
    pub const USER_EDI: usize = 4;
    pub const USER_EBP: usize = 5;
    pub const USER_EAX: usize = 6;
    pub const USER_ORIG_EAX: usize = 11;
    pub const USER_EIP: usize = 12;

    pub const USER_REGS: RegisterSlots = RegisterSlots {
        result: USER_EAX,
        syscall: USER_ORIG_EAX,
        ip: Some(USER_EIP),
        parm: &[USER_EBX, USER_ECX, USER_EDX, USER_ESI, USER_EDI, USER_EBP],
    };
}

/// The x86_64 registers. `REG_*` are the indices of `gregs` in glibc's
/// `sys/ucontext.h`, and the `USER_*` indices are the fields of
/// `user_regs_struct` in `sys/user.h`. Both were compared with the headers in
/// this machine.
pub mod x86_64 {
    use super::RegisterSlots;
    use crate::linux_seccomp::AUDIT_ARCH_X86_64;

    pub const SECCOMP_ARCH: u32 = AUDIT_ARCH_X86_64;

    pub const REG_R8: usize = 0;
    pub const REG_R9: usize = 1;
    pub const REG_R10: usize = 2;
    pub const REG_RDI: usize = 8;
    pub const REG_RSI: usize = 9;
    pub const REG_RDX: usize = 12;
    pub const REG_RAX: usize = 13;
    pub const REG_RIP: usize = 16;

    pub const UCONTEXT: RegisterSlots = RegisterSlots {
        result: REG_RAX,
        syscall: REG_RAX,
        ip: Some(REG_RIP),
        parm: &[REG_RDI, REG_RSI, REG_RDX, REG_R10, REG_R8, REG_R9],
    };

    pub const USER_R8: usize = 9;
    pub const USER_R9: usize = 8;
    pub const USER_R10: usize = 7;
    pub const USER_RAX: usize = 10;
    pub const USER_RDI: usize = 14;
    pub const USER_RSI: usize = 13;
    pub const USER_RDX: usize = 12;
    pub const USER_ORIG_RAX: usize = 15;
    pub const USER_RIP: usize = 16;

    pub const USER_REGS: RegisterSlots = RegisterSlots {
        result: USER_RAX,
        syscall: USER_ORIG_RAX,
        ip: Some(USER_RIP),
        parm: &[USER_RDI, USER_RSI, USER_RDX, USER_R10, USER_R8, USER_R9],
    };
}

/// 32-bit ARM with the Thumb and EABI conventions (the C++ condition
/// `__arm__ && (__thumb__ || __ARM_EABI__)`).
///
/// The context fields are `arm_r0` to `arm_pc` in the C++ macros. They are
/// mapped to the positions of the fields of the kernel's `struct sigcontext`
/// for ARM, which has no header in this tree and was not compared. The
/// `regs_struct` of the non-Bionic branch is `uregs[18]`, which is in the C++
/// file (`REG_r0` to `REG_ORIG_r0`).
pub mod arm {
    use super::RegisterSlots;
    use crate::linux_seccomp::AUDIT_ARCH_ARM;

    pub const SECCOMP_ARCH: u32 = AUDIT_ARCH_ARM;

    pub const UCONTEXT: RegisterSlots = RegisterSlots {
        result: 3,
        syscall: 10,
        ip: Some(18),
        parm: &[3, 4, 5, 6, 7, 8],
    };

    /// `REG_r7` of `regs_struct`.
    pub const USER_REGS: RegisterSlots = RegisterSlots {
        result: 0,
        syscall: 7,
        ip: Some(15),
        parm: &[0, 1, 2, 3, 4, 5],
    };
}

/// 32-bit MIPS (little endian). The `gregs` of the context hold the registers
/// by their number. The instruction pointer is the `pc` field of the context,
/// and the arguments 5 to 8 are on the stack (see [`super::mips32_stack_parm`]).
pub mod mips {
    use super::RegisterSlots;
    use crate::linux_seccomp::AUDIT_ARCH_MIPSEL;

    pub const SECCOMP_ARCH: u32 = AUDIT_ARCH_MIPSEL;

    /// The register that holds the stack pointer, `gregs[29]`.
    pub const REG_SP: usize = 29;

    pub const UCONTEXT: RegisterSlots = RegisterSlots {
        result: 2,
        syscall: 2,
        ip: None,
        parm: &[4, 5, 6, 7],
    };

    /// `regs_struct` has `regs[32]`, with `REG_v0` at 2 and `REG_a0` to
    /// `REG_a3` at 4 to 7. The C++ macros define no instruction pointer here.
    pub const USER_REGS: RegisterSlots = RegisterSlots {
        result: 2,
        syscall: 2,
        ip: None,
        parm: &[4, 5, 6, 7],
    };
}

/// 64-bit MIPS. All eight arguments are in registers 4 to 11.
pub mod mips64 {
    use super::RegisterSlots;
    use crate::linux_seccomp::AUDIT_ARCH_MIPSEL64;

    pub const SECCOMP_ARCH: u32 = AUDIT_ARCH_MIPSEL64;

    pub const UCONTEXT: RegisterSlots = RegisterSlots {
        result: 2,
        syscall: 2,
        ip: None,
        parm: &[4, 5, 6, 7, 8, 9, 10, 11],
    };

    pub const USER_REGS: RegisterSlots = RegisterSlots {
        result: 2,
        syscall: 2,
        ip: None,
        parm: &[4, 5, 6, 7, 8, 9, 10, 11],
    };
}

/// 64-bit ARM. The context keeps `regs[31]`, and the `sp` and `pc` fields
/// follow it in the C++ `regs_struct`. In the flat register slice, `pc` is at
/// index 32.
pub mod aarch64 {
    use super::RegisterSlots;
    use crate::linux_seccomp::AUDIT_ARCH_AARCH64;

    pub const SECCOMP_ARCH: u32 = AUDIT_ARCH_AARCH64;

    pub const UCONTEXT: RegisterSlots = RegisterSlots {
        result: 0,
        syscall: 8,
        ip: None,
        parm: &[0, 1, 2, 3, 4, 5],
    };

    /// `regs[0]` to `regs[30]`, then `sp` at 31 and `pc` at 32.
    pub const USER_REGS: RegisterSlots = RegisterSlots {
        result: 0,
        syscall: 8,
        ip: Some(32),
        parm: &[0, 1, 2, 3, 4, 5],
    };
}

#[cfg(target_arch = "aarch64")]
pub use self::aarch64::{SECCOMP_ARCH, UCONTEXT, USER_REGS};
#[cfg(target_arch = "arm")]
pub use self::arm::{SECCOMP_ARCH, UCONTEXT, USER_REGS};
/// The architecture of the target, as the C++ preprocessor picks it.
#[cfg(target_arch = "x86")]
pub use self::i386::{SECCOMP_ARCH, UCONTEXT, USER_REGS};
#[cfg(target_arch = "mips")]
pub use self::mips::{SECCOMP_ARCH, UCONTEXT, USER_REGS};
#[cfg(target_arch = "mips64")]
pub use self::mips64::{SECCOMP_ARCH, UCONTEXT, USER_REGS};
#[cfg(target_arch = "x86_64")]
pub use self::x86_64::{SECCOMP_ARCH, UCONTEXT, USER_REGS};

#[cfg(not(any(
    target_arch = "x86",
    target_arch = "x86_64",
    target_arch = "arm",
    target_arch = "mips",
    target_arch = "mips64",
    target_arch = "aarch64"
)))]
compile_error!("Unsupported target platform");

#[cfg(test)]
mod tests {
    use super::*;

    /// A memory where each word is the value of its address.
    struct FakeStack {
        base: u64,
        words: Vec<u64>,
    }

    impl StackMemory for FakeStack {
        fn read_word(&self, address: u64) -> Option<u64> {
            let offset = address.checked_sub(self.base)?;
            if !offset.is_multiple_of(4) {
                return None;
            }
            self.words.get((offset / 4) as usize).copied()
        }
    }

    #[test]
    fn offsets_of_arch_seccomp_data() {
        assert_eq!(SECCOMP_NR_IDX, 0);
        assert_eq!(SECCOMP_ARCH_IDX, 4);
        assert_eq!(SECCOMP_IP_LSB_IDX, 8);
        assert_eq!(SECCOMP_IP_MSB_IDX, 12);
        assert_eq!(seccomp_arg_lsb_idx(0), 16);
        assert_eq!(seccomp_arg_msb_idx(0), 20);
        assert_eq!(seccomp_arg_lsb_idx(5), 56);
        assert_eq!(seccomp_arg_msb_idx(5), 60);
    }

    #[test]
    fn max_program_size() {
        assert_eq!(SECCOMP_MAX_PROGRAM_SIZE, 1_073_741_824);
    }

    #[test]
    fn x86_64_context_slots() {
        // REG_RAX, REG_RIP and the argument registers of the glibc enum.
        assert_eq!(x86_64::UCONTEXT.result, 13);
        assert_eq!(x86_64::UCONTEXT.syscall, 13);
        assert_eq!(x86_64::UCONTEXT.ip, Some(16));
        assert_eq!(x86_64::UCONTEXT.parm, &[8, 9, 12, 2, 0, 1]);
        // user_regs_struct: rax, orig_rax, rip, rdi, rsi, rdx, r10, r8, r9.
        assert_eq!(x86_64::USER_REGS.result, 10);
        assert_eq!(x86_64::USER_REGS.syscall, 15);
        assert_eq!(x86_64::USER_REGS.ip, Some(16));
        assert_eq!(x86_64::USER_REGS.parm, &[14, 13, 12, 7, 9, 8]);
    }

    #[test]
    fn i386_context_slots() {
        assert_eq!(i386::UCONTEXT.result, 11);
        assert_eq!(i386::UCONTEXT.syscall, 11);
        assert_eq!(i386::UCONTEXT.ip, Some(14));
        assert_eq!(i386::UCONTEXT.parm, &[8, 10, 9, 5, 4, 6]);
        assert_eq!(i386::USER_REGS.result, 6);
        assert_eq!(i386::USER_REGS.syscall, 11);
        assert_eq!(i386::USER_REGS.ip, Some(12));
        assert_eq!(i386::USER_REGS.parm, &[0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn arm_and_aarch64_slots() {
        assert_eq!(arm::USER_REGS.syscall, 7);
        assert_eq!(arm::USER_REGS.ip, Some(15));
        assert_eq!(aarch64::UCONTEXT.syscall, 8);
        assert_eq!(aarch64::UCONTEXT.ip, None);
        assert_eq!(aarch64::USER_REGS.ip, Some(32));
        assert_eq!(aarch64::USER_REGS.parm.len(), 6);
    }

    #[test]
    fn mips_slots() {
        assert_eq!(mips::UCONTEXT.parm, &[4, 5, 6, 7]);
        assert_eq!(mips::UCONTEXT.ip, None);
        assert_eq!(mips::USER_REGS.parm.len(), 4);
        assert_eq!(mips64::USER_REGS.parm, &[4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(mips::REG_SP, 29);
    }

    #[test]
    fn reads_registers_by_argument_number() {
        let mut regs = [0u64; 23];
        regs[x86_64::REG_RAX] = 231;
        regs[x86_64::REG_RIP] = 0x7000;
        regs[x86_64::REG_RDI] = 1;
        regs[x86_64::REG_R10] = 4;
        let ctx = &x86_64::UCONTEXT;
        assert_eq!(ctx.syscall(&regs), Some(231));
        assert_eq!(ctx.ip(&regs), Some(0x7000));
        assert_eq!(ctx.parm(&regs, 1), Some(1));
        assert_eq!(ctx.parm(&regs, 4), Some(4));
        assert_eq!(ctx.parm(&regs, 0), None);
        assert_eq!(ctx.parm(&regs, 7), None);
        assert_eq!(ctx.result(&regs), Some(231));
    }

    #[test]
    fn register_array_too_short_gives_none() {
        let regs = [0u64; 3];
        assert_eq!(x86_64::UCONTEXT.syscall(&regs), None);
        assert_eq!(x86_64::UCONTEXT.ip(&regs), None);
        assert_eq!(x86_64::UCONTEXT.parm(&regs, 1), None);
    }

    #[test]
    fn aarch64_ip_needs_the_context_field() {
        let regs = [0u64; 33];
        assert_eq!(aarch64::UCONTEXT.ip(&regs), None);
        assert_eq!(aarch64::USER_REGS.ip(&regs), Some(0));
    }

    #[test]
    fn mips32_stack_arguments() {
        let stack = FakeStack {
            base: 0x1000,
            words: (0..16).map(|i| 0x1000 + 4 * i).collect(),
        };
        // sp is 0x1000, so word n is at 0x1000 + 4n and holds that address.
        assert_eq!(mips32_stack_parm(0x1000, &stack, 5), Some(0x1010));
        assert_eq!(mips32_stack_parm(0x1000, &stack, 8), Some(0x101c));
        assert_eq!(mips32_stack_parm(0x1000, &stack, 4), None);
        assert_eq!(mips32_stack_parm(0x1000, &stack, 9), None);
        // An unreadable address gives None, and so does an overflowing one.
        assert_eq!(mips32_stack_parm(0x0f00, &stack, 5), None);
        assert_eq!(mips32_stack_parm(u64::MAX - 2, &stack, 5), None);
    }

    #[test]
    fn host_architecture_matches_the_audit_constant() {
        #[cfg(target_arch = "x86_64")]
        {
            assert_eq!(SECCOMP_ARCH, crate::linux_seccomp::AUDIT_ARCH_X86_64);
            assert_eq!(UCONTEXT, x86_64::UCONTEXT);
        }
        #[cfg(target_arch = "aarch64")]
        assert_eq!(SECCOMP_ARCH, crate::linux_seccomp::AUDIT_ARCH_AARCH64);
    }
}
