// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `arm_utils`, ported from `arm_utils_unittest.cc`.

use super::*;
use components_signin_s1::buffer_view::{ConstBufferView, MutableBufferView};
use components_zucchini_s1::address_translator::INVALID_RVA;
use std::collections::BTreeMap;

// "Clean slate" |code|s for branch instruction encodings with |disp| = 0, and
// if applicable, |cond| = 0.
const CLEAN_SLATE_B_A1: u32 = 0x0A00_0000; // A24.
const CLEAN_SLATE_BL_A1: u32 = 0x0B00_0000; // A24.
const CLEAN_SLATE_BLX_A2: u32 = 0xFA00_0000; // A24.
const CLEAN_SLATE_B_T1: u16 = 0xD000; // T8.
const CLEAN_SLATE_B_T2: u16 = 0xE000; // T11.
const CLEAN_SLATE_B_T3: u32 = 0xF000_8000; // T20.
                                           // For T24 encodings, |disp| = 0 means J1 = J2 = 1, so include 0x00002800.
const CLEAN_SLATE_B_T4: u32 = 0xF000_9000 | 0x0000_2800; // T24.
const CLEAN_SLATE_BL_T1: u32 = 0xF000_D000 | 0x0000_2800; // T24.
const CLEAN_SLATE_BLX_T2: u32 = 0xF000_C000 | 0x0000_2800; // T24.
                                                           // For AArch64.
const CLEAN_SLATE_64_TBZW: u32 = 0x3600_0000; // Immd14.
const CLEAN_SLATE_64_TBZZ: u32 = 0xB600_0000; // Immd14.
const CLEAN_SLATE_64_TBNZW: u32 = 0x3700_0000; // Immd14.
const CLEAN_SLATE_64_TBNZZ: u32 = 0xB700_0000; // Immd14.
const CLEAN_SLATE_64_BCOND: u32 = 0x5400_0000; // Immd19.
const CLEAN_SLATE_64_CBZW: u32 = 0x3400_0000; // Immd19.
const CLEAN_SLATE_64_CBZZ: u32 = 0xB400_0000; // Immd19.
const CLEAN_SLATE_64_CBNZW: u32 = 0x3500_0000; // Immd19.
const CLEAN_SLATE_64_CBNZZ: u32 = 0xB500_0000; // Immd19.
const CLEAN_SLATE_64_B: u32 = 0x1400_0000; // Immd26.
const CLEAN_SLATE_64_BL: u32 = 0x9400_0000; // Immd26.
                                            // Special case: Cond = 0xE => AL.
const CLEAN_SLATE_BAL_A1: u32 = CLEAN_SLATE_B_A1 | (0xE << 28);

/// Conversions between the code types and `u32`, for the generic helpers.
trait CodeOps: ArmCode {
    fn from_u32(v: u32) -> Self;
    fn to_u32(self) -> u32;
}

impl CodeOps for u16 {
    fn from_u32(v: u32) -> Self {
        v as u16
    }
    fn to_u32(self) -> u32 {
        u32::from(self)
    }
}

impl CodeOps for u32 {
    fn from_u32(v: u32) -> Self {
        v
    }
    fn to_u32(self) -> u32 {
        self
    }
}

/// `SplitBits()`: extracts the components of `value` by `pattern`. Returns
/// `None` if the bits do not match the pattern.
///
/// Rules for `pattern`:
/// * Spaces are ignored.
/// * `.` means "don't care".
/// * `0` and `1` are expected literals; a mismatch is a failure.
/// * A variable name is a single letter, or `(var)` for a longer name.
/// * An uppercase variable is a singleton bit, which must be the same wherever
///   it is repeated.
/// * A lowercase variable spans several bits, which keep their order (big
///   endian).
fn split_bits(pattern: &str, value: u32) -> Option<BTreeMap<String, u32>> {
    // Split |pattern| into |token_list|.
    let mut token_list: Vec<String> = Vec::new();
    let mut bracket_start: Option<usize> = None;
    for (i, ch) in pattern.bytes().enumerate() {
        match bracket_start {
            None => {
                if ch == b'(' {
                    bracket_start = Some(i + 1);
                } else if ch != b' ' {
                    token_list.push(String::from(ch as char));
                }
            }
            Some(start) => {
                if ch == b')' {
                    token_list.push(pattern[start..i].to_string());
                    bracket_start = None;
                }
            }
        }
    }
    assert!(bracket_start.is_none(), "no dangling \"(\"");

    // Process each token.
    let num_tokens = token_list.len();
    assert!(num_tokens == 32 || (num_tokens == 16 && value <= 0xFFFF));
    let mut temp_components: BTreeMap<String, u32> = BTreeMap::new();
    for (i, token) in token_list.iter().enumerate() {
        assert!(!token.is_empty());
        let bit = (value >> (num_tokens - 1 - i)) & 1;
        let first = token.as_bytes()[0];
        if token == "0" || token == "1" {
            if first != b'0' + bit as u8 {
                return None; // Fail: Mismatch.
            }
        } else if first.is_ascii_uppercase() {
            match temp_components.get(token) {
                Some(&existing) => {
                    if existing != bit {
                        return None; // Fail: Singleton bit not uniform.
                    }
                }
                None => {
                    temp_components.insert(token.clone(), bit);
                }
            }
        } else if first.is_ascii_lowercase() {
            let entry = temp_components.entry(token.clone()).or_insert(0);
            *entry = (*entry << 1) | bit;
        } else if token != "." {
            return None; // Fail: Unrecognized token.
        }
    }
    Some(temp_components)
}

