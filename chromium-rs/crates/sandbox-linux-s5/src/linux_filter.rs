// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/system_headers/linux_filter.h`: the BPF structures
//! and macros of `<linux/filter.h>`.
//!
//! The `BPF_*` values are the ones of `<linux/bpf_common.h>`, which are the
//! values of the `#define` fallbacks of the C++ header.

/// `struct sock_filter`: one BPF instruction.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SockFilter {
    pub code: u16,
    pub jt: u8,
    pub jf: u8,
    pub k: u32,
}

/// `struct sock_fprog`. The C pointer to the instructions is a slice here, so
/// the length is the length of the slice and is not stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SockFprog<'a> {
    pub filter: &'a [SockFilter],
}

/// `BPF_CLASS(code)`.
pub const fn bpf_class(code: u16) -> u16 {
    code & 0x07
}

/// `BPF_SIZE(code)`.
pub const fn bpf_size(code: u16) -> u16 {
    code & 0x18
}

/// `BPF_MODE(code)`.
pub const fn bpf_mode(code: u16) -> u16 {
    code & 0xe0
}

/// `BPF_OP(code)`.
pub const fn bpf_op(code: u16) -> u16 {
    code & 0xf0
}

/// `BPF_SRC(code)`.
pub const fn bpf_src(code: u16) -> u16 {
    code & 0x08
}

pub const BPF_LD: u16 = 0x00;
pub const BPF_ALU: u16 = 0x04;
pub const BPF_JMP: u16 = 0x05;
pub const BPF_RET: u16 = 0x06;

pub const BPF_W: u16 = 0x00;
pub const BPF_ABS: u16 = 0x20;

pub const BPF_ADD: u16 = 0x00;
pub const BPF_SUB: u16 = 0x10;
pub const BPF_MUL: u16 = 0x20;
pub const BPF_DIV: u16 = 0x30;
pub const BPF_OR: u16 = 0x40;
pub const BPF_AND: u16 = 0x50;
pub const BPF_LSH: u16 = 0x60;
pub const BPF_RSH: u16 = 0x70;
pub const BPF_NEG: u16 = 0x80;
pub const BPF_MOD: u16 = 0x90;
pub const BPF_XOR: u16 = 0xa0;

pub const BPF_JA: u16 = 0x00;
pub const BPF_JEQ: u16 = 0x10;
pub const BPF_JGT: u16 = 0x20;
pub const BPF_JGE: u16 = 0x30;
pub const BPF_JSET: u16 = 0x40;

pub const BPF_K: u16 = 0x00;

/// `BPF_MAXINSNS`.
pub const BPF_MAXINSNS: usize = 4096;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sock_filter_has_the_kernel_layout() {
        assert_eq!(size_of::<SockFilter>(), 8);
        assert_eq!(std::mem::offset_of!(SockFilter, code), 0);
        assert_eq!(std::mem::offset_of!(SockFilter, jt), 2);
        assert_eq!(std::mem::offset_of!(SockFilter, jf), 3);
        assert_eq!(std::mem::offset_of!(SockFilter, k), 4);
    }

    #[test]
    fn field_macros_extract_their_bits() {
        // BPF_LD | BPF_W | BPF_ABS
        let load = BPF_LD | BPF_W | BPF_ABS;
        assert_eq!(bpf_class(load), BPF_LD);
        assert_eq!(bpf_size(load), BPF_W);
        assert_eq!(bpf_mode(load), BPF_ABS);
        // BPF_JMP | BPF_JEQ | BPF_K
        let jump = BPF_JMP | BPF_JEQ | BPF_K;
        assert_eq!(bpf_class(jump), BPF_JMP);
        assert_eq!(bpf_op(jump), BPF_JEQ);
        assert_eq!(bpf_src(jump), BPF_K);
        // BPF_ALU | BPF_AND | BPF_X
        let alu = BPF_ALU | BPF_AND | 0x08;
        assert_eq!(bpf_class(alu), BPF_ALU);
        assert_eq!(bpf_op(alu), BPF_AND);
        assert_eq!(bpf_src(alu), 0x08);
    }

    #[test]
    fn values_match_linux_bpf_common() {
        assert_eq!(BPF_JSET, 0x40);
        assert_eq!(BPF_XOR, 0xa0);
        assert_eq!(BPF_MAXINSNS, 4096);
    }
}
