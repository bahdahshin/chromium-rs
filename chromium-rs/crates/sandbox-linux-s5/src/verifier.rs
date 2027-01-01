// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/bpf_dsl/verifier.{h,cc}`.
//!
//! The evaluator implements only the parts of the BPF machine that the
//! sandbox's BPF compiler generates. It is used to check the output of that
//! compiler.

use sandbox_linux_s1::linux_seccomp::{
    ArchSeccompData, SECCOMP_RET_ACTION, SECCOMP_RET_ALLOW, SECCOMP_RET_ERRNO, SECCOMP_RET_KILL,
    SECCOMP_RET_TRACE, SECCOMP_RET_TRAP,
};
use sandbox_linux_s1::seccomp_macros::SECCOMP_MAX_PROGRAM_SIZE;

use crate::linux_filter::{
    bpf_class, bpf_mode, bpf_op, bpf_size, bpf_src, SockFilter, BPF_ABS, BPF_ADD, BPF_ALU, BPF_AND,
    BPF_DIV, BPF_JA, BPF_JEQ, BPF_JGE, BPF_JGT, BPF_JMP, BPF_JSET, BPF_K, BPF_LD, BPF_LSH, BPF_MOD,
    BPF_MUL, BPF_NEG, BPF_OR, BPF_RET, BPF_RSH, BPF_SUB, BPF_W, BPF_XOR,
};

/// `sizeof(struct arch_seccomp_data)`.
const SECCOMP_DATA_SIZE: usize = 64;

const _: () = assert!(size_of::<ArchSeccompData>() == SECCOMP_DATA_SIZE);

/// The bytes of `arch_seccomp_data` in native byte order, as a BPF load reads
/// them. The layout is the C layout: `nr`, `arch`, `instruction_pointer` and
/// the six `args`.
fn seccomp_data_bytes(data: &ArchSeccompData) -> [u8; SECCOMP_DATA_SIZE] {
    let mut bytes = [0u8; SECCOMP_DATA_SIZE];
    bytes[0..4].copy_from_slice(&data.nr.to_ne_bytes());
    bytes[4..8].copy_from_slice(&data.arch.to_ne_bytes());
    bytes[8..16].copy_from_slice(&data.instruction_pointer.to_ne_bytes());
    for (i, arg) in data.args.iter().enumerate() {
        let offset = 16 + 8 * i;
        bytes[offset..offset + 8].copy_from_slice(&arg.to_ne_bytes());
    }
    bytes
}

/// The state of the evaluator: the program, the data and the accumulator.
struct State<'a> {
    program: &'a [SockFilter],
    data: &'a ArchSeccompData,
    ip: u32,
    accumulator: u32,
    acc_is_valid: bool,
}

/// Loads one aligned 32-bit word of the data into the accumulator.
fn ld(state: &mut State, insn: SockFilter) -> Result<(), &'static str> {
    if bpf_size(insn.code) != BPF_W
        || bpf_mode(insn.code) != BPF_ABS
        || insn.jt != 0
        || insn.jf != 0
    {
        return Err("Invalid BPF_LD instruction");
    }
    let offset = insn.k as usize;
    if offset >= SECCOMP_DATA_SIZE || insn.k & 3 != 0 {
        return Err("Invalid operand in BPF_LD instruction");
    }
    // Only aligned 32-bit quantities are loaded.
    let bytes = seccomp_data_bytes(state.data);
    let word: [u8; 4] = bytes
        .get(offset..offset + 4)
        .and_then(|slice| slice.try_into().ok())
        .ok_or("Invalid operand in BPF_LD instruction")?;
    state.accumulator = u32::from_ne_bytes(word);
    state.acc_is_valid = true;
    Ok(())
}