/// Tester for the ARM Encode and Decode functions for `disp` <-> `code`.
fn encode_decode_test<A: ArmAddrTraits>(
    disp_pattern: &str,
    toks_list: &[&str],
    instr_list: &[(&str, u32)],
    good_disp_list: &[ArmDispT],
    bad_disp_list: &[ArmDispT],
) where
    A::Code: CodeOps,
{
    for &(code_pattern, clean_slate) in instr_list {
        // Parse clean slate code bytes, and ensure it's well-formed.
        let clean_slate_code = A::Code::from_u32(clean_slate);
        assert!(split_bits(code_pattern, clean_slate).is_some());
        for &disp in good_disp_list {
            let mut code = clean_slate_code;
            // Encode |disp| to |code|.
            assert!(A::encode(disp, &mut code), "{disp}");
            // Extract components (performs consistency checks) and compare.
            let disp_components =
                split_bits(disp_pattern, disp as u32).expect("disp pattern matches");
            let code_components =
                split_bits(code_pattern, code.to_u32()).expect("code pattern matches");
            for tok in toks_list {
                assert!(disp_components.contains_key(*tok), "{tok}");
                assert!(code_components.contains_key(*tok), "{tok}");
                assert_eq!(disp_components[*tok], code_components[*tok], "{tok}");
            }
            // Decode |code| to |disp_out|, check fidelity.
            let mut disp_out = 0;
            assert_ne!(ArmAlign::Fail, A::decode(code, &mut disp_out));
            assert_eq!(disp, disp_out);
            // Sanity check: Re-encode |disp| into |code|, ensure no change.
            let code_copy = code;
            assert!(A::encode(disp, &mut code));
            assert_eq!(code_copy, code);
            // Encode 0, ensure we get clean slate |code| back.
            assert!(A::encode(0, &mut code));
            assert_eq!(clean_slate_code, code);
        }
        for &disp in bad_disp_list {
            let mut code = clean_slate_code;
            assert!(!A::encode(disp, &mut code), "{disp}");
            // Value does not get modified after failure.
            assert_eq!(clean_slate_code, code);
        }
    }
}

/// Tester for the ARM Write and Read functions for `target_rva` <-> `code`.
/// Expects a successful `write` for each pair, after which `read` recovers the
/// instruction RVA.
fn write_read_accept<A: ArmAddrTraits>(
    clean_slate_code: A::Code,
    instr_rva_list: &[RvaT],
    target_rva_list: &[RvaT],
) where
    A::Code: CodeOps,
{
    for &instr_rva in instr_rva_list {
        for &target_rva in target_rva_list {
            let mut code = clean_slate_code;
            // Write |target_rva| to |code|.
            assert!(A::write(instr_rva, target_rva, &mut code), "{target_rva}");
            let mut target_rva_out = INVALID_RVA;
            // Read |code| to |target_rva_out|, check fidelity.
            assert!(A::read(instr_rva, code, &mut target_rva_out));
            assert_eq!(target_rva, target_rva_out);
            // Sanity check: Rewrite |target_rva| into |code|, ensure no change.
            let code_copy = code;
            assert!(A::write(instr_rva, target_rva, &mut code));
            assert_eq!(code_copy, code);
        }
    }
}

/// Expects a failed `write` to `clean_slate_code` for each pair.
fn write_read_reject<A: ArmAddrTraits>(
    clean_slate_code: A::Code,
    instr_rva_list: &[RvaT],
    target_rva_list: &[RvaT],
) where
    A::Code: CodeOps,
{
    for &instr_rva in instr_rva_list {
        for &target_rva in target_rva_list {
            let mut code = clean_slate_code;
            assert!(!A::write(instr_rva, target_rva, &mut code), "{target_rva}");
            // Output variable is unmodified after failure.
            assert_eq!(clean_slate_code, code);
        }
    }
}

#[test]
fn split_bits_test() {
    // If |expected| == "BAD" then we expect failure.
    let run_test = |expected: &str, pattern: &str, value: u32| {
        let components = split_bits(pattern, value);
        if expected == "BAD" {
            assert!(components.is_none());
        } else {
            let components = components.expect("the pattern matches");
            let text: Vec<String> = components
                .iter()
                .map(|(k, v)| format!("{k}={v:X}"))
                .collect();
            assert_eq!(expected, text.join(","));
        }
    };
    run_test(
        "a=ABCD0123",
        "aaaaaaaa aaaaaaaa aaaaaaaa aaaaaaaa",
        0xABCD_0123,
    );
    run_test(
        "a=ABCD,b=123",
        "aaaaaaaa aaaaaaaa bbbbbbbb bbbbbbbb",
        0xABCD_0123,
    );
    run_test(
        "a=23,b=1,c=CD,d=AB",
        "dddddddd cccccccc bbbbbbbb aaaaaaaa",
        0xABCD_0123,
    );
    run_test("", "........ ........ ........ ........", 0xABCD_0123);
    run_test(
        "t=AC02",
        " tttt.... tt tt.... tttt....tttt....  ",
        0xABCD_0123,
    );
    run_test("a=8,b=C,c=E,d1=F", "aaaabbbb cccc(d1)(d1)(d1)(d1)", 0x8CEF);
    run_test("a=F,b=7,c=3,d1=1", "abc(d1)abc(d1) abc(d1)abc(d1)", 0x8CEF);
    run_test(
        "A1=0,X=1",
        "(A1)XX(A1) X(A1)(A1)(A1)   (X)(A1)(X)X(X)(X)X(A1)",
        0x68BE,
    );
    run_test(
        "BAD",
        "(A1)XX(A1) X(A1)(A1)(A1)   (X)(A1)(X)X(X)(X)X(A1)",
        0x68BF,
    );
    run_test(
        "BAD",
        "(A1)XX(A1) X(A1)(A1)(A1)   (X)(A1)(X)X(X)(X)X(A1)",
        0x683E,
    );
    run_test("A=1,B=0,a=C", "AAAAaaaa BBBB01..", 0xFC06);
    run_test("A=1,B=0,a=4", "AAAAaaaa BBBB01..", 0xF406);
    run_test("A=0,B=1,a=C", "AAAAaaaa BBBB01..", 0x0CF5);
    run_test("BAD", "AAAAaaaa BBBB01..", 0xEC06); // Non-uniform A.
    run_test("BAD", "AAAAaaaa BBBB01..", 0xFC16); // Non-uniform B.
    run_test("BAD", "AAAAaaaa BBBB01..", 0xFC02); // Constant mismatch.
}

