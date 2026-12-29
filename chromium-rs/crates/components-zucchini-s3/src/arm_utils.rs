// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/zucchini/arm_utils.{h,cc}`.
//!
//! The translators [`AArch32Rel32Translator`] and [`AArch64Rel32Translator`] are
//! unit structs whose associated functions convert between instruction code,
//! displacement and target RVA. The C++ class of each address type, with its
//! `Fetch`, `Store`, `Decode`, `Encode`, `Read` and `Write` functions, is the
//! [`ArmAddrTraits`] trait, with one zero-sized type per address type
//! (`AddrTraitsA24` and so on).
//!
//! The C++ `Rel32ReaderArm`, `Rel32WriterArm`, `ArmCopyDisp` and
//! `Rel32MixerArm` templates are generic over [`ArmAddrTraits`] here. They are
//! in [`crate::rel32_utils`].
//!
//! ## Differences from the C++
//!
//! - The `LOG(ERROR)` and `LOG(WARNING)` lines of the C++ are not written by
//!   this module. See [`crate::rel32_utils`].

use components_signin_s1::algorithm::{
    get_bit, get_signed_bits, get_unsigned_bits, sign_extend, signed_fit,
};
use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView};
use components_signin_s1::image_utils::OffsetT;
use components_zucchini_s1::address_translator::RvaT;

/// `arm_disp_t`: a displacement that is encoded in an instruction.
pub type ArmDispT = i32;

/// `ArmAlign`: the alignment that the target of a branch must have. `Fail`
/// means that the instruction is not a branch of the type that was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ArmAlign {
    /// `kArmAlignFail`: the parse failed.
    Fail = 0,
    /// `kArmAlign2`.
    Align2 = 2,
    /// `kArmAlign4`.
    Align4 = 4,
}

impl ArmAlign {
    /// `align - 1`: the mask of the low bits that an aligned value clears. Used
    /// only for alignments that are not `Fail`.
    const fn mask(self) -> u32 {
        (self as u32).wrapping_sub(1)
    }
}

/// `IsMisaligned`: whether `rva` is not a multiple of `align`.
fn is_misaligned(rva: RvaT, align: ArmAlign) -> bool {
    (rva & align.mask()) != 0
}

/// `GetThumb2InstructionSize`: given THUMB2 instruction `code16`, returns 2 if
/// it is a 16-bit THUMB2 instruction, or 4 if it is a 32-bit THUMB2 instruction.
pub fn get_thumb2_instruction_size(code16: u16) -> usize {
    if (code16 & 0xF000) == 0xF000 || (code16 & 0xF800) == 0xE800 {
        4
    } else {
        2
    }
}

/// The types of rel32 addresses. Each address type is one kind of instruction.
pub trait ArmAddrType: Copy + Eq + std::fmt::Debug {
    /// `kAddrNone`: no address type.
    const NONE: Self;
    /// The value of the type, as `static_cast<uint32_t>` gives it.
    fn to_u32(self) -> u32;
}

/// `AArch32Rel32Translator::AddrType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AArch32AddrType {
    /// `kAddrA24`: ARM mode, 24-bit displacement.
    A24 = 0,
    /// `kAddrT8`: THUMB2, 16-bit instruction, 8-bit displacement.
    T8 = 1,
    /// `kAddrT11`: THUMB2, 16-bit instruction, 11-bit displacement.
    T11 = 2,
    /// `kAddrT20`: THUMB2, 32-bit instruction, 20-bit displacement.
    T20 = 3,
    /// `kAddrT24`: THUMB2, 32-bit instruction, 24-bit displacement.
    T24 = 4,
    /// `kAddrNone`.
    NoAddr = 0xFF,
}

impl ArmAddrType for AArch32AddrType {
    const NONE: Self = AArch32AddrType::NoAddr;
    fn to_u32(self) -> u32 {
        self as u32
    }
}

/// `AArch64Rel32Translator::AddrType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AArch64AddrType {
    /// `kAddrImmd14`.
    Immd14 = 0,
    /// `kAddrImmd19`.
    Immd19 = 1,
    /// `kAddrImmd26`.
    Immd26 = 2,
    /// `kAddrNone`.
    NoAddr = 0xFF,
}

impl ArmAddrType for AArch64AddrType {
    const NONE: Self = AArch64AddrType::NoAddr;
    fn to_u32(self) -> u32 {
        self as u32
    }
}

/// A type of instruction code: 16 bits for THUMB2 and 32 bits for ARM and
/// AArch64.
pub trait ArmCode: Copy + Eq + std::fmt::Debug + Into<u64> {
    /// `sizeof(CodeT)`.
    const WIDTH: usize;
}

impl ArmCode for u16 {
    const WIDTH: usize = 2;
}

impl ArmCode for u32 {
    const WIDTH: usize = 4;
}

/// The strategies to process one rel32 address type (`ArmAddrTraits` in C++).
pub trait ArmAddrTraits {
    /// The type of the instruction code.
    type Code: ArmCode;
    /// The type of the address.
    type AddrType: ArmAddrType;
    /// `kAddrType`.
    const ADDR_TYPE: Self::AddrType;