/// Jumps. A jump that leaves the program, or that does not go forward, is an
/// error.
fn jmp(state: &mut State, insn: SockFilter) -> Result<(), &'static str> {
    const INVALID: &str = "Invalid BPF_JMP instruction";
    let len = state.program.len();
    if bpf_op(insn.code) == BPF_JA {
        // The sums are unsigned 32-bit sums, as in the C++ code.
        let target = state.ip.wrapping_add(insn.k).wrapping_add(1);
        if target as usize >= len || target <= state.ip {
            return Err(INVALID);
        }
        state.ip = state.ip.wrapping_add(insn.k);
        return Ok(());
    }

    let jt_target = state.ip.wrapping_add(u32::from(insn.jt)).wrapping_add(1);
    let jf_target = state.ip.wrapping_add(u32::from(insn.jf)).wrapping_add(1);
    if bpf_src(insn.code) != BPF_K
        || !state.acc_is_valid
        || jt_target as usize >= len
        || jf_target as usize >= len
    {
        return Err(INVALID);
    }
    let taken = match bpf_op(insn.code) {
        BPF_JEQ => state.accumulator == insn.k,
        BPF_JGT => state.accumulator > insn.k,
        BPF_JGE => state.accumulator >= insn.k,
        BPF_JSET => state.accumulator & insn.k != 0,
        _ => return Err(INVALID),
    };
    let step = if taken { insn.jt } else { insn.jf };
    state.ip = state.ip.wrapping_add(u32::from(step));
    Ok(())
}

/// Returns the value of a return instruction.
fn ret(insn: SockFilter) -> Result<u32, &'static str> {
    if bpf_src(insn.code) != BPF_K {
        return Err("Invalid BPF_RET instruction");
    }
    Ok(insn.k)
}

/// Arithmetic on the accumulator.
fn alu(state: &mut State, insn: SockFilter) -> Result<(), &'static str> {
    if bpf_op(insn.code) == BPF_NEG {
        state.accumulator = state.accumulator.wrapping_neg();
        return Ok(());
    }
    if bpf_src(insn.code) != BPF_K {
        return Err("Unexpected source operand in arithmetic operation");
    }
    let k = insn.k;
    let acc = &mut state.accumulator;
    match bpf_op(insn.code) {
        BPF_ADD => *acc = acc.wrapping_add(k),
        BPF_SUB => *acc = acc.wrapping_sub(k),
        BPF_MUL => *acc = acc.wrapping_mul(k),
        BPF_DIV => {
            if k == 0 {
                return Err("Illegal division by zero");
            }
            *acc /= k;
        }
        BPF_MOD => {
            if k == 0 {
                return Err("Illegal division by zero");
            }
            *acc %= k;
        }
        BPF_OR => *acc |= k,
        BPF_XOR => *acc ^= k,
        BPF_AND => *acc &= k,
        BPF_LSH => {
            if k > 32 {
                return Err("Illegal shift operation");
            }
            // A shift by 32 moves every bit out of the word.
            *acc = acc.checked_shl(k).unwrap_or(0);
        }
        BPF_RSH => {
            if k > 32 {
                return Err("Illegal shift operation");
            }
            *acc = acc.checked_shr(k).unwrap_or(0);
        }
        _ => return Err("Invalid operator in arithmetic operation"),
    }
    Ok(())
}