#[test]
fn aarch32_fetch() {
    let bytes = [0x10u8, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE];
    let region = ConstBufferView::new(&bytes);
    assert_eq!(
        0x7654_3210,
        AArch32Rel32Translator::fetch_arm_code32(region, 0)
    );
    assert_eq!(
        0xFEDC_BA98,
        AArch32Rel32Translator::fetch_arm_code32(region, 4)
    );
    assert_eq!(
        0x3210,
        AArch32Rel32Translator::fetch_thumb2_code16(region, 0)
    );
    assert_eq!(
        0xFEDC,
        AArch32Rel32Translator::fetch_thumb2_code16(region, 6)
    );
    assert_eq!(
        0x3210_7654,
        AArch32Rel32Translator::fetch_thumb2_code32(region, 0)
    );
    assert_eq!(
        0xBA98_FEDC,
        AArch32Rel32Translator::fetch_thumb2_code32(region, 4)
    );
}

#[test]
fn aarch32_store() {
    let expected: [u8; 22] = [
        0xFF, 0xFF, 0xFF, 0xFF, // Padding.
        0x10, 0x32, 0x54, 0x76, // ARM 32-bit.
        0xFF, 0xFF, // Padding.
        0x42, 0x86, // THUMB2 16-bit.
        0xFF, 0xFF, // Padding.
        0xDC, 0xFE, 0x98, 0xBA, // THUMB2 32-bit.
        0xFF, 0xFF, 0xFF, 0xFF, // Padding.
    ];
    let mut bytes = [0xFFu8; 4 * 2 + 2 * 3 + 4 * 2];
    let mut region = MutableBufferView::new(&mut bytes);
    AArch32Rel32Translator::store_arm_code32(&mut region, 4, 0x7654_3210);
    AArch32Rel32Translator::store_thumb2_code16(&mut region, 10, 0x8642);
    AArch32Rel32Translator::store_thumb2_code32(&mut region, 14, 0xFEDC_BA98);
    assert_eq!(expected, bytes);
}

// Detailed test of Encode/Decode: Check valid and invalid |disp| for various
// clean slate |code| cases. Also check |disp| and |code| binary components,
// which in AArch32Rel32Translator comments.
#[test]
fn aarch32_encode_decode() {
    // A24 tests.
    for cond in 0..=0x0E {
        encode_decode_test::<AddrTraitsA24>(
            "SSSSSSSi iiiiiiii iiiiiiii iiiiii00",
            &["S", "i"],
            &[
                (
                    "cccc1010 Siiiiiii iiiiiiii iiiiiiii",
                    CLEAN_SLATE_B_A1 | (cond << 28),
                ),
                (
                    "cccc1011 Siiiiiii iiiiiiii iiiiiiii",
                    CLEAN_SLATE_BL_A1 | (cond << 28),
                ),
            ],
            &[0x01FF_FFFC, -0x0200_0000, 0, 4, -4, 0x40, 0x44],
            &[2, -2, 0x41, 0x42, 0x43, 0x0200_0000, -0x0200_0004],
        );
    }
    // BLX encoding A2, which has 2-byte alignment.
    encode_decode_test::<AddrTraitsA24>(
        "SSSSSSSi iiiiiiii iiiiiiii iiiiiiH0",
        &["S", "i", "H"],
        &[("1111101H Siiiiiii iiiiiiii iiiiiiii", CLEAN_SLATE_BLX_A2)],
        &[
            0x01FF_FFFC,
            0x01FF_FFFE,
            -0x0200_0000,
            0,
            2,
            -2,
            4,
            0x40,
            0x42,
        ],
        &[1, -1, 0x41, 0x43, 0x0200_0000, -0x0200_0002],
    );

    // T8 tests.
    for cond in 0..=0x0E {
        encode_decode_test::<AddrTraitsT8>(
            "SSSSSSSS SSSSSSSS SSSSSSSS iiiiiii0",
            &["S", "i"],
            &[(
                "1101cccc Siiiiiii",
                u32::from(CLEAN_SLATE_B_T1 | (cond << 8)),
            )],
            &[0x00FE, -0x0100, 0, 2, -2, 4, 0x40, 0x42],
            &[1, -1, 0x41, 0x43, 0x0100, -0x0102],
        );
    }
    encode_decode_test::<AddrTraitsT8>(
        "........ ........ ........ ........",
        &[],
        &[(
            "11011111 ........",
            u32::from(CLEAN_SLATE_B_T1 | (0x0F << 8)),
        )],
        &[],
        &[0x00FE, -0x0100, 0, 2, 4, 0x40, 0x41, 0x0100, -0x0102],
    );

    // T11 tests.
    encode_decode_test::<AddrTraitsT11>(
        "SSSSSSSS SSSSSSSS SSSSSiii iiiiiii0",
        &["S", "i"],
        &[("11100Sii iiiiiiii", u32::from(CLEAN_SLATE_B_T2))],
        &[0x07FE, -0x0800, 0, 2, -2, 4, 0x40, 0x42],
        &[1, -1, 0x41, 0x43, 0x0800, -0x0802],
    );

    // T20 tests.
    for cond in 0..=0x0E {
        encode_decode_test::<AddrTraitsT20>(
            "SSSSSSSS SSSS(J2)(J1)ii iiiijjjj jjjjjjj0",
            &["S", "J2", "J1", "i", "j"],
            &[(
                "11110Scc cciiiiii 10(J1)0(J2)jjj jjjjjjjj",
                CLEAN_SLATE_B_T3 | (cond << 22),
            )],
            &[0x000F_FFFE, -0x0010_0000, 0, 2, -2, 4, 0x40, 0x42],
            &[1, -1, 0x41, 0x43, 0x0010_0000, -0x0010_0002],
        );
    }
    encode_decode_test::<AddrTraitsT20>(
        "........ ........ ........ ........",
        &[],
        &[(
            "11110.11 11...... 10.0.... ........",
            CLEAN_SLATE_B_T3 | (0x0F << 22),
        )],
        &[],
        &[
            0x000F_FFFE,
            -0x0010_0000,
            0,
            2,
            4,
            0x40,
            0x42,
            1,
            0x41,
            0x43,
            0x0010_0000,
            -0x0010_0002,
        ],
    );

    // T24 tests.
    // "Clean slate" means J1 = J2 = 1, so we include 0x00002800.
    encode_decode_test::<AddrTraitsT24>(
        "SSSSSSSS (I1)(I2)iiiiii iiiijjjj jjjjjjj0",
        &["S", "i", "j"], // Skip "J1", "J2", "I1", "I2" checks.
        &[
            (
                "11110Sii iiiiiiii 10(J1)1(J2)jjj jjjjjjjj",
                CLEAN_SLATE_B_T4,
            ),
            (
                "11110Sii iiiiiiii 11(J1)1(J2)jjj jjjjjjjj",
                CLEAN_SLATE_BL_T1,
            ),
        ],
        &[0x00FF_FFFE, -0x0100_0000, 0, 2, -2, 4, -4, 0x40, 0x42],
        &[1, -1, 0x41, 0x43, 0x0100_0000, -0x0100_0002],
    );
    // For BLX encoding T2, |disp| must be multiple of 4.
    encode_decode_test::<AddrTraitsT24>(
        "SSSSSSSS (I1)(I2)iiiiii iiiijjjj jjjjjj00",
        &["S", "i", "j"], // Skip "J1", "J2", "I1", "I2" checks.
        &[(
            "11110Sii iiiiiiii 11(J1)0(J2)jjj jjjjjjj0",
            CLEAN_SLATE_BLX_T2,
        )],
        &[0x00FF_FFFC, -0x0100_0000, 0, 4, -4, 0x40],
        &[
            1,
            -1,
            2,
            -2,
            0x41,
            0x42,
            0x43,
            0x00FF_FFFE,
            0x0100_0000,
            -0x0100_0002,
        ],
    );
}