    /// `Fetch`: the instruction code at `view[idx]`.
    fn fetch(view: ConstBufferView<'_>, idx: OffsetT) -> Self::Code;
    /// `Store`: writes the instruction code at `view[idx]`.
    fn store(view: &mut MutableBufferView<'_>, idx: OffsetT, code: Self::Code);
    /// `Decode`: the displacement of `code`, and its alignment. `Fail` if `code`
    /// is not an instruction of this type. `disp` is written only on success.
    fn decode(code: Self::Code, disp: &mut ArmDispT) -> ArmAlign;
    /// `Encode`: sets the displacement of `code` to `disp`. Returns false, and
    /// leaves `code` unchanged, if `code` is not of this type or `disp` does not
    /// fit.
    fn encode(disp: ArmDispT, code: &mut Self::Code) -> bool;
    /// `Read`: the target RVA of the instruction `code` at `instr_rva`.
    fn read(instr_rva: RvaT, code: Self::Code, target_rva: &mut RvaT) -> bool;
    /// `Write`: sets the target of `code` at `instr_rva` to `target_rva`.
    fn write(instr_rva: RvaT, target_rva: RvaT, code: &mut Self::Code) -> bool;
}

/// A translator for ARM mode and THUMB2 mode, with functions that translate
/// among `code`, `disp` and `target_rva`.
///
/// The C++ class has no state, so this type is a unit struct.
#[derive(Clone, Copy, Debug, Default)]
pub struct AArch32Rel32Translator;

/// The displacement of an instruction in ARM mode: `target = instr + 8 + disp`.
fn get_arm_target_rva_from_disp(instr_rva: RvaT, disp: ArmDispT, align: ArmAlign) -> RvaT {
    let ret = instr_rva.wrapping_add(8).wrapping_add(disp as u32);
    debug_assert_ne!(align, ArmAlign::Fail);
    // Align down.
    ret.wrapping_sub(ret & align.mask())
}

/// The displacement of an instruction in THUMB2 mode: `target = instr + 4 + disp`.
fn get_thumb2_target_rva_from_disp(instr_rva: RvaT, disp: ArmDispT, align: ArmAlign) -> RvaT {
    let ret = instr_rva.wrapping_add(4).wrapping_add(disp as u32);
    debug_assert_ne!(align, ArmAlign::Fail);
    // Align down.
    ret.wrapping_sub(ret & align.mask())
}

/// The displacement in ARM mode of a target: `disp = target - (instr + 8)`,
/// aligned up.
fn get_arm_disp_from_target_rva(instr_rva: RvaT, target_rva: RvaT, align: ArmAlign) -> ArmDispT {
    let ret = (target_rva as ArmDispT).wrapping_sub(instr_rva.wrapping_add(8) as ArmDispT);
    debug_assert_ne!(align, ArmAlign::Fail);
    // Align up.
    ret.wrapping_add(ret.wrapping_neg() & (align.mask() as ArmDispT))
}

/// The displacement in THUMB2 mode of a target: `disp = target - (instr + 4)`,
/// aligned up.
fn get_thumb2_disp_from_target_rva(instr_rva: RvaT, target_rva: RvaT, align: ArmAlign) -> ArmDispT {
    let ret = (target_rva as ArmDispT).wrapping_sub(instr_rva.wrapping_add(4) as ArmDispT);
    debug_assert_ne!(align, ArmAlign::Fail);
    // Align up.
    ret.wrapping_add(ret.wrapping_neg() & (align.mask() as ArmDispT))
}

impl AArch32Rel32Translator {
    /// Fetches the 32-bit ARM instruction `code` at `view[idx]`.
    pub fn fetch_arm_code32(view: ConstBufferView<'_>, idx: OffsetT) -> u32 {
        view.read::<u32>(idx as usize)
    }

    /// Fetches the 16-bit THUMB2 instruction `code` at `view[idx]`.
    pub fn fetch_thumb2_code16(view: ConstBufferView<'_>, idx: OffsetT) -> u16 {
        view.read::<u16>(idx as usize)
    }

    /// Fetches the 32-bit THUMB2 instruction `code` at `view[idx]`.
    ///
    /// By convention, 32-bit THUMB2 instructions are written as `[byte3, byte2,
    /// byte1, byte0]`. However, on a little-endian machine the in-memory
    /// representation is `[byte2, byte3, byte0, byte1]`.
    pub fn fetch_thumb2_code32(view: ConstBufferView<'_>, idx: OffsetT) -> u32 {
        (u32::from(view.read::<u16>(idx as usize)) << 16)
            | u32::from(view.read::<u16>(idx as usize + 2))
    }

    /// Stores the 32-bit ARM instruction `code` to `view[idx]`.
    pub fn store_arm_code32(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u32) {
        view.write::<u32>(idx as usize, code);
    }

    /// Stores the 16-bit THUMB2 instruction `code` to `view[idx]`.
    pub fn store_thumb2_code16(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u16) {
        view.write::<u16>(idx as usize, code);
    }

    /// Stores the 32-bit THUMB2 instruction `code` to `view[idx]`, as two
    /// halfwords (see [`Self::fetch_thumb2_code32`]).
    pub fn store_thumb2_code32(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u32) {
        view.write::<u16>(idx as usize, (code >> 16) as u16);
        view.write::<u16>(idx as usize + 2, (code & 0xFFFF) as u16);
    }

    /// Decodes a B, BL or BLX (encodings A1 and A2) in ARM mode.
    pub fn decode_a24(code32: u32, disp: &mut ArmDispT) -> ArmAlign {
        // Handle multiple instructions. Let cccc != 1111:
        // B encoding A1:
        //   Code:         cccc1010 Siiiiiii iiiiiiii iiiiiiii
        //   Displacement: SSSSSSSi iiiiiiii iiiiiiii iiiiii00
        // BL encoding A1:
        //   Code:         cccc1011 Siiiiiii iiiiiiii iiiiiiii
        //   Displacement: SSSSSSSi iiiiiiii iiiiiiii iiiiii00
        // BLX encoding A2:
        //   Code:         1111101H Siiiiiii iiiiiiii iiiiiiii
        //   Displacement: SSSSSSSi iiiiiiii iiiiiiii iiiiiiH0
        let bits = get_unsigned_bits::<24, 27, u32>(code32);
        if bits == 0xA || bits == 0xB {
            // B, BL, or BLX.
            let mut d = get_signed_bits::<0, 23, u32>(code32) << 2;
            let cond = get_unsigned_bits::<28, 31, u32>(code32);
            if cond == 0xF {
                // BLX.
                let h = get_bit::<24, u32>(code32);
                d |= (h << 1) as ArmDispT;
                *disp = d;
                return ArmAlign::Align2;
            }
            *disp = d;
            return ArmAlign::Align4;
        }
        ArmAlign::Fail
    }

    /// Encodes a displacement into a B, BL or BLX (encodings A1 and A2) in ARM
    /// mode.
    pub fn encode_a24(disp: ArmDispT, code32: &mut u32) -> bool {
        let mut t = *code32;
        let bits = get_unsigned_bits::<24, 27, u32>(t);
        if bits == 0xA || bits == 0xB {
            // B, BL, or BLX.
            if !signed_fit(26, disp) {
                // Detect overflow.
                return false;
            }
            let cond = get_unsigned_bits::<28, 31, u32>(t);
            if cond == 0xF {
                if disp % 2 != 0 {
                    // BLX (encoding A2) requires 2-byte alignment.
                    return false;
                }
                let h = get_bit::<1, i32>(disp) as u32;
                t = (t & 0xFEFF_FFFF) | (h << 24);
            } else if disp % 4 != 0 {
                // B and BL require 4-byte alignment.
                return false;
            }
            t = (t & 0xFF00_0000) | (((disp >> 2) as u32) & 0x00FF_FFFF);
            *code32 = t;
            return true;
        }
        false
    }

    /// Reads the target of a B, BL or BLX in ARM mode.
    pub fn read_a24(instr_rva: RvaT, code32: u32, target_rva: &mut RvaT) -> bool {
        let instr_align = ArmAlign::Align4;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        let mut disp = 0;
        let target_align = Self::decode_a24(code32, &mut disp);
        if target_align == ArmAlign::Fail {
            return false;
        }
        *target_rva = get_arm_target_rva_from_disp(instr_rva, disp, target_align);
        true
    }

    /// Writes the target of a B, BL or BLX in ARM mode.
    pub fn write_a24(instr_rva: RvaT, target_rva: RvaT, code32: &mut u32) -> bool {
        let instr_align = ArmAlign::Align4;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        // Dummy decode to get |target_align|.
        let mut dummy_disp = 0;
        let target_align = Self::decode_a24(*code32, &mut dummy_disp);
        if target_align == ArmAlign::Fail || is_misaligned(target_rva, target_align) {
            return false;
        }
        let disp = get_arm_disp_from_target_rva(instr_rva, target_rva, target_align);
        Self::encode_a24(disp, code32)
    }

    /// Decodes a B encoding T1 (T8) in THUMB2 mode.
    pub fn decode_t8(code16: u16, disp: &mut ArmDispT) -> ArmAlign {
        if (code16 & 0xF000) == 0xD000 && (code16 & 0x0F00) != 0x0F00 {
            // B encoding T1:
            //   Code:         1101cccc Siiiiiii
            //   Displacement: SSSSSSSS SSSSSSSS SSSSSSSS iiiiiii0
            *disp = i32::from(get_signed_bits::<0, 7, u16>(code16)) << 1;
            return ArmAlign::Align2;
        }
        ArmAlign::Fail
    }

    /// Encodes a displacement into a B encoding T1 (T8).
    pub fn encode_t8(disp: ArmDispT, code16: &mut u16) -> bool {
        let mut t = *code16;
        if (t & 0xF000) == 0xD000 && (t & 0x0F00) != 0x0F00 {
            if disp % 2 != 0 {
                // Require 2-byte alignment.
                return false;
            }
            if !signed_fit(9, disp) {
                // Detect overflow.
                return false;
            }
            t = (t & 0xFF00) | (((disp >> 1) as u16) & 0x00FF);
            *code16 = t;
            return true;
        }
        false
    }

    /// Reads the target of a B encoding T1 (T8).
    pub fn read_t8(instr_rva: RvaT, code16: u16, target_rva: &mut RvaT) -> bool {
        let instr_align = ArmAlign::Align2;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        let mut disp = 0;
        let target_align = Self::decode_t8(code16, &mut disp);
        if target_align == ArmAlign::Fail {
            return false;
        }
        *target_rva = get_thumb2_target_rva_from_disp(instr_rva, disp, target_align);
        true
    }

    /// Writes the target of a B encoding T1 (T8).
    pub fn write_t8(instr_rva: RvaT, target_rva: RvaT, code16: &mut u16) -> bool {
        let instr_align = ArmAlign::Align2;
        let target_align = ArmAlign::Align2;
        if is_misaligned(instr_rva, instr_align) || is_misaligned(target_rva, target_align) {
            return false;
        }
        let disp = get_thumb2_disp_from_target_rva(instr_rva, target_rva, target_align);
        Self::encode_t8(disp, code16)
    }

    /// Decodes a B encoding T2 (T11) in THUMB2 mode.
    pub fn decode_t11(code16: u16, disp: &mut ArmDispT) -> ArmAlign {
        if (code16 & 0xF800) == 0xE000 {
            // B encoding T2:
            //   Code:         11100Sii iiiiiiii
            //   Displacement: SSSSSSSS SSSSSSSS SSSSSiii iiiiiii0
            *disp = i32::from(get_signed_bits::<0, 10, u16>(code16)) << 1;
            return ArmAlign::Align2;
        }
        ArmAlign::Fail
    }

    /// Encodes a displacement into a B encoding T2 (T11).
    pub fn encode_t11(disp: ArmDispT, code16: &mut u16) -> bool {
        let mut t = *code16;
        if (t & 0xF800) == 0xE000 {
            if disp % 2 != 0 {
                // Require 2-byte alignment.
                return false;
            }
            if !signed_fit(12, disp) {
                // Detect overflow.
                return false;
            }
            t = (t & 0xF800) | (((disp >> 1) as u16) & 0x07FF);
            *code16 = t;
            return true;
        }
        false
    }

    /// Reads the target of a B encoding T2 (T11).
    pub fn read_t11(instr_rva: RvaT, code16: u16, target_rva: &mut RvaT) -> bool {
        let instr_align = ArmAlign::Align2;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        let mut disp = 0;
        let target_align = Self::decode_t11(code16, &mut disp);
        if target_align == ArmAlign::Fail {
            return false;
        }
        *target_rva = get_thumb2_target_rva_from_disp(instr_rva, disp, target_align);
        true
    }

    /// Writes the target of a B encoding T2 (T11).
    pub fn write_t11(instr_rva: RvaT, target_rva: RvaT, code16: &mut u16) -> bool {
        let instr_align = ArmAlign::Align2;
        let target_align = ArmAlign::Align2;
        if is_misaligned(instr_rva, instr_align) || is_misaligned(target_rva, target_align) {
            return false;
        }
        let disp = get_thumb2_disp_from_target_rva(instr_rva, target_rva, target_align);
        Self::encode_t11(disp, code16)
    }

    /// Decodes a B encoding T3 (T20) in THUMB2 mode.
    pub fn decode_t20(code32: u32, disp: &mut ArmDispT) -> ArmAlign {
        if (code32 & 0xF800_D000) == 0xF000_8000 && (code32 & 0x03C0_0000) != 0x03C0_0000 {
            // B encoding T3. Note the reversal of "(J1)" and "(J2)".
            //   Code:         11110Scc cciiiiii 10(J1)0(J2)jjj jjjjjjjj
            //   Displacement: SSSSSSSS SSSS(J2)(J1)ii iiiijjjj jjjjjjj0
            let imm11 = get_unsigned_bits::<0, 10, u32>(code32); // jj...j.
            let j2 = get_bit::<11, u32>(code32);
            let j1 = get_bit::<13, u32>(code32);
            let imm6 = get_unsigned_bits::<16, 21, u32>(code32); // ii...i.
            let s = get_bit::<26, u32>(code32);
            let mut t = (imm6 << 12) | (imm11 << 1);
            t |= (s << 20) | (j2 << 19) | (j1 << 18);
            *disp = sign_extend(20, t as ArmDispT);
            return ArmAlign::Align2;
        }
        ArmAlign::Fail
    }

    /// Encodes a displacement into a B encoding T3 (T20).
    pub fn encode_t20(disp: ArmDispT, code32: &mut u32) -> bool {
        let mut t = *code32;
        if (t & 0xF800_D000) == 0xF000_8000 && (t & 0x03C0_0000) != 0x03C0_0000 {
            if disp % 2 != 0 {
                // Require 2-byte alignment.
                return false;
            }
            if !signed_fit(21, disp) {
                // Detect overflow.
                return false;
            }
            let s = get_bit::<20, i32>(disp) as u32;
            let j2 = get_bit::<19, i32>(disp) as u32;
            let j1 = get_bit::<18, i32>(disp) as u32;
            let imm6 = get_unsigned_bits::<12, 17, i32>(disp); // ii...i.
            let imm11 = get_unsigned_bits::<1, 11, i32>(disp); // jj...j.
            t &= 0xFBC0_D000;
            t |= (s << 26) | (imm6 << 16) | (j1 << 13) | (j2 << 11) | imm11;
            *code32 = t;
            return true;
        }
        false
    }

    /// Reads the target of a B encoding T3 (T20).
    pub fn read_t20(instr_rva: RvaT, code32: u32, target_rva: &mut RvaT) -> bool {
        let instr_align = ArmAlign::Align2;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        let mut disp = 0;
        let target_align = Self::decode_t20(code32, &mut disp);
        if target_align == ArmAlign::Fail {
            return false;
        }
        *target_rva = get_thumb2_target_rva_from_disp(instr_rva, disp, target_align);
        true
    }

    /// Writes the target of a B encoding T3 (T20).
    pub fn write_t20(instr_rva: RvaT, target_rva: RvaT, code32: &mut u32) -> bool {
        let instr_align = ArmAlign::Align2;
        let target_align = ArmAlign::Align2;
        if is_misaligned(instr_rva, instr_align) || is_misaligned(target_rva, target_align) {
            return false;
        }
        let disp = get_thumb2_disp_from_target_rva(instr_rva, target_rva, target_align);
        Self::encode_t20(disp, code32)
    }

    /// Decodes a B encoding T4, a BL encoding T1 or a BLX encoding T2 (T24) in
    /// THUMB2 mode.
    pub fn decode_t24(code32: u32, disp: &mut ArmDispT) -> ArmAlign {
        let bits = code32 & 0xF800_D000;
        if bits == 0xF000_9000 || bits == 0xF000_D000 || bits == 0xF000_C000 {
            // Let I1 = J1 ^ S ^ 1, I2 = J2 ^ S ^ 1.
            // B encoding T4:
            //   Code:         11110Sii iiiiiiii 10(J1)1(J2)jjj jjjjjjjj
            //   Displacement: SSSSSSSS (I1)(I2)iiiiii iiiijjjj jjjjjjj0
            // BL encoding T1:
            //   Code:         11110Sii iiiiiiii 11(J1)1(J2)jjj jjjjjjjj
            //   Displacement: SSSSSSSS (I1)(I2)iiiiii iiiijjjj jjjjjjj0
            // BLX encoding T2: H should be 0:
            //   Code:         11110Sii iiiiiiii 11(J1)0(J2)jjj jjjjjjjH
            //   Displacement: SSSSSSSS (I1)(I2)iiiiii iiiijjjj jjjjjjH0
            let imm11 = get_unsigned_bits::<0, 10, u32>(code32); // jj...j.
            let j2 = get_bit::<11, u32>(code32);
            let j1 = get_bit::<13, u32>(code32);
            let imm10 = get_unsigned_bits::<16, 25, u32>(code32); // ii...i.
            let s = get_bit::<26, u32>(code32);
            let mut t = (imm10 << 12) | (imm11 << 1);
            t |= (s << 24) | ((j1 ^ s ^ 1) << 23) | ((j2 ^ s ^ 1) << 22);
            let t = sign_extend(24, t as ArmDispT) as u32;

            // BLX encoding T2 requires final target to be 4-byte aligned by
            // rounding downward. This is applied to |t| *after* clipping.
            let mut target_align = ArmAlign::Align2;
            if bits == 0xF000_C000 {
                let h = get_bit::<0, u32>(code32);
                if h != 0 {
                    return ArmAlign::Fail; // Illegal instruction: H must be 0.
                }
                target_align = ArmAlign::Align4;
            }
            *disp = t as ArmDispT;
            return target_align;
        }
        ArmAlign::Fail
    }

    /// Encodes a displacement into a B, BL or BLX encoding T2 (T24).
    pub fn encode_t24(disp: ArmDispT, code32: &mut u32) -> bool {
        let mut t = *code32;
        let bits = t & 0xF800_D000;
        if bits == 0xF000_9000 || bits == 0xF000_D000 || bits == 0xF000_C000 {
            if disp % 2 != 0 {
                // Require 2-byte alignment.
                return false;
            }
            // BLX encoding T2 requires H == 0, and that |disp| results in
            // |target_rva| with a 4-byte aligned address.
            if bits == 0xF000_C000 {
                let h = get_bit::<1, i32>(disp);
                if h != 0 {
                    return false; // Illegal |disp|: H must be 0.
                }
            }
            if !signed_fit(25, disp) {
                // Detect overflow.
                return false;
            }
            let imm11 = get_unsigned_bits::<1, 11, i32>(disp); // jj...j.
            let imm10 = get_unsigned_bits::<12, 21, i32>(disp); // ii...i.
            let i2 = get_bit::<22, i32>(disp) as u32;
            let i1 = get_bit::<23, i32>(disp) as u32;
            let s = get_bit::<24, i32>(disp) as u32;
            t &= 0xF800_D000;
            t |= (s << 26) | (imm10 << 16) | ((i1 ^ s ^ 1) << 13) | ((i2 ^ s ^ 1) << 11) | imm11;
            *code32 = t;
            return true;
        }
        false
    }

    /// Reads the target of a B, BL or BLX encoding T2 (T24).
    pub fn read_t24(instr_rva: RvaT, code32: u32, target_rva: &mut RvaT) -> bool {
        let instr_align = ArmAlign::Align2;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        let mut disp = 0;
        let target_align = Self::decode_t24(code32, &mut disp);
        if target_align == ArmAlign::Fail {
            return false;
        }
        *target_rva = get_thumb2_target_rva_from_disp(instr_rva, disp, target_align);
        true
    }

    /// Writes the target of a B, BL or BLX encoding T2 (T24).
    pub fn write_t24(instr_rva: RvaT, target_rva: RvaT, code32: &mut u32) -> bool {
        let instr_align = ArmAlign::Align2;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        // Dummy decode to get |target_align|.
        let mut dummy_disp = 0;
        let target_align = Self::decode_t24(*code32, &mut dummy_disp);
        if target_align == ArmAlign::Fail || is_misaligned(target_rva, target_align) {
            return false;
        }
        let disp = get_thumb2_disp_from_target_rva(instr_rva, target_rva, target_align);
        Self::encode_t24(disp, code32)
    }
}

/// `AArch32Rel32Translator::AddrTraitsA24`.
#[derive(Clone, Copy, Debug)]
pub struct AddrTraitsA24;

/// `AArch32Rel32Translator::AddrTraitsT8`.
#[derive(Clone, Copy, Debug)]
pub struct AddrTraitsT8;

/// `AArch32Rel32Translator::AddrTraitsT11`.
#[derive(Clone, Copy, Debug)]
pub struct AddrTraitsT11;

/// `AArch32Rel32Translator::AddrTraitsT20`.
#[derive(Clone, Copy, Debug)]
pub struct AddrTraitsT20;

/// `AArch32Rel32Translator::AddrTraitsT24`.
#[derive(Clone, Copy, Debug)]
pub struct AddrTraitsT24;

impl ArmAddrTraits for AddrTraitsA24 {
    type Code = u32;
    type AddrType = AArch32AddrType;
    const ADDR_TYPE: AArch32AddrType = AArch32AddrType::A24;
    fn fetch(view: ConstBufferView<'_>, idx: OffsetT) -> u32 {
        AArch32Rel32Translator::fetch_arm_code32(view, idx)
    }
    fn store(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u32) {
        AArch32Rel32Translator::store_arm_code32(view, idx, code);
    }
    fn decode(code: u32, disp: &mut ArmDispT) -> ArmAlign {
        AArch32Rel32Translator::decode_a24(code, disp)
    }
    fn encode(disp: ArmDispT, code: &mut u32) -> bool {
        AArch32Rel32Translator::encode_a24(disp, code)
    }
    fn read(instr_rva: RvaT, code: u32, target_rva: &mut RvaT) -> bool {
        AArch32Rel32Translator::read_a24(instr_rva, code, target_rva)
    }
    fn write(instr_rva: RvaT, target_rva: RvaT, code: &mut u32) -> bool {
        AArch32Rel32Translator::write_a24(instr_rva, target_rva, code)
    }
}

impl ArmAddrTraits for AddrTraitsT8 {
    type Code = u16;
    type AddrType = AArch32AddrType;
    const ADDR_TYPE: AArch32AddrType = AArch32AddrType::T8;
    fn fetch(view: ConstBufferView<'_>, idx: OffsetT) -> u16 {
        AArch32Rel32Translator::fetch_thumb2_code16(view, idx)
    }
    fn store(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u16) {
        AArch32Rel32Translator::store_thumb2_code16(view, idx, code);
    }
    fn decode(code: u16, disp: &mut ArmDispT) -> ArmAlign {
        AArch32Rel32Translator::decode_t8(code, disp)
    }
    fn encode(disp: ArmDispT, code: &mut u16) -> bool {
        AArch32Rel32Translator::encode_t8(disp, code)
    }
    fn read(instr_rva: RvaT, code: u16, target_rva: &mut RvaT) -> bool {
        AArch32Rel32Translator::read_t8(instr_rva, code, target_rva)
    }
    fn write(instr_rva: RvaT, target_rva: RvaT, code: &mut u16) -> bool {
        AArch32Rel32Translator::write_t8(instr_rva, target_rva, code)
    }
}

impl ArmAddrTraits for AddrTraitsT11 {
    type Code = u16;
    type AddrType = AArch32AddrType;
    const ADDR_TYPE: AArch32AddrType = AArch32AddrType::T11;
    fn fetch(view: ConstBufferView<'_>, idx: OffsetT) -> u16 {
        AArch32Rel32Translator::fetch_thumb2_code16(view, idx)
    }
    fn store(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u16) {
        AArch32Rel32Translator::store_thumb2_code16(view, idx, code);
    }
    fn decode(code: u16, disp: &mut ArmDispT) -> ArmAlign {
        AArch32Rel32Translator::decode_t11(code, disp)
    }
    fn encode(disp: ArmDispT, code: &mut u16) -> bool {
        AArch32Rel32Translator::encode_t11(disp, code)
    }
    fn read(instr_rva: RvaT, code: u16, target_rva: &mut RvaT) -> bool {
        AArch32Rel32Translator::read_t11(instr_rva, code, target_rva)
    }
    fn write(instr_rva: RvaT, target_rva: RvaT, code: &mut u16) -> bool {
        AArch32Rel32Translator::write_t11(instr_rva, target_rva, code)
    }
}

impl ArmAddrTraits for AddrTraitsT20 {
    type Code = u32;
    type AddrType = AArch32AddrType;
    const ADDR_TYPE: AArch32AddrType = AArch32AddrType::T20;
    fn fetch(view: ConstBufferView<'_>, idx: OffsetT) -> u32 {
        AArch32Rel32Translator::fetch_thumb2_code32(view, idx)
    }
    fn store(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u32) {
        AArch32Rel32Translator::store_thumb2_code32(view, idx, code);
    }
    fn decode(code: u32, disp: &mut ArmDispT) -> ArmAlign {
        AArch32Rel32Translator::decode_t20(code, disp)
    }
    fn encode(disp: ArmDispT, code: &mut u32) -> bool {
        AArch32Rel32Translator::encode_t20(disp, code)
    }
    fn read(instr_rva: RvaT, code: u32, target_rva: &mut RvaT) -> bool {
        AArch32Rel32Translator::read_t20(instr_rva, code, target_rva)
    }
    fn write(instr_rva: RvaT, target_rva: RvaT, code: &mut u32) -> bool {
        AArch32Rel32Translator::write_t20(instr_rva, target_rva, code)
    }
}

impl ArmAddrTraits for AddrTraitsT24 {
    type Code = u32;
    type AddrType = AArch32AddrType;
    const ADDR_TYPE: AArch32AddrType = AArch32AddrType::T24;
    fn fetch(view: ConstBufferView<'_>, idx: OffsetT) -> u32 {
        AArch32Rel32Translator::fetch_thumb2_code32(view, idx)
    }
    fn store(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u32) {
        AArch32Rel32Translator::store_thumb2_code32(view, idx, code);
    }
    fn decode(code: u32, disp: &mut ArmDispT) -> ArmAlign {
        AArch32Rel32Translator::decode_t24(code, disp)
    }
    fn encode(disp: ArmDispT, code: &mut u32) -> bool {
        AArch32Rel32Translator::encode_t24(disp, code)
    }
    fn read(instr_rva: RvaT, code: u32, target_rva: &mut RvaT) -> bool {
        AArch32Rel32Translator::read_t24(instr_rva, code, target_rva)
    }
    fn write(instr_rva: RvaT, target_rva: RvaT, code: &mut u32) -> bool {
        AArch32Rel32Translator::write_t24(instr_rva, target_rva, code)
    }
}

/// A translator for AArch64, which is simpler than 32-bit ARM. Although
/// pointers are 64-bit, displacements are within 32-bit.
///
/// The C++ class has no state, so this type is a unit struct.
#[derive(Clone, Copy, Debug, Default)]
pub struct AArch64Rel32Translator;

impl AArch64Rel32Translator {
    /// Fetches the 32-bit instruction `code` at `view[idx]`.
    pub fn fetch_code32(view: ConstBufferView<'_>, idx: OffsetT) -> u32 {
        view.read::<u32>(idx as usize)
    }

    /// Stores the 32-bit instruction `code` to `view[idx]`.
    pub fn store_code32(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u32) {
        view.write::<u32>(idx as usize, code);
    }

    /// Decodes a TBZ or TBNZ (Immd14).
    pub fn decode_immd14(code32: u32, disp: &mut ArmDispT) -> ArmAlign {
        // TBZ:
        //   Code:         b0110110 bbbbbSii iiiiiiii iiittttt
        //   Displacement: SSSSSSSS SSSSSSSS Siiiiiii iiiiii00
        // TBNZ:
        //   Code:         b0110111 bbbbbSii iiiiiiii iiittttt
        //   Displacement: SSSSSSSS SSSSSSSS Siiiiiii iiiiii00
        let bits = code32 & 0x7F00_0000;
        if bits == 0x3600_0000 || bits == 0x3700_0000 {
            *disp = get_signed_bits::<5, 18, u32>(code32) << 2;
            return ArmAlign::Align4;
        }
        ArmAlign::Fail
    }

    /// Encodes a displacement into a TBZ or TBNZ (Immd14).
    pub fn encode_immd14(disp: ArmDispT, code32: &mut u32) -> bool {
        let mut t = *code32;
        let bits = t & 0x7F00_0000;
        if bits == 0x3600_0000 || bits == 0x3700_0000 {
            if disp % 4 != 0 {
                // Require 4-byte alignment.
                return false;
            }
            if !signed_fit(16, disp) {
                // Detect overflow.
                return false;
            }
            let imm14 = get_unsigned_bits::<2, 15, i32>(disp); // ii...i.
            t &= 0xFFF8_001F;
            t |= imm14 << 5;
            *code32 = t;
            return true;
        }
        false
    }

    /// Reads the target of a TBZ or TBNZ (Immd14).
    pub fn read_immd14(instr_rva: RvaT, code32: u32, target_rva: &mut RvaT) -> bool {
        let instr_align = ArmAlign::Align4;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        let mut disp = 0;
        if Self::decode_immd14(code32, &mut disp) == ArmAlign::Fail {
            return false;
        }
        *target_rva = get_target_rva_from_disp(instr_rva, disp);
        true
    }

    /// Writes the target of a TBZ or TBNZ (Immd14).
    pub fn write_immd14(instr_rva: RvaT, target_rva: RvaT, code32: &mut u32) -> bool {
        let instr_align = ArmAlign::Align4;
        let target_align = ArmAlign::Align4;
        if is_misaligned(instr_rva, instr_align) || is_misaligned(target_rva, target_align) {
            return false;
        }
        let disp = get_disp_from_target_rva(instr_rva, target_rva);
        Self::encode_immd14(disp, code32)
    }

    /// Decodes a B.cond, CBZ or CBNZ (Immd19).
    pub fn decode_immd19(code32: u32, disp: &mut ArmDispT) -> ArmAlign {
        // B.cond:
        //   Code:         01010100 Siiiiiii iiiiiiii iii0cccc
        //   Displacement: SSSSSSSS SSSSiiii iiiiiiii iiiiii00
        // CBZ:
        //   Code:         z0110100 Siiiiiii iiiiiiii iiittttt
        //   Displacement: SSSSSSSS SSSSiiii iiiiiiii iiiiii00
        // CBNZ:
        //   Code:         z0110101 Siiiiiii iiiiiiii iiittttt
        //   Displacement: SSSSSSSS SSSSiiii iiiiiiii iiiiii00
        let bits1 = code32 & 0xFF00_0010;
        let bits2 = code32 & 0x7F00_0000;
        if bits1 == 0x5400_0000 || bits2 == 0x3400_0000 || bits2 == 0x3500_0000 {
            *disp = get_signed_bits::<5, 23, u32>(code32) << 2;
            return ArmAlign::Align4;
        }
        ArmAlign::Fail
    }

    /// Encodes a displacement into a B.cond, CBZ or CBNZ (Immd19).
    pub fn encode_immd19(disp: ArmDispT, code32: &mut u32) -> bool {
        let mut t = *code32;
        let bits1 = t & 0xFF00_0010;
        let bits2 = t & 0x7F00_0000;
        if bits1 == 0x5400_0000 || bits2 == 0x3400_0000 || bits2 == 0x3500_0000 {
            if disp % 4 != 0 {
                // Require 4-byte alignment.
                return false;
            }
            if !signed_fit(21, disp) {
                // Detect overflow.
                return false;
            }
            let imm19 = get_unsigned_bits::<2, 20, i32>(disp); // ii...i.
            t &= 0xFF00_001F;
            t |= imm19 << 5;
            *code32 = t;
            return true;
        }
        false
    }

    /// Reads the target of a B.cond, CBZ or CBNZ (Immd19).
    pub fn read_immd19(instr_rva: RvaT, code32: u32, target_rva: &mut RvaT) -> bool {
        let instr_align = ArmAlign::Align4;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        let mut disp = 0;
        if Self::decode_immd19(code32, &mut disp) == ArmAlign::Fail {
            return false;
        }
        *target_rva = get_target_rva_from_disp(instr_rva, disp);
        true
    }

    /// Writes the target of a B.cond, CBZ or CBNZ (Immd19).
    pub fn write_immd19(instr_rva: RvaT, target_rva: RvaT, code32: &mut u32) -> bool {
        let instr_align = ArmAlign::Align4;
        let target_align = ArmAlign::Align4;
        if is_misaligned(instr_rva, instr_align) || is_misaligned(target_rva, target_align) {
            return false;
        }
        let disp = get_disp_from_target_rva(instr_rva, target_rva);
        Self::encode_immd19(disp, code32)
    }

    /// Decodes a B or BL (Immd26).
    pub fn decode_immd26(code32: u32, disp: &mut ArmDispT) -> ArmAlign {
        // B:
        //   Code:         000101Si iiiiiiii iiiiiiii iiiiiiii
        //   Displacement: SSSSSiii iiiiiiii iiiiiiii iiiiii00
        // BL:
        //   Code:         100101Si iiiiiiii iiiiiiii iiiiiiii
        //   Displacement: SSSSSiii iiiiiiii iiiiiiii iiiiii00
        let bits = code32 & 0xFC00_0000;
        if bits == 0x1400_0000 || bits == 0x9400_0000 {
            *disp = get_signed_bits::<0, 25, u32>(code32) << 2;
            return ArmAlign::Align4;
        }
        ArmAlign::Fail
    }

    /// Encodes a displacement into a B or BL (Immd26).
    pub fn encode_immd26(disp: ArmDispT, code32: &mut u32) -> bool {
        let mut t = *code32;
        let bits = t & 0xFC00_0000;
        if bits == 0x1400_0000 || bits == 0x9400_0000 {
            if disp % 4 != 0 {
                // Require 4-byte alignment.
                return false;
            }
            if !signed_fit(28, disp) {
                // Detect overflow.
                return false;
            }
            let imm26 = get_unsigned_bits::<2, 27, i32>(disp); // ii...i.
            t &= 0xFC00_0000;
            t |= imm26;
            *code32 = t;
            return true;
        }
        false
    }

    /// Reads the target of a B or BL (Immd26).
    pub fn read_immd26(instr_rva: RvaT, code32: u32, target_rva: &mut RvaT) -> bool {
        let instr_align = ArmAlign::Align4;
        if is_misaligned(instr_rva, instr_align) {
            return false;
        }
        let mut disp = 0;
        if Self::decode_immd26(code32, &mut disp) == ArmAlign::Fail {
            return false;
        }
        *target_rva = get_target_rva_from_disp(instr_rva, disp);
        true
    }

    /// Writes the target of a B or BL (Immd26).
    pub fn write_immd26(instr_rva: RvaT, target_rva: RvaT, code32: &mut u32) -> bool {
        let instr_align = ArmAlign::Align4;
        let target_align = ArmAlign::Align4;
        if is_misaligned(instr_rva, instr_align) || is_misaligned(target_rva, target_align) {
            return false;
        }
        let disp = get_disp_from_target_rva(instr_rva, target_rva);
        Self::encode_immd26(disp, code32)
    }

    /// `GetTargetRvaFromDisp`: `instr_rva + disp`.
    pub fn get_target_rva_from_disp(instr_rva: RvaT, disp: ArmDispT) -> RvaT {
        get_target_rva_from_disp(instr_rva, disp)
    }

    /// `GetDispFromTargetRva`: `target_rva - instr_rva`.
    pub fn get_disp_from_target_rva(instr_rva: RvaT, target_rva: RvaT) -> ArmDispT {
        get_disp_from_target_rva(instr_rva, target_rva)
    }
}

/// `instr_rva + disp`, with the C++ wrap-around.
fn get_target_rva_from_disp(instr_rva: RvaT, disp: ArmDispT) -> RvaT {
    instr_rva.wrapping_add(disp as u32)
}

/// `target_rva - instr_rva`, with the C++ wrap-around.
fn get_disp_from_target_rva(instr_rva: RvaT, target_rva: RvaT) -> ArmDispT {
    target_rva.wrapping_sub(instr_rva) as ArmDispT
}

/// `AArch64Rel32Translator::AddrTraitsImmd14`.
#[derive(Clone, Copy, Debug)]
pub struct AddrTraitsImmd14;

/// `AArch64Rel32Translator::AddrTraitsImmd19`.
#[derive(Clone, Copy, Debug)]
pub struct AddrTraitsImmd19;

/// `AArch64Rel32Translator::AddrTraitsImmd26`.
#[derive(Clone, Copy, Debug)]
pub struct AddrTraitsImmd26;

impl ArmAddrTraits for AddrTraitsImmd14 {
    type Code = u32;
    type AddrType = AArch64AddrType;
    const ADDR_TYPE: AArch64AddrType = AArch64AddrType::Immd14;
    fn fetch(view: ConstBufferView<'_>, idx: OffsetT) -> u32 {
        AArch64Rel32Translator::fetch_code32(view, idx)
    }
    fn store(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u32) {
        AArch64Rel32Translator::store_code32(view, idx, code);
    }
    fn decode(code: u32, disp: &mut ArmDispT) -> ArmAlign {
        AArch64Rel32Translator::decode_immd14(code, disp)
    }
    fn encode(disp: ArmDispT, code: &mut u32) -> bool {
        AArch64Rel32Translator::encode_immd14(disp, code)
    }
    fn read(instr_rva: RvaT, code: u32, target_rva: &mut RvaT) -> bool {
        AArch64Rel32Translator::read_immd14(instr_rva, code, target_rva)
    }
    fn write(instr_rva: RvaT, target_rva: RvaT, code: &mut u32) -> bool {
        AArch64Rel32Translator::write_immd14(instr_rva, target_rva, code)
    }
}

impl ArmAddrTraits for AddrTraitsImmd19 {
    type Code = u32;
    type AddrType = AArch64AddrType;
    const ADDR_TYPE: AArch64AddrType = AArch64AddrType::Immd19;
    fn fetch(view: ConstBufferView<'_>, idx: OffsetT) -> u32 {
        AArch64Rel32Translator::fetch_code32(view, idx)
    }
    fn store(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u32) {
        AArch64Rel32Translator::store_code32(view, idx, code);
    }
    fn decode(code: u32, disp: &mut ArmDispT) -> ArmAlign {
        AArch64Rel32Translator::decode_immd19(code, disp)
    }
    fn encode(disp: ArmDispT, code: &mut u32) -> bool {
        AArch64Rel32Translator::encode_immd19(disp, code)
    }
    fn read(instr_rva: RvaT, code: u32, target_rva: &mut RvaT) -> bool {
        AArch64Rel32Translator::read_immd19(instr_rva, code, target_rva)
    }
    fn write(instr_rva: RvaT, target_rva: RvaT, code: &mut u32) -> bool {
        AArch64Rel32Translator::write_immd19(instr_rva, target_rva, code)
    }
}

impl ArmAddrTraits for AddrTraitsImmd26 {
    type Code = u32;
    type AddrType = AArch64AddrType;
    const ADDR_TYPE: AArch64AddrType = AArch64AddrType::Immd26;
    fn fetch(view: ConstBufferView<'_>, idx: OffsetT) -> u32 {
        AArch64Rel32Translator::fetch_code32(view, idx)
    }
    fn store(view: &mut MutableBufferView<'_>, idx: OffsetT, code: u32) {
        AArch64Rel32Translator::store_code32(view, idx, code);
    }
    fn decode(code: u32, disp: &mut ArmDispT) -> ArmAlign {
        AArch64Rel32Translator::decode_immd26(code, disp)
    }
    fn encode(disp: ArmDispT, code: &mut u32) -> bool {
        AArch64Rel32Translator::encode_immd26(disp, code)
    }
    fn read(instr_rva: RvaT, code: u32, target_rva: &mut RvaT) -> bool {
        AArch64Rel32Translator::read_immd26(instr_rva, code, target_rva)
    }
    fn write(instr_rva: RvaT, target_rva: RvaT, code: &mut u32) -> bool {
        AArch64Rel32Translator::write_immd26(instr_rva, target_rva, code)
    }
}

#[cfg(test)]
mod tests;