/// `Verifier::EvaluateBPF`: runs the BPF program on the system call data and
/// returns the value that it returns.
///
/// The C++ function reports errors through an error string, and returns 0 when
/// it does. Here an error is the `Err` with the same string.
///
/// # Errors
///
/// Returns the message of the C++ `err` when the program is not valid, or when
/// it uses an instruction or operand that the evaluator does not implement.
pub fn evaluate_bpf(program: &[SockFilter], data: &ArchSeccompData) -> Result<u32, &'static str> {
    if program.is_empty() || program.len() >= SECCOMP_MAX_PROGRAM_SIZE {
        return Err("Invalid program length");
    }
    let mut state = State {
        program,
        data,
        ip: 0,
        accumulator: 0,
        acc_is_valid: false,
    };
    loop {
        if state.ip as usize >= program.len() {
            return Err("Invalid instruction pointer in BPF program");
        }
        let insn = program[state.ip as usize];
        match bpf_class(insn.code) {
            BPF_LD => ld(&mut state, insn)?,
            BPF_JMP => jmp(&mut state, insn)?,
            BPF_RET => {
                let r = ret(insn)?;
                match r & SECCOMP_RET_ACTION {
                    SECCOMP_RET_ALLOW | SECCOMP_RET_ERRNO | SECCOMP_RET_KILL
                    | SECCOMP_RET_TRACE | SECCOMP_RET_TRAP => return Ok(r),
                    // SECCOMP_RET_INVALID never shows up in a BPF program.
                    _ => return Err("Unexpected return code found in BPF program"),
                }
            }
            BPF_ALU => alu(&mut state, insn)?,
            _ => return Err("Unexpected instruction in BPF program"),
        }
        state.ip = state.ip.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> ArchSeccompData {
        ArchSeccompData {
            nr: 42,
            arch: 0xc000_003e,
            instruction_pointer: 0x1122_3344_5566_7788,
            args: [1, 2, 3, 4, 5, 0xdead_beef_0000_0006],
        }
    }

    fn stmt(code: u16, k: u32) -> SockFilter {
        SockFilter {
            code,
            jt: 0,
            jf: 0,
            k,
        }
    }

    fn jump(code: u16, k: u32, jt: u8, jf: u8) -> SockFilter {
        SockFilter { code, jt, jf, k }
    }

    const RET_ALLOW: u32 = SECCOMP_RET_ALLOW;
    const RET_KILL: u32 = SECCOMP_RET_KILL;

    /// The 32-bit word at `half` (0 or 1) of a 64-bit value, in native byte
    /// order, as a BPF load of the C structure reads it.
    fn word_of(value: u64, half: usize) -> u32 {
        let b = value.to_ne_bytes();
        u32::from_ne_bytes([
            b[half * 4],
            b[half * 4 + 1],
            b[half * 4 + 2],
            b[half * 4 + 3],
        ])
    }

    #[test]
    fn invalid_length_is_rejected() {
        assert_eq!(evaluate_bpf(&[], &data()), Err("Invalid program length"));
    }

    #[test]
    fn return_gives_the_value() {
        let program = [stmt(BPF_RET | BPF_K, RET_ALLOW)];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(RET_ALLOW));
    }

    #[test]
    fn load_reads_native_endian_words() {
        // Offset 0 is nr; offset 16 is the first word of args[0].
        let first_arg_word = word_of(data().args[0], 0);
        let program = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            jump(BPF_JMP | BPF_JEQ | BPF_K, 42, 1, 0),
            stmt(BPF_RET | BPF_K, RET_KILL),
            stmt(BPF_LD | BPF_W | BPF_ABS, 16),
            jump(BPF_JMP | BPF_JEQ | BPF_K, first_arg_word, 1, 0),
            stmt(BPF_RET | BPF_K, RET_KILL),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(RET_ALLOW));
    }

    #[test]
    fn load_of_the_high_half_of_an_argument() {
        // The second word of args[5] is at offset 16 + 5 * 8 + 4 = 60.
        let last_arg_word = word_of(data().args[5], 1);
        let program = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 60),
            jump(BPF_JMP | BPF_JEQ | BPF_K, last_arg_word, 1, 0),
            stmt(BPF_RET | BPF_K, RET_KILL),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(RET_ALLOW));
    }

    #[test]
    fn unaligned_or_out_of_range_load_is_rejected() {
        let unaligned = [stmt(BPF_LD | BPF_W | BPF_ABS, 2), stmt(BPF_RET | BPF_K, 0)];
        assert_eq!(
            evaluate_bpf(&unaligned, &data()),
            Err("Invalid operand in BPF_LD instruction")
        );
        let past_end = [stmt(BPF_LD | BPF_W | BPF_ABS, 64), stmt(BPF_RET | BPF_K, 0)];
        assert_eq!(
            evaluate_bpf(&past_end, &data()),
            Err("Invalid operand in BPF_LD instruction")
        );
    }

    #[test]
    fn load_with_a_bad_size_or_mode_is_rejected() {
        // BPF_H (0x08) is not a word load.
        let half = [stmt(BPF_LD | 0x08 | BPF_ABS, 0), stmt(BPF_RET | BPF_K, 0)];
        assert_eq!(
            evaluate_bpf(&half, &data()),
            Err("Invalid BPF_LD instruction")
        );
        // A jt or jf on a load is not allowed.
        let with_jt = [
            SockFilter {
                code: BPF_LD | BPF_W | BPF_ABS,
                jt: 1,
                jf: 0,
                k: 0,
            },
            stmt(BPF_RET | BPF_K, 0),
        ];
        assert_eq!(
            evaluate_bpf(&with_jt, &data()),
            Err("Invalid BPF_LD instruction")
        );
    }

    #[test]
    fn jump_equal_taken_and_not_taken() {
        let taken = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            jump(BPF_JMP | BPF_JEQ | BPF_K, 42, 1, 0),
            stmt(BPF_RET | BPF_K, RET_KILL),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(evaluate_bpf(&taken, &data()), Ok(RET_ALLOW));
        let not_taken = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            jump(BPF_JMP | BPF_JEQ | BPF_K, 43, 1, 0),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
            stmt(BPF_RET | BPF_K, RET_KILL),
        ];
        assert_eq!(evaluate_bpf(&not_taken, &data()), Ok(RET_ALLOW));
    }

    #[test]
    fn jump_greater_greater_equal_and_set() {
        let acc_is = |op: u16, k: u32| -> Result<u32, &'static str> {
            let program = [
                stmt(BPF_LD | BPF_W | BPF_ABS, 0),
                jump(BPF_JMP | op | BPF_K, k, 0, 1),
                stmt(BPF_RET | BPF_K, RET_KILL),
                stmt(BPF_RET | BPF_K, RET_ALLOW),
            ];
            evaluate_bpf(&program, &data())
        };
        // nr is 42.
        assert_eq!(acc_is(BPF_JGT, 41), Ok(RET_KILL));
        assert_eq!(acc_is(BPF_JGT, 42), Ok(RET_ALLOW));
        assert_eq!(acc_is(BPF_JGE, 42), Ok(RET_KILL));
        assert_eq!(acc_is(BPF_JGE, 43), Ok(RET_ALLOW));
        assert_eq!(acc_is(BPF_JSET, 0x2), Ok(RET_KILL));
        assert_eq!(acc_is(BPF_JSET, 0x1), Ok(RET_ALLOW));
    }

    #[test]
    fn unconditional_jump_skips_instructions() {
        let program = [
            stmt(BPF_JMP | BPF_JA, 1),
            stmt(BPF_RET | BPF_K, RET_KILL),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(RET_ALLOW));
    }

    #[test]
    fn jump_out_of_the_program_is_rejected() {
        let program = [stmt(BPF_JMP | BPF_JA, 5), stmt(BPF_RET | BPF_K, RET_ALLOW)];
        assert_eq!(
            evaluate_bpf(&program, &data()),
            Err("Invalid BPF_JMP instruction")
        );
    }

    #[test]
    fn conditional_jump_needs_an_accumulator_and_k_operand() {
        // No load before the jump: the accumulator is not valid.
        let no_acc = [
            jump(BPF_JMP | BPF_JEQ | BPF_K, 0, 0, 0),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(
            evaluate_bpf(&no_acc, &data()),
            Err("Invalid BPF_JMP instruction")
        );
        // An unknown comparison.
        let unknown = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            jump(BPF_JMP | 0x50 | BPF_K, 0, 0, 0),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(
            evaluate_bpf(&unknown, &data()),
            Err("Invalid BPF_JMP instruction")
        );
    }

    #[test]
    fn return_with_register_source_is_rejected() {
        let program = [stmt(BPF_RET | 0x08, RET_ALLOW)];
        assert_eq!(
            evaluate_bpf(&program, &data()),
            Err("Invalid BPF_RET instruction")
        );
    }

    #[test]
    fn return_code_must_be_a_known_action() {
        // SECCOMP_RET_INVALID (0x00010000) is not allowed in a program.
        let program = [stmt(BPF_RET | BPF_K, 0x0001_0000)];
        assert_eq!(
            evaluate_bpf(&program, &data()),
            Err("Unexpected return code found in BPF program")
        );
    }

    #[test]
    fn unknown_instruction_class_is_rejected() {
        // BPF_MISC (0x07) is not a class that the evaluator has.
        let program = [stmt(0x07, 0), stmt(BPF_RET | BPF_K, RET_ALLOW)];
        assert_eq!(
            evaluate_bpf(&program, &data()),
            Err("Unexpected instruction in BPF program")
        );
    }

    #[test]
    fn program_that_runs_off_the_end_is_rejected() {
        let program = [stmt(BPF_LD | BPF_W | BPF_ABS, 0)];
        assert_eq!(
            evaluate_bpf(&program, &data()),
            Err("Invalid instruction pointer in BPF program")
        );
    }

    #[test]
    fn alu_operations_on_the_accumulator() {
        // nr = 42. Compute ((42 + 8) * 2 - 4) / 3 % 7, which is 4.
        let program = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | BPF_ADD | BPF_K, 8),
            stmt(BPF_ALU | BPF_MUL | BPF_K, 2),
            stmt(BPF_ALU | BPF_SUB | BPF_K, 4),
            stmt(BPF_ALU | BPF_DIV | BPF_K, 3),
            stmt(BPF_ALU | BPF_MOD | BPF_K, 7),
            jump(BPF_JMP | BPF_JEQ | BPF_K, 4, 0, 1),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
            stmt(BPF_RET | BPF_K, RET_KILL),
        ];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(RET_ALLOW));
    }

    #[test]
    fn alu_bit_operations_and_negation() {
        // 42 ^ 0xff = 213, & 0xf0 = 208, | 1 = 209, then negate: 2^32 - 209.
        let program = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | BPF_XOR | BPF_K, 0xff),
            stmt(BPF_ALU | BPF_AND | BPF_K, 0xf0),
            stmt(BPF_ALU | BPF_OR | BPF_K, 1),
            stmt(BPF_ALU | BPF_NEG, 0),
            jump(BPF_JMP | BPF_JEQ | BPF_K, 0u32.wrapping_sub(209), 0, 1),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
            stmt(BPF_RET | BPF_K, RET_KILL),
        ];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(RET_ALLOW));
    }

    #[test]
    fn alu_shifts_and_their_limits() {
        // 42 << 3 = 336, >> 4 = 21.
        let program = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | BPF_LSH | BPF_K, 3),
            stmt(BPF_ALU | BPF_RSH | BPF_K, 4),
            jump(BPF_JMP | BPF_JEQ | BPF_K, 21, 0, 1),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
            stmt(BPF_RET | BPF_K, RET_KILL),
        ];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(RET_ALLOW));
        // A shift by 33 is not allowed.
        let too_far = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | BPF_LSH | BPF_K, 33),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(
            evaluate_bpf(&too_far, &data()),
            Err("Illegal shift operation")
        );
    }

    #[test]
    fn alu_shift_by_32_moves_every_bit_out() {
        let program = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | BPF_LSH | BPF_K, 32),
            jump(BPF_JMP | BPF_JEQ | BPF_K, 0, 0, 1),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
            stmt(BPF_RET | BPF_K, RET_KILL),
        ];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(RET_ALLOW));
    }

    #[test]
    fn alu_division_by_zero_is_rejected() {
        let program = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | BPF_DIV | BPF_K, 0),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(
            evaluate_bpf(&program, &data()),
            Err("Illegal division by zero")
        );
        let modulo = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | BPF_MOD | BPF_K, 0),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(
            evaluate_bpf(&modulo, &data()),
            Err("Illegal division by zero")
        );
    }

    #[test]
    fn alu_needs_a_constant_source_except_for_negation() {
        let register = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | BPF_ADD | 0x08, 1),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(
            evaluate_bpf(&register, &data()),
            Err("Unexpected source operand in arithmetic operation")
        );
        let unknown_op = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | 0xf0 | BPF_K, 1),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
        ];
        assert_eq!(
            evaluate_bpf(&unknown_op, &data()),
            Err("Invalid operator in arithmetic operation")
        );
    }

    #[test]
    fn alu_arithmetic_wraps_like_unsigned_32_bit() {
        // 42 - 43 wraps to 0xffffffff, then + 1 wraps to 0.
        let program = [
            stmt(BPF_LD | BPF_W | BPF_ABS, 0),
            stmt(BPF_ALU | BPF_SUB | BPF_K, 43),
            stmt(BPF_ALU | BPF_ADD | BPF_K, 1),
            jump(BPF_JMP | BPF_JEQ | BPF_K, 0, 0, 1),
            stmt(BPF_RET | BPF_K, RET_ALLOW),
            stmt(BPF_RET | BPF_K, RET_KILL),
        ];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(RET_ALLOW));
    }

    #[test]
    fn seccomp_data_bytes_follow_the_c_layout() {
        let bytes = seccomp_data_bytes(&data());
        assert_eq!(&bytes[0..4], &42i32.to_ne_bytes());
        assert_eq!(&bytes[4..8], &0xc000_003eu32.to_ne_bytes());
        assert_eq!(&bytes[8..16], &0x1122_3344_5566_7788u64.to_ne_bytes());
        assert_eq!(&bytes[16..24], &1u64.to_ne_bytes());
        assert_eq!(&bytes[56..64], &0xdead_beef_0000_0006u64.to_ne_bytes());
    }

    #[test]
    fn allow_and_errno_keep_their_data() {
        let program = [stmt(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | 1)];
        assert_eq!(evaluate_bpf(&program, &data()), Ok(SECCOMP_RET_ERRNO | 1));
        let trap = [stmt(BPF_RET | BPF_K, SECCOMP_RET_TRAP | 7)];
        assert_eq!(evaluate_bpf(&trap, &data()), Ok(SECCOMP_RET_TRAP | 7));
    }
}