#[test]
fn aarch32_write_read() {
    let mut aligned4 = Vec::new();
    let mut misaligned4 = Vec::new();
    let mut aligned2 = Vec::new();
    let mut misaligned2 = Vec::new();
    for rva in 0x1FFC..=0x2010 {
        if rva % 4 == 0 {
            aligned4.push(rva);
        } else {
            misaligned4.push(rva);
        }
        if rva % 2 == 0 {
            aligned2.push(rva);
        } else {
            misaligned2.push(rva);
        }
    }
    assert_eq!(6, aligned4.len());
    assert_eq!(15, misaligned4.len());
    assert_eq!(11, aligned2.len());
    assert_eq!(10, misaligned2.len());

    // Helpers to convert an instruction's RVA to PC.
    let pc_arm = |instr_rva: RvaT| -> RvaT { instr_rva + 8 };
    let pc_thumb2 = |instr_rva: RvaT| -> RvaT { instr_rva + 4 };

    // A24 tests.
    for clean_slate_code in [CLEAN_SLATE_B_A1, CLEAN_SLATE_BL_A1] {
        write_read_accept::<AddrTraitsA24>(clean_slate_code, &aligned4, &aligned4);
        write_read_reject::<AddrTraitsA24>(clean_slate_code, &aligned4, &misaligned4);
        write_read_reject::<AddrTraitsA24>(clean_slate_code, &misaligned4, &aligned4);
        write_read_reject::<AddrTraitsA24>(clean_slate_code, &misaligned4, &misaligned4);
        // Signed (24 + 2)-bit range, 4-byte aligned: [-0x02000000, 0x01FFFFFC].
        write_read_accept::<AddrTraitsA24>(
            clean_slate_code,
            &[0x1500_0000],
            &[pc_arm(0x1300_0000), pc_arm(0x16FF_FFFC)],
        );
        write_read_reject::<AddrTraitsA24>(
            clean_slate_code,
            &[0x1500_0000],
            &[pc_arm(0x1300_0000 - 4), pc_arm(0x16FF_FFFC + 4)],
        );
    }
    // BLX complication: ARM -> THUMB2.
    write_read_accept::<AddrTraitsA24>(CLEAN_SLATE_BLX_A2, &aligned4, &aligned2);
    write_read_reject::<AddrTraitsA24>(CLEAN_SLATE_BLX_A2, &aligned4, &misaligned2);
    write_read_reject::<AddrTraitsA24>(CLEAN_SLATE_BLX_A2, &misaligned4, &aligned2);
    write_read_reject::<AddrTraitsA24>(CLEAN_SLATE_BLX_A2, &misaligned4, &misaligned2);
    write_read_accept::<AddrTraitsA24>(
        CLEAN_SLATE_BLX_A2,
        &[0x1500_0000],
        &[pc_arm(0x1300_0000), pc_arm(0x16FF_FFFE)],
    );
    write_read_reject::<AddrTraitsA24>(
        CLEAN_SLATE_BLX_A2,
        &[0x1500_0000],
        &[
            pc_arm(0x1300_0000 - 4),
            pc_arm(0x1300_0000 - 2),
            pc_arm(0x16FF_FFFE + 2),
            pc_arm(0x16FF_FFFE + 4),
        ],
    );

    // T8 tests.
    write_read_accept::<AddrTraitsT8>(CLEAN_SLATE_B_T1, &aligned2, &aligned2);
    write_read_reject::<AddrTraitsT8>(CLEAN_SLATE_B_T1, &aligned2, &misaligned2);
    write_read_reject::<AddrTraitsT8>(CLEAN_SLATE_B_T1, &misaligned2, &aligned2);
    write_read_reject::<AddrTraitsT8>(CLEAN_SLATE_B_T1, &misaligned2, &misaligned2);
    // Signed (8 + 1)-bit range, 2-byte aligned: [-0x0100, 0x00FE].
    write_read_accept::<AddrTraitsT8>(
        CLEAN_SLATE_B_T1,
        &[0x1000_0500],
        &[pc_thumb2(0x1000_0400), pc_thumb2(0x1000_05FE)],
    );
    write_read_reject::<AddrTraitsT8>(
        CLEAN_SLATE_B_T1,
        &[0x1000_0500],
        &[pc_thumb2(0x1000_0400 - 2), pc_thumb2(0x1000_05FE + 2)],
    );

    // T11 tests.
    write_read_accept::<AddrTraitsT11>(CLEAN_SLATE_B_T2, &aligned2, &aligned2);
    write_read_reject::<AddrTraitsT11>(CLEAN_SLATE_B_T2, &aligned2, &misaligned2);
    write_read_reject::<AddrTraitsT11>(CLEAN_SLATE_B_T2, &misaligned2, &aligned2);
    write_read_reject::<AddrTraitsT11>(CLEAN_SLATE_B_T2, &misaligned2, &misaligned2);
    // Signed (11 + 1)-bit range, 2-byte aligned: [-0x0800, 0x07FE].
    write_read_accept::<AddrTraitsT11>(
        CLEAN_SLATE_B_T2,
        &[0x1000_3000],
        &[pc_thumb2(0x1000_2800), pc_thumb2(0x1000_37FE)],
    );
    write_read_reject::<AddrTraitsT11>(
        CLEAN_SLATE_B_T2,
        &[0x1000_3000],
        &[pc_thumb2(0x1000_2800 - 2), pc_thumb2(0x1000_37FE + 2)],
    );

    // T20 tests.
    write_read_accept::<AddrTraitsT20>(CLEAN_SLATE_B_T3, &aligned2, &aligned2);
    write_read_reject::<AddrTraitsT20>(CLEAN_SLATE_B_T3, &aligned2, &misaligned2);
    write_read_reject::<AddrTraitsT20>(CLEAN_SLATE_B_T3, &misaligned2, &aligned2);
    write_read_reject::<AddrTraitsT20>(CLEAN_SLATE_B_T3, &misaligned2, &misaligned2);
    // Signed (20 + 1)-bit range, 2-byte aligned: [-0x00100000, 0x000FFFFE].
    write_read_accept::<AddrTraitsT20>(
        CLEAN_SLATE_B_T3,
        &[0x1030_0000],
        &[pc_thumb2(0x1020_0000), pc_thumb2(0x103F_FFFE)],
    );
    write_read_reject::<AddrTraitsT20>(
        CLEAN_SLATE_B_T3,
        &[0x1030_0000],
        &[pc_thumb2(0x1020_0000 - 2), pc_thumb2(0x103F_FFFE + 2)],
    );

    // T24 tests.
    for clean_slate_code in [CLEAN_SLATE_B_T4, CLEAN_SLATE_BL_T1] {
        write_read_accept::<AddrTraitsT24>(clean_slate_code, &aligned2, &aligned2);
        write_read_reject::<AddrTraitsT24>(clean_slate_code, &aligned2, &misaligned2);
        write_read_reject::<AddrTraitsT24>(clean_slate_code, &misaligned2, &aligned2);
        write_read_reject::<AddrTraitsT24>(clean_slate_code, &misaligned2, &misaligned2);
        // Signed (24 + 1)-bit range, 2-byte aligned: [-0x01000000, 0x00FFFFFE].
        write_read_accept::<AddrTraitsT24>(
            clean_slate_code,
            &[0x1600_0000],
            &[pc_thumb2(0x1500_0000), pc_thumb2(0x16FF_FFFE)],
        );
        write_read_reject::<AddrTraitsT24>(
            clean_slate_code,
            &[0x1600_0000],
            &[pc_thumb2(0x1500_0000 - 2), pc_thumb2(0x16FF_FFFE + 2)],
        );
    }
    // BLX complication: THUMB2 -> ARM.
    write_read_accept::<AddrTraitsT24>(CLEAN_SLATE_BLX_T2, &aligned2, &aligned4);
    write_read_reject::<AddrTraitsT24>(CLEAN_SLATE_BLX_T2, &aligned2, &misaligned4);
    write_read_reject::<AddrTraitsT24>(CLEAN_SLATE_BLX_T2, &misaligned2, &aligned4);
    write_read_reject::<AddrTraitsT24>(CLEAN_SLATE_BLX_T2, &misaligned2, &misaligned4);
    write_read_accept::<AddrTraitsT24>(
        CLEAN_SLATE_BLX_T2,
        &[0x1600_0000],
        &[pc_thumb2(0x1500_0000), pc_thumb2(0x16FF_FFFC)],
    );
    write_read_reject::<AddrTraitsT24>(
        CLEAN_SLATE_BLX_T2,
        &[0x1600_0000],
        &[
            pc_thumb2(0x1500_0000 - 4),
            pc_thumb2(0x1500_0000 - 2),
            pc_thumb2(0x16FF_FFFC + 2),
            pc_thumb2(0x16FF_FFFC + 4),
        ],
    );
}

