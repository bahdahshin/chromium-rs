// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/bpf_dsl/dump_bpf.h` and `dump_bpf.cc`: a
//! human-readable listing of a BPF program.
//!
//! `print_program` writes the listing to stderr, as the C++ does.
//! `string_print_program` returns it as a `String`.

use std::fmt::Write;

use sandbox_linux_s1::linux_seccomp::ArchSeccompData;
use sandbox_linux_s1::linux_seccomp::{
    SECCOMP_RET_ACTION, SECCOMP_RET_ALLOW, SECCOMP_RET_DATA, SECCOMP_RET_ERRNO, SECCOMP_RET_KILL,
    SECCOMP_RET_TRACE, SECCOMP_RET_TRAP, SECCOMP_RET_USER_NOTIF,
};
use sandbox_linux_s1::seccomp_macros::{
    seccomp_arg_lsb_idx, seccomp_arg_msb_idx, SECCOMP_ARCH_IDX, SECCOMP_IP_LSB_IDX,
    SECCOMP_IP_MSB_IDX, SECCOMP_NR_IDX,
};
use sandbox_linux_s5::linux_filter::{
    bpf_class, bpf_op, SockFilter, BPF_ABS, BPF_ADD, BPF_ALU, BPF_AND, BPF_DIV, BPF_JA, BPF_JEQ,
    BPF_JGE, BPF_JMP, BPF_JSET, BPF_LD, BPF_LSH, BPF_MOD, BPF_MUL, BPF_NEG, BPF_OR, BPF_RET,
    BPF_RSH, BPF_SUB, BPF_W, BPF_XOR,
};

use crate::codegen::Program;

/// The token of an ALU operation (`AluOpToken`).
fn alu_op_token(code: u16) -> &'static str {
    match bpf_op(code) {
        BPF_ADD => "+",
        BPF_SUB => "-",
        BPF_MUL => "*",
        BPF_DIV => "/",
        BPF_MOD => "%",
        BPF_OR => "|",
        BPF_XOR => "^",
        BPF_AND => "&",
        BPF_LSH => "<<",
        BPF_RSH => ">>",
        _ => "???",
    }
}

/// The token of a jump comparison (`JmpOpToken`).
fn jmp_op_token(code: u16) -> &'static str {
    match bpf_op(code) {
        BPF_JSET => "&",
        BPF_JEQ => "==",
        BPF_JGE => ">=",
        _ => "???",
    }
}

/// The name of a field of `seccomp_data` (`DataOffsetName`).
fn data_offset_name(off: usize) -> &'static str {
    match off {
        SECCOMP_NR_IDX => "System call number",
        SECCOMP_ARCH_IDX => "Architecture",
        SECCOMP_IP_LSB_IDX => "Instruction pointer (LSB)",
        SECCOMP_IP_MSB_IDX => "Instruction pointer (MSB)",
        _ => "???",
    }
}

/// Appends the line of one instruction, which is at index `pc` of the
/// listing (`AppendInstruction`). The line starts with the number `pc + 1`.
fn append_instruction(dst: &mut String, pc: usize, insn: &SockFilter) {
    // `%3zu) `
    let _ = write!(dst, "{:>3}) ", pc);
    match bpf_class(insn.code) {
        BPF_LD => {
            if insn.code == BPF_LD + BPF_W + BPF_ABS {
                let _ = write!(dst, "LOAD {}  // ", insn.k);
                // The C++ subtracts in `size_t`, so a smaller `k` wraps around.
                let maybe_argno = (insn.k as usize)
                    .wrapping_sub(std::mem::offset_of!(ArchSeccompData, args))
                    / std::mem::size_of::<u64>();
                let k = insn.k as usize;
                if maybe_argno < 6 && k == seccomp_arg_lsb_idx(maybe_argno) {
                    let _ = writeln!(dst, "Argument {} (LSB)", maybe_argno);
                } else if maybe_argno < 6 && k == seccomp_arg_msb_idx(maybe_argno) {
                    let _ = writeln!(dst, "Argument {} (MSB)", maybe_argno);
                } else {
                    let _ = writeln!(dst, "{}", data_offset_name(k));
                }
            } else {
                let _ = writeln!(dst, "Load ???");
            }
        }
        BPF_JMP => {
            if bpf_op(insn.code) == BPF_JA {
                let _ = writeln!(dst, "JMP {}", pc + insn.k as usize + 1);
            } else {
                let _ = writeln!(
                    dst,
                    "if A {} 0x{:x}; then JMP {} else JMP {}",
                    jmp_op_token(insn.code),
                    insn.k,
                    pc + insn.jt as usize + 1,
                    pc + insn.jf as usize + 1
                );
            }
        }
        BPF_RET => {
            let _ = write!(dst, "RET 0x{:x}  // ", insn.k);
            let action = insn.k & SECCOMP_RET_ACTION;
            if action == SECCOMP_RET_TRAP {
                let _ = writeln!(dst, "Trap #{}", insn.k & SECCOMP_RET_DATA);
            } else if action == SECCOMP_RET_ERRNO {
                let _ = writeln!(dst, "errno = {}", insn.k & SECCOMP_RET_DATA);
            } else if action == SECCOMP_RET_TRACE {
                let _ = writeln!(dst, "Trace #{}", insn.k & SECCOMP_RET_DATA);
            } else if insn.k == SECCOMP_RET_USER_NOTIF {
                let _ = writeln!(dst, "UserNotif");
            } else if insn.k == SECCOMP_RET_ALLOW {
                let _ = writeln!(dst, "Allowed");
            } else if insn.k == SECCOMP_RET_KILL {
                let _ = writeln!(dst, "Kill");
            } else {
                let _ = writeln!(dst, "???");
            }
        }
        BPF_ALU => {
            if bpf_op(insn.code) == BPF_NEG {
                let _ = writeln!(dst, "A := -A");
            } else {
                let _ = writeln!(dst, "A := A {} 0x{:x}", alu_op_token(insn.code), insn.k);
            }
        }
        _ => {
            let _ = writeln!(dst, "???");
        }
    }
}