// Typical usage in |target_rva| extraction.
#[test]
fn aarch32_main() {
    // ARM mode (32-bit).
    // 00103050: 00 01 02 EA    B     00183458 ; B encoding A1 (cond = AL).
    {
        let instr_rva: RvaT = 0x0010_3050;
        let bytes = [0x00u8, 0x01, 0x02, 0xEA];
        let region = ConstBufferView::new(&bytes);
        let code = AArch32Rel32Translator::fetch_arm_code32(region, 0);
        assert_eq!(0xEA02_0100, code);
        // |code| <-> |disp|.
        let mut disp = 0;
        assert_eq!(
            ArmAlign::Align4,
            AArch32Rel32Translator::decode_a24(code, &mut disp)
        );
        assert_eq!(0x0008_0400, disp);
        let mut code_from_disp = CLEAN_SLATE_BAL_A1;
        assert!(AArch32Rel32Translator::encode_a24(
            disp,
            &mut code_from_disp
        ));
        assert_eq!(code, code_from_disp);
        // |code| <-> |target_rva|.
        let mut target_rva = INVALID_RVA;
        assert!(AArch32Rel32Translator::read_a24(
            instr_rva,
            code,
            &mut target_rva
        ));
        // 0x00103050 + 8 + 0x00080400.
        assert_eq!(0x0018_3458, target_rva);
        let mut code_from_rva = CLEAN_SLATE_BAL_A1;
        assert!(AArch32Rel32Translator::write_a24(
            instr_rva,
            target_rva,
            &mut code_from_rva
        ));
        assert_eq!(code, code_from_rva);
    }
    // THUMB2 mode (16-bit).
    // 001030A2: F3 E7          B     0010308C ; B encoding T2.
    {
        let instr_rva: RvaT = 0x0010_30A2;
        let bytes = [0xF3u8, 0xE7];
        let region = ConstBufferView::new(&bytes);
        let code = AArch32Rel32Translator::fetch_thumb2_code16(region, 0);
        // Sii iiiiiiii = 111 11110011 = -1101 = -0x0D.
        assert_eq!(0xE7F3, code);
        // |code| <-> |disp|.
        let mut disp = 0;
        assert_eq!(
            ArmAlign::Align2,
            AArch32Rel32Translator::decode_t11(code, &mut disp)
        );
        assert_eq!(-0x0000_001A, disp); // -0x0D * 2 = -0x1A.
        let mut code_from_disp = CLEAN_SLATE_B_T2;
        assert!(AArch32Rel32Translator::encode_t11(
            disp,
            &mut code_from_disp
        ));
        assert_eq!(code, code_from_disp);
        // |code| <-> |target_rva|.
        let mut target_rva = INVALID_RVA;
        assert!(AArch32Rel32Translator::read_t11(
            instr_rva,
            code,
            &mut target_rva
        ));
        // 0x001030A2 + 4 - 0x0000001A.
        assert_eq!(0x0010_308C, target_rva);
        let mut code_from_rva = CLEAN_SLATE_B_T2;
        assert!(AArch32Rel32Translator::write_t11(
            instr_rva,
            target_rva,
            &mut code_from_rva
        ));
        assert_eq!(code, code_from_rva);
    }
    // THUMB2 mode (32-bit).
    // 001030A2: 00 F0 01 FA    BL    001034A8 ; BL encoding T1.
    {
        let instr_rva: RvaT = 0x0010_30A2;
        let bytes = [0x00u8, 0xF0, 0x01, 0xFA];
        let region = ConstBufferView::new(&bytes);
        let code = AArch32Rel32Translator::fetch_thumb2_code32(region, 0);
        assert_eq!(0xF000_FA01, code);
        // |code| <-> |disp|.
        let mut disp = 0;
        assert_eq!(
            ArmAlign::Align2,
            AArch32Rel32Translator::decode_t24(code, &mut disp)
        );
        assert_eq!(0x0000_0402, disp);
        let mut code_from_disp = CLEAN_SLATE_BL_T1;
        assert!(AArch32Rel32Translator::encode_t24(
            disp,
            &mut code_from_disp
        ));
        assert_eq!(code, code_from_disp);
        // |code| <-> |target_rva|.
        let mut target_rva = INVALID_RVA;
        assert!(AArch32Rel32Translator::read_t24(
            instr_rva,
            code,
            &mut target_rva
        ));
        // 0x001030A2 + 4 + 0x00000402.
        assert_eq!(0x0010_34A8, target_rva);
        let mut code_from_rva = CLEAN_SLATE_BL_T1;
        assert!(AArch32Rel32Translator::write_t24(
            instr_rva,
            target_rva,
            &mut code_from_rva
        ));
        assert_eq!(code, code_from_rva);
    }
}

#[test]
fn aarch32_blx_complication() {
    let run_test = |instr_rva: RvaT,
                    bytes: Vec<u8>,
                    expected_code: u32,
                    expected_disp: ArmDispT,
                    clean_slate_code: u32,
                    expected_target_rva: RvaT| {
        let region = ConstBufferView::new(&bytes);
        let code = AArch32Rel32Translator::fetch_thumb2_code32(region, 0);
        assert_eq!(expected_code, code);
        // |code| <-> |disp|.
        let mut disp = 0;
        assert_ne!(
            ArmAlign::Fail,
            AArch32Rel32Translator::decode_t24(code, &mut disp)
        );
        assert_eq!(expected_disp, disp);
        let mut code_from_disp = clean_slate_code;
        assert!(AArch32Rel32Translator::encode_t24(
            disp,
            &mut code_from_disp
        ));
        assert_eq!(code, code_from_disp);
        // |code| <-> |target_rva|.
        let mut target_rva = INVALID_RVA;
        assert!(AArch32Rel32Translator::read_t24(
            instr_rva,
            code,
            &mut target_rva
        ));
        assert_eq!(expected_target_rva, target_rva);
        let mut code_from_rva = clean_slate_code;
        assert!(AArch32Rel32Translator::write_t24(
            instr_rva,
            target_rva,
            &mut code_from_rva
        ));
        assert_eq!(code, code_from_rva);
    };

    // No complication, 4-byte aligned.
    // 001030A0: 01 F0 06 B0    B     005040B0 ; B encoding T4.
    run_test(
        0x0010_30A0, // Multiple of 4.
        vec![0x01, 0xF0, 0x06, 0xB0],
        0xF001_B006,
        0x0040_100C,
        CLEAN_SLATE_B_T4,
        // "Canonical" |target_rva|: 0x001030A0 + 4 + 0x0040100C.
        0x0050_40B0,
    );
    // No complication, not 4-byte aligned.
    // 001030A2: 01 F0 06 B0    B     005040B2 ; B encoding T4.
    run_test(
        0x0010_30A2, // Shift by 2: Not multiple of 4.
        vec![0x01, 0xF0, 0x06, 0xB0],
        0xF001_B006,
        0x0040_100C,
        CLEAN_SLATE_B_T4,
        // Shifted by 2: 0x001030A2 + 4 + 0x0040100C.
        0x0050_40B2,
    );
    // Repeat the above, but use BLX instead of B.
    // BLX complication, 4-byte aligned.
    // 001030A0: 01 F0 06 E0    BLX   005040B0 ; BLX encoding T2.
    run_test(
        0x0010_30A0, // Multiple of 4.
        vec![0x01, 0xF0, 0x06, 0xE0],
        0xF001_E006,
        0x0040_100C,
        CLEAN_SLATE_BLX_T2,
        // Canonical again: align_down_4(0x001030A0 + 4 + 0x0040100C).
        0x0050_40B0,
    );
    // BLX complication, not 4-byte aligned.
    // 001030A2: 01 F0 06 E0    BLX   005040B0 ; BLX encoding T2.
    run_test(
        0x0010_30A2, // Shift by 2: Not multiple of 4.
        vec![0x01, 0xF0, 0x06, 0xE0],
        0xF001_E006,
        0x0040_100C,
        CLEAN_SLATE_BLX_T2,
        // No shift: align_down_4(0x001030A2 + 4 + 0x0040100C).
        0x0050_40B0,
    );
}