/// Writes `program` in a human-readable format to stderr (`PrintProgram`).
pub fn print_program(program: &Program) {
    eprint!("{}", string_print_program(program));
}

/// Returns `program` in a human-readable format (`StringPrintProgram`). The
/// instructions are numbered from 1, as in the C++.
pub fn string_print_program(program: &Program) -> String {
    let mut res = String::new();
    for (i, insn) in program.iter().enumerate() {
        append_instruction(&mut res, i + 1, insn);
    }
    res
}

/// The `DumpBPF` class of the C++, without state: its two functions are
/// [`print_program`] and [`string_print_program`].
pub struct DumpBpf;

impl DumpBpf {
    /// See [`print_program`].
    pub fn print_program(program: &Program) {
        print_program(program);
    }

    /// See [`string_print_program`].
    pub fn string_print_program(program: &Program) -> String {
        string_print_program(program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::CodeGen;
    use sandbox_linux_s5::linux_filter::{BPF_JMP, BPF_K};

    fn insn(code: u16, jt: u8, jf: u8, k: u32) -> SockFilter {
        SockFilter { code, jt, jf, k }
    }

    #[test]
    fn string_print_program_empty() {
        assert_eq!(string_print_program(&Vec::new()), "");
    }

    #[test]
    fn string_print_program_load_arguments() {
        // LOAD of the system call number, of the LSB of argument 0 and of
        // the MSB of argument 1, and of an offset that is not a field.
        let program: Program = vec![
            insn(BPF_LD + BPF_W + BPF_ABS, 0, 0, SECCOMP_NR_IDX as u32),
            insn(
                BPF_LD + BPF_W + BPF_ABS,
                0,
                0,
                seccomp_arg_lsb_idx(0) as u32,
            ),
            insn(
                BPF_LD + BPF_W + BPF_ABS,
                0,
                0,
                seccomp_arg_msb_idx(1) as u32,
            ),
            insn(BPF_LD + BPF_W + BPF_ABS, 0, 0, 1000),
            insn(BPF_RET + BPF_K, 0, 0, SECCOMP_RET_ALLOW),
        ];
        let expected = [
            "  1) LOAD 0  // System call number",
            "  2) LOAD 16  // Argument 0 (LSB)",
            "  3) LOAD 28  // Argument 1 (MSB)",
            "  4) LOAD 1000  // ???",
            "  5) RET 0x7fff0000  // Allowed",
        ]
        .join("\n")
            + "\n";
        assert_eq!(string_print_program(&program), expected);
    }

    #[test]
    fn string_print_program_branches_and_ret_actions() {
        let program: Program = vec![
            insn(BPF_JMP + BPF_JEQ + BPF_K, 1, 0, 42),
            insn(BPF_JMP + BPF_JA, 0, 0, 1),
            insn(BPF_JMP + BPF_JSET + BPF_K, 0, 0, 0x100),
            insn(BPF_JMP + BPF_JGE + BPF_K, 0, 0, 5),
            insn(BPF_RET + BPF_K, 0, 0, SECCOMP_RET_TRAP | 7),
            insn(BPF_RET + BPF_K, 0, 0, SECCOMP_RET_ERRNO | 13),
            insn(BPF_RET + BPF_K, 0, 0, SECCOMP_RET_TRACE | 3),
            insn(BPF_RET + BPF_K, 0, 0, SECCOMP_RET_USER_NOTIF),
            insn(BPF_RET + BPF_K, 0, 0, SECCOMP_RET_KILL),
            insn(BPF_RET + BPF_K, 0, 0, 0x1234_5678),
            insn(BPF_ALU + BPF_NEG, 0, 0, 0),
            insn(BPF_ALU + BPF_ADD + BPF_K, 0, 0, 9),
            insn(BPF_ALU + BPF_LSH + BPF_K, 0, 0, 2),
            insn(0x1f, 0, 0, 0),
        ];
        let expected = [
            "  1) if A == 0x2a; then JMP 3 else JMP 2",
            "  2) JMP 4",
            "  3) if A & 0x100; then JMP 4 else JMP 4",
            "  4) if A >= 0x5; then JMP 5 else JMP 5",
            "  5) RET 0x30007  // Trap #7",
            "  6) RET 0x5000d  // errno = 13",
            "  7) RET 0x7ff00003  // Trace #3",
            "  8) RET 0x7fc00000  // UserNotif",
            "  9) RET 0x0  // Kill",
            " 10) RET 0x12345678  // ???",
            " 11) A := -A",
            " 12) A := A + 0x9",
            " 13) A := A << 0x2",
            " 14) ???",
        ]
        .join("\n")
            + "\n";
        assert_eq!(string_print_program(&program), expected);
    }

    #[test]
    fn dump_bpf_wrapper_matches_free_function() {
        let mut gen = CodeGen::new();
        let ret = gen.make_instruction(
            BPF_RET + BPF_K,
            0x7fff_0000,
            CodeGen::NULL_NODE,
            CodeGen::NULL_NODE,
        );
        let program = gen.compile(ret);
        assert_eq!(
            DumpBpf::string_print_program(&program),
            string_print_program(&program)
        );
        DumpBpf::print_program(&program);
    }
}