#[test]
fn aarch64_fetch_store() {
    let mut bytes = [0x10u8, 0x32, 0x54, 0x76, 0x98, 0xBA, 0xDC, 0xFE];
    let expected: [u8; 8] = [0xAB, 0x33, 0x22, 0x11, 0x69, 0x5A, 0xFF, 0x00];
    {
        let region = ConstBufferView::new(&bytes);
        assert_eq!(0x7654_3210, AArch64Rel32Translator::fetch_code32(region, 0));
        assert_eq!(0xFEDC_BA98, AArch64Rel32Translator::fetch_code32(region, 4));
    }
    {
        let mut region = MutableBufferView::new(&mut bytes);
        AArch64Rel32Translator::store_code32(&mut region, 0, 0x1122_33AB);
        AArch64Rel32Translator::store_code32(&mut region, 4, 0x00FF_5A69);
    }
    assert_eq!(expected, bytes);
}

#[test]
fn aarch64_encode_decode() {
    // Immd14 tests.
    for b40 in [0, 1, 7, 31] {
        let b40_mask: u32 = b40 << 19;
        for rt in [0, 1, 15, 30] {
            let mask = b40_mask | rt;
            encode_decode_test::<AddrTraitsImmd14>(
                "SSSSSSSS SSSSSSSS Siiiiiii iiiiii00",
                &["S", "i"],
                &[
                    (
                        "00110110 bbbbbSii iiiiiiii iiittttt",
                        CLEAN_SLATE_64_TBZW | mask,
                    ),
                    (
                        "10110110 bbbbbSii iiiiiiii iiittttt",
                        CLEAN_SLATE_64_TBZZ | mask,
                    ),
                    (
                        "00110111 bbbbbSii iiiiiiii iiittttt",
                        CLEAN_SLATE_64_TBNZW | mask,
                    ),
                    (
                        "10110111 bbbbbSii iiiiiiii iiittttt",
                        CLEAN_SLATE_64_TBNZZ | mask,
                    ),
                ],
                &[0x0000_7FFC, -0x0000_8000, 0, 4, -4, 0x40, 0x44],
                &[2, -2, 0x41, 0x42, 0x43, 0x0000_8000, -0x0000_8004],
            );
        }
    }
    // Immd19 tests.
    for cond in 0..=0x0E {
        encode_decode_test::<AddrTraitsImmd19>(
            "SSSSSSSS SSSSiiii iiiiiiii iiiiii00",
            &["S", "i"],
            &[(
                "01010100 Siiiiiii iiiiiiii iii0cccc",
                CLEAN_SLATE_64_BCOND | cond,
            )],
            &[0x000F_FFFC, -0x0010_0000, 0, 4, -4, 0x40, 0x44],
            &[2, -2, 0x41, 0x42, 0x43, 0x0010_0000, -0x0010_0004],
        );
    }
    for rt in [0, 1, 15, 30] {
        encode_decode_test::<AddrTraitsImmd19>(
            "SSSSSSSS SSSSiiii iiiiiiii iiiiii00",
            &["S", "i"],
            &[
                (
                    "00110100 Siiiiiii iiiiiiii iiittttt",
                    CLEAN_SLATE_64_CBZW | rt,
                ),
                (
                    "10110100 Siiiiiii iiiiiiii iiittttt",
                    CLEAN_SLATE_64_CBZZ | rt,
                ),
                (
                    "00110101 Siiiiiii iiiiiiii iiittttt",
                    CLEAN_SLATE_64_CBNZW | rt,
                ),
                (
                    "10110101 Siiiiiii iiiiiiii iiittttt",
                    CLEAN_SLATE_64_CBNZZ | rt,
                ),
            ],
            &[0x000F_FFFC, -0x0010_0000, 0, 4, -4, 0x40, 0x44],
            &[2, -2, 0x41, 0x42, 0x43, 0x0010_0000, -0x0010_0004],
        );
    }
    // Immd26 tests.
    encode_decode_test::<AddrTraitsImmd26>(
        "SSSSSiii iiiiiiii iiiiiiii iiiiii00",
        &["S", "i"],
        &[
            ("000101Si iiiiiiii iiiiiiii iiiiiiii", CLEAN_SLATE_64_B),
            ("100101Si iiiiiiii iiiiiiii iiiiiiii", CLEAN_SLATE_64_BL),
        ],
        &[0x07FF_FFFC, -0x0800_0000, 0, 4, -4, 0x40, 0x44],
        &[2, -2, 0x41, 0x42, 0x43, 0x0800_0000, -0x0800_0004],
    );
}

#[test]
fn aarch64_write_read() {
    let mut aligned4 = Vec::new();
    let mut misaligned4 = Vec::new();
    for rva in 0x1FFC..=0x2010 {
        if rva % 4 == 0 {
            aligned4.push(rva);
        } else {
            misaligned4.push(rva);
        }
    }
    assert_eq!(6, aligned4.len());
    assert_eq!(15, misaligned4.len());

    // Helper to convert an instruction's RVA to PC.
    let pc_aarch64 = |instr_rva: RvaT| -> RvaT { instr_rva };

    // Immd14 tests.
    for clean_slate_code in [
        CLEAN_SLATE_64_TBZW,
        CLEAN_SLATE_64_TBZZ,
        CLEAN_SLATE_64_TBNZW,
        CLEAN_SLATE_64_TBNZZ,
    ] {
        write_read_accept::<AddrTraitsImmd14>(clean_slate_code, &aligned4, &aligned4);
        write_read_reject::<AddrTraitsImmd14>(clean_slate_code, &aligned4, &misaligned4);
        write_read_reject::<AddrTraitsImmd14>(clean_slate_code, &misaligned4, &aligned4);
        write_read_reject::<AddrTraitsImmd14>(clean_slate_code, &misaligned4, &misaligned4);
        // Signed (14 + 2)-bit range, 4-byte aligned: [-0x00008000, 0x00007FFC].
        write_read_accept::<AddrTraitsImmd14>(
            clean_slate_code,
            &[0x1004_0000],
            &[pc_aarch64(0x1003_8000), pc_aarch64(0x1004_7FFC)],
        );
        write_read_reject::<AddrTraitsImmd14>(
            clean_slate_code,
            &[0x1500_0000],
            &[pc_aarch64(0x1003_8000 - 4), pc_aarch64(0x1004_7FFC + 4)],
        );
    }
    // Immd19 tests.
    for clean_slate_code in [
        CLEAN_SLATE_64_BCOND,
        CLEAN_SLATE_64_CBZW,
        CLEAN_SLATE_64_CBZZ,
        CLEAN_SLATE_64_CBNZW,
        CLEAN_SLATE_64_CBNZZ,
    ] {
        write_read_accept::<AddrTraitsImmd19>(clean_slate_code, &aligned4, &aligned4);
        write_read_reject::<AddrTraitsImmd19>(clean_slate_code, &aligned4, &misaligned4);
        write_read_reject::<AddrTraitsImmd19>(clean_slate_code, &misaligned4, &aligned4);
        write_read_reject::<AddrTraitsImmd19>(clean_slate_code, &misaligned4, &misaligned4);
        // Signed (19 + 2)-bit range, 4-byte aligned: [-0x00100000, 0x000FFFFC].
        write_read_accept::<AddrTraitsImmd19>(
            clean_slate_code,
            &[0x1030_0000],
            &[pc_aarch64(0x1020_0000), pc_aarch64(0x103F_FFFC)],
        );
        write_read_reject::<AddrTraitsImmd19>(
            clean_slate_code,
            &[0x1030_0000],
            &[pc_aarch64(0x1020_0000 - 4), pc_aarch64(0x103F_FFFC + 4)],
        );
    }
    // Immd26 tests.
    for clean_slate_code in [CLEAN_SLATE_64_B, CLEAN_SLATE_64_BL] {
        write_read_accept::<AddrTraitsImmd26>(clean_slate_code, &aligned4, &aligned4);
        write_read_reject::<AddrTraitsImmd26>(clean_slate_code, &aligned4, &misaligned4);
        write_read_reject::<AddrTraitsImmd26>(clean_slate_code, &misaligned4, &aligned4);
        write_read_reject::<AddrTraitsImmd26>(clean_slate_code, &misaligned4, &misaligned4);
        // Signed (26 + 2)-bit range, 4-byte aligned: [-0x08000000, 0x07FFFFFC].
        write_read_accept::<AddrTraitsImmd26>(
            clean_slate_code,
            &[0x3000_0000],
            &[pc_aarch64(0x2800_0000), pc_aarch64(0x37FF_FFFC)],
        );
        write_read_reject::<AddrTraitsImmd26>(
            clean_slate_code,
            &[0x3000_0000],
            &[pc_aarch64(0x2800_0000 - 4), pc_aarch64(0x37FF_FFFC + 4)],
        );
    }
}

// Typical usage in |target_rva| extraction.
#[test]
fn aarch64_main() {
    // 00103050: 02 01 02 14    B     00183458
    let instr_rva: RvaT = 0x0010_3050;
    let bytes = [0x02u8, 0x01, 0x02, 0x14];
    let region = ConstBufferView::new(&bytes);
    let code = AArch64Rel32Translator::fetch_code32(region, 0);
    assert_eq!(0x1402_0102, code);
    // |code| <-> |disp|.
    let mut disp = 0;
    assert_ne!(
        ArmAlign::Fail,
        AArch64Rel32Translator::decode_immd26(code, &mut disp)
    );
    assert_eq!(0x0008_0408, disp);
    let mut code_from_disp = CLEAN_SLATE_64_B;
    assert!(AArch64Rel32Translator::encode_immd26(
        disp,
        &mut code_from_disp
    ));
    assert_eq!(code, code_from_disp);
    // |code| <-> |target_rva|.
    let mut target_rva = INVALID_RVA;
    assert!(AArch64Rel32Translator::read_immd26(
        instr_rva,
        code,
        &mut target_rva
    ));
    // 0x00103050 + 0 + 0x00080408.
    assert_eq!(0x0018_3458, target_rva);
    let mut code_from_rva = CLEAN_SLATE_64_B;
    assert!(AArch64Rel32Translator::write_immd26(
        instr_rva,
        target_rva,
        &mut code_from_rva
    ));
    assert_eq!(code, code_from_rva);
}
