// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `rel32_finder`, ported from `rel32_finder_unittest.cc`.
//!
//! The C++ `kVAWidth` constants come from the disassembler, which is not a
//! dependency of this crate, so the abs32 widths are written out here: 4 for
//! X86 and AArch32, and 8 for X64 and AArch64.

use super::*;
use components_zucchini_s1::address_translator::{Status, Unit};

/// `GetTrivialTranslator`: a translator that maps `[0, size)` to `[0, size)`.
fn trivial_translator(size: usize) -> AddressTranslator {
    let mut translator = AddressTranslator::new();
    assert_eq!(
        Status::Success,
        translator.initialize(vec![Unit {
            offset_begin: 0,
            offset_size: size as OffsetT,
            rva_begin: 0,
            rva_size: size as RvaT,
        }])
    );
    translator
}

/// The region that covers all of `image`.
fn whole(image: ConstBufferView<'_>) -> BufferRegion {
    BufferRegion {
        offset: 0,
        size: image.size(),
    }
}

/// `ArmExtractRel32`: runs the rel32 extraction loop over `image`, given the
/// abs32 locations, and returns the extracted results.
fn extract_rel32<'a, F: Rel32Finder<'a>>(
    image: ConstBufferView<'a>,
    abs32_locations: &VecDeque<OffsetT>,
    abs32_width: usize,
    rel32_finder: &mut F,
) -> Vec<F::Rel32> {
    let mut results = Vec::new();
    let mut gap_finder = Abs32GapFinder::new(image, whole(image), abs32_locations, abs32_width);
    while gap_finder.find_next() {
        rel32_finder.set_region(gap_finder.gap());
        while rel32_finder.find_next() {
            let rel32 = rel32_finder.get_rel32().clone();
            rel32_finder.accept();
            results.push(rel32);
        }
    }
    results
}

fn to_deque(locations: &[OffsetT]) -> VecDeque<OffsetT> {
    locations.iter().copied().collect()
}

#[test]
fn abs32_gap_finder_all() {
    const REGION_TOTAL: usize = 99;
    let buffer = [0u8; REGION_TOTAL];
    let image = ConstBufferView::new(&buffer);

    // Common test code that returns the resulting gaps as a string.
    let run_test = |rlo: usize, rhi: usize, abs32_locations: &[OffsetT], width: usize| -> String {
        assert!(rlo <= REGION_TOTAL);
        assert!(rhi <= REGION_TOTAL);
        assert!(abs32_locations.is_sorted());
        assert!(width > 0);
        let region = BufferRegion {
            offset: rlo,
            size: rhi - rlo,
        };
        let locations = to_deque(abs32_locations);
        let mut gap_finder = Abs32GapFinder::new(image, region, &locations, width);
        let mut out_str = String::new();
        while gap_finder.find_next() {
            let gap = gap_finder.gap();
            out_str.push_str(&format!("[{},{})", gap.lo(), gap.hi()));
        }
        out_str
    };

    // Empty regions yield empty gaps.
    assert_eq!("", run_test(0, 0, &[], 4));
    assert_eq!("", run_test(9, 9, &[], 4));
    assert_eq!("", run_test(8, 8, &[8], 4));
    assert_eq!("", run_test(8, 8, &[0, 12], 4));
    // If no abs32 locations exist then the gap is the main range.
    assert_eq!("[0,99)", run_test(0, 99, &[], 4));
    assert_eq!("[20,21)", run_test(20, 21, &[], 4));
    assert_eq!("[51,55)", run_test(51, 55, &[], 4));
    // abs32 locations found near start of main range.
    assert_eq!("[10,20)", run_test(10, 20, &[5], 4));
    assert_eq!("[10,20)", run_test(10, 20, &[6], 4));
    assert_eq!("[11,20)", run_test(10, 20, &[7], 4));
    assert_eq!("[12,20)", run_test(10, 20, &[8], 4));
    assert_eq!("[13,20)", run_test(10, 20, &[9], 4));
    assert_eq!("[14,20)", run_test(10, 20, &[10], 4));
    assert_eq!("[10,11)[15,20)", run_test(10, 20, &[11], 4));
    // abs32 locations found near end of main range.
    assert_eq!("[10,15)[19,20)", run_test(10, 20, &[15], 4));
    assert_eq!("[10,16)", run_test(10, 20, &[16], 4));
    assert_eq!("[10,17)", run_test(10, 20, &[17], 4));
    assert_eq!("[10,18)", run_test(10, 20, &[18], 4));
    assert_eq!("[10,19)", run_test(10, 20, &[19], 4));
    assert_eq!("[10,20)", run_test(10, 20, &[20], 4));
    assert_eq!("[10,20)", run_test(10, 20, &[21], 4));
    // Main range completely eclipsed by abs32 location.
    assert_eq!("", run_test(10, 11, &[7], 4));
    assert_eq!("", run_test(10, 11, &[8], 4));
    assert_eq!("", run_test(10, 11, &[9], 4));
    assert_eq!("", run_test(10, 11, &[10], 4));
    assert_eq!("", run_test(10, 12, &[8], 4));
    assert_eq!("", run_test(10, 12, &[9], 4));
    assert_eq!("", run_test(10, 12, &[10], 4));
    assert_eq!("", run_test(10, 13, &[9], 4));
    assert_eq!("", run_test(10, 13, &[10], 4));
    assert_eq!("", run_test(10, 14, &[10], 4));
    assert_eq!("", run_test(10, 14, &[8, 12], 4));
    // Partial eclipses.
    assert_eq!("[24,25)", run_test(20, 25, &[20], 4));
    assert_eq!("[20,21)", run_test(20, 25, &[21], 4));
    assert_eq!("[20,21)[25,26)", run_test(20, 26, &[21], 4));
    // abs32 location outside main range.
    assert_eq!("[40,60)", run_test(40, 60, &[36, 60], 4));
    assert_eq!(
        "[41,61)",
        run_test(41, 61, &[0, 10, 20, 30, 34, 62, 68, 80], 4)
    );
    // Change abs32 width.
    assert_eq!(
        "[10,11)[12,14)[16,19)",
        run_test(10, 20, &[9, 11, 14, 15, 19], 1)
    );
    assert_eq!("", run_test(10, 11, &[10], 1));
    assert_eq!("[18,23)[29,31)", run_test(17, 31, &[15, 23, 26, 31], 3));
    assert_eq!(
        "[17,22)[25,26)[29,30)",
        run_test(17, 31, &[14, 22, 26, 30], 3)
    );
    assert_eq!("[10,11)[19,20)", run_test(10, 20, &[11], 8));
    // Mixed cases with abs32 width = 4.
    assert_eq!(
        "[10,15)[19,20)[24,25)",
        run_test(8, 25, &[2, 6, 15, 20, 27], 4)
    );
    assert_eq!("[0,25)[29,45)[49,50)", run_test(0, 50, &[25, 45], 4));
    assert_eq!("[10,20)[28,50)", run_test(10, 50, &[20, 24], 4));
    assert_eq!(
        "[49,50)[54,60)[64,70)[74,80)[84,87)",
        run_test(49, 87, &[10, 20, 30, 40, 50, 60, 70, 80, 90], 4)
    );
    assert_eq!(
        "[0,10)[14,20)[24,25)[29,50)",
        run_test(0, 50, &[10, 20, 25], 4)
    );
}

#[test]
fn abs32_gap_finder_overlapping_locations_panic() {
    // The locations 4 and 6 overlap, since each has a body of 4 bytes. The gap
    // between them would have a negative size, which the C++ CHECKs.
    let buffer = [0u8; 20];
    let image = ConstBufferView::new(&buffer);
    let locations = to_deque(&[4, 6]);
    let panicked = std::panic::catch_unwind(|| {
        let region = BufferRegion {
            offset: 0,
            size: 20,
        };
        let mut gap_finder = Abs32GapFinder::new(image, region, &locations, 4);
        while gap_finder.find_next() {}
    });
    assert!(panicked.is_err());
}

/// A mock `Rel32Finder` that returns an injected `next_result` from `scan()`.
struct TestRel32Finder<'a> {
    base: Rel32FinderBase<'a>,
    next_result: NextIterators,
}

impl<'a> Rel32Finder<'a> for TestRel32Finder<'a> {
    type Rel32 = ();

    fn base(&self) -> &Rel32FinderBase<'a> {
        &self.base
    }

    fn base_mut(&mut self) -> &mut Rel32FinderBase<'a> {
        &mut self.base
    }

    fn scan(&mut self, _region: BufferRegion) -> NextIterators {
        self.next_result
    }

    fn get_rel32(&self) -> &() {
        &()
    }
}

fn check_finder_state(
    finder: &TestRel32Finder<'_>,
    expected_cursor: usize,
    expected_accept_it: usize,
) {
    assert!(expected_cursor <= 99);
    assert!(expected_accept_it <= 99);
    assert_eq!(expected_cursor, finder.region().lo());
    assert_eq!(Some(expected_accept_it), finder.accept_it());
}

#[test]
fn rel32_finder_scan() {
    const REGION_TOTAL: usize = 99;
    let buffer = [0u8; REGION_TOTAL];
    let image = ConstBufferView::new(&buffer);
    let translator = trivial_translator(image.size());
    let mut finder = TestRel32Finder {
        base: Rel32FinderBase::new(image, &translator),
        next_result: NextIterators::NONE,
    };
    finder.set_region(whole(image));

    check_finder_state(&finder, 0, 0);

    finder.next_result = NextIterators {
        reject: Some(1),
        accept: Some(1),
    };
    assert!(finder.find_next());
    check_finder_state(&finder, 1, 1);

    finder.next_result = NextIterators {
        reject: Some(2),
        accept: Some(2),
    };
    assert!(finder.find_next());
    check_finder_state(&finder, 2, 2);

    finder.next_result = NextIterators {
        reject: Some(5),
        accept: Some(6),
    };
    assert!(finder.find_next());
    check_finder_state(&finder, 5, 6);
    finder.accept();
    check_finder_state(&finder, 6, 6);

    finder.next_result = NextIterators {
        reject: Some(7),
        accept: Some(7),
    };
    assert!(finder.find_next());
    check_finder_state(&finder, 7, 7);

    finder.next_result = NextIterators {
        reject: Some(8),
        accept: Some(8),
    };
    assert!(finder.find_next());
    check_finder_state(&finder, 8, 8);

    finder.next_result = NextIterators {
        reject: Some(99),
        accept: Some(99),
    };
    assert!(finder.find_next());
    check_finder_state(&finder, 99, 99);

    finder.next_result = NextIterators::NONE;
    assert!(!finder.find_next());
    check_finder_state(&finder, 99, 99);
}

/// X86 test data. (x) and +x entries are covered by abs32 references, which have width = 4.
const DATA_X86: &[u8] = &[
    0x55, // 00: push  ebp
    0x8B, 0xEC, // 01: mov   ebp,esp
    0xE8, 0, 0, 0, 0, // 03: call  08
    0xE9, 0, 0, 0, 0, // 08: jmp   0D
    0x0F, 0x80, 0, 0, 0, 0, // 0D: jo    13
    0x0F, 0x81, 0, 0, 0, 0, // 13: jno   19
    0x0F, 0x82, 0, 0, 0, 0, // 19: jb    1F
    0x0F, 0x83, 0, 0, 0, 0, // 1F: jae   25
    0x0F, 0x84, 0, 0, 0, 0, // 25: je    2B
    0x0F, 0x85, 0, 0, 0, 0, // 2B: jne   31
    0x0F, 0x86, 0, 0, 0, 0, // 31: jbe   37
    0x0F, 0x87, 0, 0, 0, 0, // 37: ja    3D
    0x0F, 0x88, 0, 0, 0, 0, // 3D: js    43
    0x0F, 0x89, 0, 0, 0, 0, // 43: jns   49
    0x0F, 0x8A, 0, 0, 0, 0, // 49: jp    4F
    0x0F, 0x8B, 0, 0, 0, 0, // 4F: jnp   55
    0x0F, 0x8C, 0, 0, 0, 0, // 55: jl    5B
    0x0F, 0x8D, 0, 0, 0, 0, // 5B: jge   61
    0x0F, 0x8E, 0, 0, 0, 0, // 61: jle   67
    0x0F, 0x8F, 0, 0, 0, 0,    // 67: jg    6D
    0x5D, // 6D: pop   ebp
    0xC3, // C3: ret
];

/// X64 test data. (x) and +x entries are covered by abs32 references, which have width = 8.
const DATA_X64: &[u8] = &[
    0x55, // 00: push  ebp
    0x8B, 0xEC, // 01: mov   ebp,esp
    0xE8, 0, 0, 0, 0, // 03: call  08
    0xE9, 0, 0, 0, 0, // 08: jmp   0D
    0x0F, 0x80, 0, 0, 0, 0, // 0D: jo    13
    0x0F, 0x81, 0, 0, 0, 0, // 13: jno   19
    0x0F, 0x82, 0, 0, 0, 0, // 19: jb    1F
    0x0F, 0x83, 0, 0, 0, 0, // 1F: jae   25
    0x0F, 0x84, 0, 0, 0, 0, // 25: je    2B
    0x0F, 0x85, 0, 0, 0, 0, // 2B: jne   31
    0x0F, 0x86, 0, 0, 0, 0, // 31: jbe   37
    0x0F, 0x87, 0, 0, 0, 0, // 37: ja    3D
    0x0F, 0x88, 0, 0, 0, 0, // 3D: js    43
    0x0F, 0x89, 0, 0, 0, 0, // 43: jns   49
    0x0F, 0x8A, 0, 0, 0, 0, // 49: jp    4F
    0x0F, 0x8B, 0, 0, 0, 0, // 4F: jnp   55
    0x0F, 0x8C, 0, 0, 0, 0, // 55: jl    5B
    0x0F, 0x8D, 0, 0, 0, 0, // 5B: jge   61
    0x0F, 0x8E, 0, 0, 0, 0, // 61: jle   67
    0x0F, 0x8F, 0, 0, 0, 0, // 67: jg    6F
    0xFF, 0x15, 0, 0, 0, 0, // 6D: call  [rip+00]      # 73
    0xFF, 0x25, 0, 0, 0, 0, // 73: jmp   [rip+00]      # 79
    0x8B, 0x05, 0, 0, 0, 0, // 79: mov   eax,[rip+00]  # 7F
    0x8B, 0x3D, 0, 0, 0, 0, // 7F: mov   edi,[rip+00]  # 85
    0x8D, 0x05, 0, 0, 0, 0, // 85: lea   eax,[rip+00]  # 8B
    0x8D, 0x3D, 0, 0, 0, 0, // 8B: lea   edi,[rip+00]  # 91
    0x48, 0x8B, 0x05, 0, 0, 0, 0, // 91: mov   rax,[rip+00]  # 98
    0x48, 0x8B, 0x3D, 0, 0, 0, 0, // 98: mov   rdi,[rip+00]  # 9F
    0x48, 0x8D, 0x05, 0, 0, 0, 0, // 9F: lea   rax,[rip+00]  # A6
    0x48, 0x8D, 0x3D, 0, 0, 0, 0, // A6: lea   rdi,[rip+00]  # AD
    0x4C, 0x8B, 0x05, 0, 0, 0, 0, // AD: mov   r8,[rip+00]   # B4
    0x4C, 0x8B, 0x3D, 0, 0, 0, 0, // B4: mov   r15,[rip+00]  # BB
    0x4C, 0x8D, 0x05, 0, 0, 0, 0, // BB: lea   r8,[rip+00]   # C2
    0x4C, 0x8D, 0x3D, 0, 0, 0, 0, // C2: lea   r15,[rip+00]  # C9
    0x66, 0x8B, 0x05, 0, 0, 0, 0, // C9: mov   ax,[rip+00]   # D0
    0x66, 0x8B, 0x3D, 0, 0, 0, 0, // D0: mov   di,[rip+00]   # D7
    0x66, 0x8D, 0x05, 0, 0, 0, 0, // D7: lea   ax,[rip+00]   # DE
    0x66, 0x8D, 0x3D, 0, 0, 0, 0,    // DE: lea   di,[rip+00]   # E5
    0x5D, // E5: pop   ebp
    0xC3, // E6: ret
];

/// AArch32 ARM mode test data. (x) and +x entries are covered by abs32 references (if used), which have width = 4.
const DATA_AARCH32_ARM_MODE: &[u8] = &[
    0x00, 0x01, 0x02, 0xEA, // 00: B    00080408 ; B encoding A1
    0x00, 0x01, 0x02, 0xEA, // 04: B    0008040C ; B encoding A1
    0x00, 0x01, 0x02, 0xEA, // 08: B    00080410 ; B encoding A1
    0x00, 0x01, 0x02, 0xEA, // 0C: B    00080414 ; B encoding A1
    0x00, 0x01, 0x02, 0xEA, // 10: B    00080418 ; B encoding A1
    0x00, 0x01, 0x02, 0xEA, // 14: B    0008041C ; B encoding A1
    0x00, 0x01, 0x02, 0xEA, // 18: B    00080420 ; B encoding A1
];

/// AArch32 THUMB2 mode test data. (x) and +x entries are covered by abs32 references (if used), which have width = 4.
const DATA_AARCH32_THUMB2_MODE: &[u8] = &[
    0x00, 0xDE, // 00: B.AL  00000004 ; B encoding T1
    0x00, 0xDE, // 02: B.AL  00000006 ; B encoding T1
    0x00, 0xDE, // 04: B.AL  00000008 ; B encoding T1
    0x00, 0xDE, // 06: B.AL  0000000A ; B encoding T1
    0x00, 0xE0, // 08: B     0000000C ; B encoding T2
    0x00, 0xE0, // 0A: B     0000000E ; B encoding T2
    0x00, 0xE0, // 0C: B     00000010 ; B encoding T2
    0x00, 0xE0, // 0E: B     00000012 ; B encoding T2
    0x00, 0xF0, 0x00, 0x80, // 10: B     00000014 ; B encoding T3
    0x00, 0xF0, 0x00, 0x80, // 14: B     00000018 ; B encoding T3
    0x00, 0xF0, 0x00, 0x80, // 18: B     0000001C ; B encoding T3
    0x00, 0xF0, 0x00, 0x80, // 1C: B     00000020 ; B encoding T3
    0x00, 0xF0, 0x00, 0xB8, // 20: B     00000024 ; B encoding T4
    0x00, 0xF0, 0x00, 0xB8, // 24: B     00000028 ; B encoding T4
    0xFE, 0xDE, // 28: B.AL  00000028 ; B encoding T1
    0x00, 0xF0, 0x00, 0xF8, // 2A: BL    0000002E ; BL encoding T1
    0x00, 0xF0, 0x00, 0xE8, // 2E: BLX   00000030 ; BLX encoding T2
    0x00, 0x0B, // 32: NOP
    0x00, 0xF0, 0x00, 0xE8, // 34: BLX   00000038 ; BLX encoding T2
    0x00, 0xF0, 0x00, 0xB8, // 38: B     0000003C ; B encoding T4
];

/// AArch64 test data. (x) and +x entries are covered by abs32 references (if used), which have width = 8.
const DATA_AARCH64: &[u8] = &[
    0x0E, 0x00, 0x00, 0x36, // 00: TBZ     X0,#0,00000000 ; Immd14
    0x0E, 0x00, 0x00, 0x36, // 04: TBZ     X0,#0,00000004 ; Immd14
    0x0E, 0x00, 0x00, 0x36, // 08: TBZ     X0,#0,00000008 ; Immd14
    0x0E, 0x00, 0x00, 0x54, // 0C: B.AL    0000000C ; Immd19
    0x0E, 0x00, 0x00, 0x54, // 10: B.AL    00000010 ; Immd19
    0x0E, 0x00, 0x00, 0x54, // 14: B.AL    00000014 ; Immd19
    0x00, 0x00, 0x00, 0x94, // 18: BL      00000018 ; Immd26
    0x00, 0x00, 0x00, 0x14, // 1C: B       0000001C ; Immd26
    0x00, 0x00, 0x00, 0x94, // 20: BL      00000020 ; Immd26
    0x00, 0x00, 0x00, 0x14, // 24: B       00000024 ; Immd26
];

// Abs32 locations corresponding to |DATA_X86|, with width = 4.
const ABS32_X86: [OffsetT; 8] = [0x08, 0x17, 0x26, 0x2A, 0x40, 0x51, 0x5F, 0x63];

#[test]
fn rel32_finder_x86_find_next() {
    let image = ConstBufferView::new(DATA_X86);
    let translator = trivial_translator(image.size());
    let mut rel_finder = Rel32FinderX86::new(image, &translator);
    rel_finder.set_region(whole(image));

    // Expected locations as pairs of {cursor offset, rel32 offset}, ignoring
    // |ABS32_X86|.
    let expected_locations: [(usize, usize); 18] = [
        (0x04, 0x04),
        (0x09, 0x09),
        (0x0E, 0x0F),
        (0x14, 0x15),
        (0x1A, 0x1B),
        (0x20, 0x21),
        (0x26, 0x27),
        (0x2C, 0x2D),
        (0x32, 0x33),
        (0x38, 0x39),
        (0x3E, 0x3F),
        (0x44, 0x45),
        (0x4A, 0x4B),
        (0x50, 0x51),
        (0x56, 0x57),
        (0x5C, 0x5D),
        (0x62, 0x63),
        (0x68, 0x69),
    ];
    for (cursor, location) in expected_locations {
        assert!(rel_finder.find_next());
        let rel32 = *rel_finder.get_rel32();
        assert_eq!(cursor, rel_finder.region().lo());
        assert_eq!(location, rel32.location as usize);
        assert_eq!(Some(location + 4), rel_finder.accept_it());
        assert!(!rel32.can_point_outside_section);
        rel_finder.accept();
    }
    assert!(!rel_finder.find_next());
}

#[test]
fn rel32_finder_x86_integrated() {
    let image = ConstBufferView::new(DATA_X86);
    let abs32_locations = to_deque(&ABS32_X86);
    let translator = trivial_translator(image.size());
    let mut rel_finder = Rel32FinderX86::new(image, &translator);

    let results: Vec<(OffsetT, RvaT)> = extract_rel32(image, &abs32_locations, 4, &mut rel_finder)
        .iter()
        .map(|rel32| (rel32.location, rel32.target_rva))
        .collect();

    let expected_results: Vec<(OffsetT, RvaT)> = vec![
        (0x04, 0x08),
        (0x0F, 0x13),
        (0x21, 0x25),
        (0x33, 0x37),
        (0x39, 0x3D),
        (0x4B, 0x4F),
        (0x57, 0x5B),
        (0x69, 0x6D),
    ];
    assert_eq!(expected_results, results);
}

#[test]
fn rel32_finder_x86_accept() {
    const DATA: [u8; 15] = [
        0xB9, 0x00, 0x00, 0x00, 0xE9, // 00: mov   E9000000
        0xE8, 0x00, 0x00, 0x00, 0xE9, // 05: call  E900000A
        0xE8, 0x00, 0x00, 0x00, 0xE9, // 0A: call  E900000F
    ];
    let image = ConstBufferView::new(&DATA);
    let translator = trivial_translator(image.size());
    let mut rel_finder = Rel32FinderX86::new(image, &translator);
    rel_finder.set_region(whole(image));

    fn next_location(rel_finder: &mut Rel32FinderX86<'_>) -> OffsetT {
        assert!(rel_finder.find_next());
        rel_finder.get_rel32().location
    }

    assert_eq!(0x05, next_location(&mut rel_finder)); // False positive.
    rel_finder.accept();
    // False negative: shadowed by 0x05
    // assert_eq!(0x06, next_location(&mut rel_finder));
    assert_eq!(0x0A, next_location(&mut rel_finder)); // False positive.
    assert_eq!(0x0B, next_location(&mut rel_finder)); // Found if 0x0A is discarded.
}

// Abs32 locations corresponding to |DATA_X64|, with width = 8.
const ABS32_X64: [OffsetT; 9] = [0x0C, 0x1F, 0x33, 0x3B, 0x49, 0x6A, 0x99, 0xB3, 0xCC];

#[test]
fn rel32_finder_x64_find_next() {
    let image = ConstBufferView::new(DATA_X64);
    let translator = trivial_translator(image.size());
    let mut rel_finder = Rel32FinderX64::new(image, &translator);
    rel_finder.set_region(whole(image));

    // Lists of expected locations as pairs of {cursor offset, rel32 offset},
    // ignoring |ABS32_X64|.
    let expected_locations: [(usize, usize); 18] = [
        (0x04, 0x04),
        (0x09, 0x09),
        (0x0E, 0x0F),
        (0x14, 0x15),
        (0x1A, 0x1B),
        (0x20, 0x21),
        (0x26, 0x27),
        (0x2C, 0x2D),
        (0x32, 0x33),
        (0x38, 0x39),
        (0x3E, 0x3F),
        (0x44, 0x45),
        (0x4A, 0x4B),
        (0x50, 0x51),
        (0x56, 0x57),
        (0x5C, 0x5D),
        (0x62, 0x63),
        (0x68, 0x69),
    ];
    let expected_locations_rip: [(usize, usize); 18] = [
        (0x6E, 0x6F),
        (0x74, 0x75),
        (0x7A, 0x7B),
        (0x80, 0x81),
        (0x86, 0x87),
        (0x8C, 0x8D),
        (0x93, 0x94),
        (0x9A, 0x9B),
        (0xA1, 0xA2),
        (0xA8, 0xA9),
        (0xAF, 0xB0),
        (0xB6, 0xB7),
        (0xBD, 0xBE),
        (0xC4, 0xC5),
        (0xCB, 0xCC),
        (0xD2, 0xD3),
        (0xD9, 0xDA),
        (0xE0, 0xE1),
    ];

    // Jump instructions, which cannot point outside section.
    for (cursor, location) in expected_locations {
        assert!(rel_finder.find_next());
        let rel32 = *rel_finder.get_rel32();
        assert_eq!(cursor, rel_finder.region().lo());
        assert_eq!(location, rel32.location as usize);
        assert_eq!(Some(location + 4), rel_finder.accept_it());
        assert!(!rel32.can_point_outside_section);
        rel_finder.accept();
    }
    // PC-relative data access instructions, which can point outside section.
    for (cursor, location) in expected_locations_rip {
        assert!(rel_finder.find_next());
        let rel32 = *rel_finder.get_rel32();
        assert_eq!(cursor, rel_finder.region().lo());
        assert_eq!(location, rel32.location as usize);
        assert_eq!(Some(location + 4), rel_finder.accept_it());
        assert!(rel32.can_point_outside_section); // Different from before.
        rel_finder.accept();
    }
    assert!(!rel_finder.find_next());
}

#[test]
fn rel32_finder_x64_integrated() {
    let image = ConstBufferView::new(DATA_X64);
    let abs32_locations = to_deque(&ABS32_X64);
    let translator = trivial_translator(image.size());
    let mut rel_finder = Rel32FinderX64::new(image, &translator);

    let results: Vec<(OffsetT, RvaT)> = extract_rel32(image, &abs32_locations, 8, &mut rel_finder)
        .iter()
        .map(|rel32| (rel32.location, rel32.target_rva))
        .collect();

    let expected_results: Vec<(OffsetT, RvaT)> = vec![
        (0x04, 0x08),
        (0x1B, 0x1F),
        (0x2D, 0x31),
        (0x45, 0x49),
        (0x57, 0x5B),
        (0x5D, 0x61),
        (0x63, 0x67),
        (0x75, 0x79),
        (0x7B, 0x7F),
        (0x81, 0x85),
        (0x87, 0x8B),
        (0x8D, 0x91),
        (0x94, 0x98),
        (0xA9, 0xAD),
        (0xBE, 0xC2),
        (0xC5, 0xC9),
        (0xDA, 0xDE),
        (0xE1, 0xE5),
    ];
    assert_eq!(expected_results, results);
}

// AArch32 ARM mode test data. (x) and +x entries are covered by abs32
// references (if used), which have width = 4.

// Abs32 locations corresponding to |DATA_AARCH32_ARM_MODE|, with width = 4.
const ABS32_AARCH32_ARM_MODE: [OffsetT; 2] = [0x6, 0x13];

#[test]
fn rel32_finder_aarch32_integrated_arm_mode_without_abs32() {
    let expected_results: Vec<(OffsetT, RvaT, AArch32AddrType)> = vec![
        (0x00, 0x80408, AArch32AddrType::A24),
        (0x04, 0x8040C, AArch32AddrType::A24),
        (0x08, 0x80410, AArch32AddrType::A24),
        (0x0C, 0x80414, AArch32AddrType::A24),
        (0x10, 0x80418, AArch32AddrType::A24),
        (0x14, 0x8041C, AArch32AddrType::A24),
        (0x18, 0x80420, AArch32AddrType::A24),
    ];
    let image = ConstBufferView::new(DATA_AARCH32_ARM_MODE);
    let translator = trivial_translator(image.size());
    let mut rel32_finder = Rel32FinderAArch32::new(image, &translator, false);
    let results: Vec<_> = extract_rel32(image, &VecDeque::new(), 4, &mut rel32_finder)
        .iter()
        .map(|r| (r.location, r.target_rva, r.type_))
        .collect();
    assert_eq!(expected_results, results);
}

#[test]
fn rel32_finder_aarch32_integrated_arm_mode_with_abs32() {
    let expected_results: Vec<(OffsetT, RvaT, AArch32AddrType)> = vec![
        (0x00, 0x80408, AArch32AddrType::A24),
        (0x0C, 0x80414, AArch32AddrType::A24),
        (0x18, 0x80420, AArch32AddrType::A24),
    ];
    let image = ConstBufferView::new(DATA_AARCH32_ARM_MODE);
    let abs32_locations = to_deque(&ABS32_AARCH32_ARM_MODE);
    let translator = trivial_translator(image.size());
    let mut rel32_finder = Rel32FinderAArch32::new(image, &translator, false);
    let results: Vec<_> = extract_rel32(image, &abs32_locations, 4, &mut rel32_finder)
        .iter()
        .map(|r| (r.location, r.target_rva, r.type_))
        .collect();
    assert_eq!(expected_results, results);
}

// AArch32 THUMB2 mode test data. (x) and +x entries are covered by abs32
// references (if used), which have width = 4.

// Abs32 locations corresponding to |DATA_AARCH32_THUMB2_MODE|, with width = 4.
const ABS32_AARCH32_THUMB2_MODE: [OffsetT; 4] = [0x05, 0x0E, 0x18, 0x27];

#[test]
fn rel32_finder_aarch32_integrated_thumb2_mode_without_abs32() {
    let expected_results: Vec<(OffsetT, RvaT, AArch32AddrType)> = vec![
        (0x00, 0x04, AArch32AddrType::T8),
        (0x02, 0x06, AArch32AddrType::T8),
        (0x04, 0x08, AArch32AddrType::T8),
        (0x06, 0x0A, AArch32AddrType::T8),
        (0x08, 0x0C, AArch32AddrType::T11),
        (0x0A, 0x0E, AArch32AddrType::T11),
        (0x0C, 0x10, AArch32AddrType::T11),
        (0x0E, 0x12, AArch32AddrType::T11),
        (0x10, 0x14, AArch32AddrType::T20),
        (0x14, 0x18, AArch32AddrType::T20),
        (0x18, 0x1C, AArch32AddrType::T20),
        (0x1C, 0x20, AArch32AddrType::T20),
        (0x20, 0x24, AArch32AddrType::T24),
        (0x24, 0x28, AArch32AddrType::T24),
        (0x28, 0x28, AArch32AddrType::T8),
        (0x2A, 0x2E, AArch32AddrType::T24),
        (0x2E, 0x30, AArch32AddrType::T24),
        (0x34, 0x38, AArch32AddrType::T24),
        (0x38, 0x3C, AArch32AddrType::T24),
    ];
    let image = ConstBufferView::new(DATA_AARCH32_THUMB2_MODE);
    let translator = trivial_translator(image.size());
    let mut rel32_finder = Rel32FinderAArch32::new(image, &translator, true);
    let results: Vec<_> = extract_rel32(image, &VecDeque::new(), 4, &mut rel32_finder)
        .iter()
        .map(|r| (r.location, r.target_rva, r.type_))
        .collect();
    assert_eq!(expected_results, results);
}

#[test]
fn rel32_finder_aarch32_integrated_thumb2_mode_with_abs32() {
    // Abs32 reference 0x27 disrupts alignment, and THUMB2 disassembly starts at
    // 0x2C, causing the 0x2E result to be excluded.
    let expected_results: Vec<(OffsetT, RvaT, AArch32AddrType)> = vec![
        (0x00, 0x04, AArch32AddrType::T8),
        (0x02, 0x06, AArch32AddrType::T8),
        (0x0A, 0x0E, AArch32AddrType::T11),
        (0x0C, 0x10, AArch32AddrType::T11),
        (0x14, 0x18, AArch32AddrType::T20),
        (0x1C, 0x20, AArch32AddrType::T20),
        (0x20, 0x24, AArch32AddrType::T24),
        (0x34, 0x38, AArch32AddrType::T24),
        (0x38, 0x3C, AArch32AddrType::T24),
    ];
    let image = ConstBufferView::new(DATA_AARCH32_THUMB2_MODE);
    let abs32_locations = to_deque(&ABS32_AARCH32_THUMB2_MODE);
    let translator = trivial_translator(image.size());
    let mut rel32_finder = Rel32FinderAArch32::new(image, &translator, true);
    let results: Vec<_> = extract_rel32(image, &abs32_locations, 4, &mut rel32_finder)
        .iter()
        .map(|r| (r.location, r.target_rva, r.type_))
        .collect();
    assert_eq!(expected_results, results);
}

// Abs32 locations corresponding to |DATA_AARCH64|, with width = 8.
const ABS32_AARCH64: [OffsetT; 2] = [0x07, 0x14];

#[test]
fn rel32_finder_aarch64_integrated_without_abs32() {
    let expected_results: Vec<(OffsetT, RvaT, AArch64AddrType)> = vec![
        (0x00, 0x00, AArch64AddrType::Immd14),
        (0x04, 0x04, AArch64AddrType::Immd14),
        (0x08, 0x08, AArch64AddrType::Immd14),
        (0x0C, 0x0C, AArch64AddrType::Immd19),
        (0x10, 0x10, AArch64AddrType::Immd19),
        (0x14, 0x14, AArch64AddrType::Immd19),
        (0x18, 0x18, AArch64AddrType::Immd26),
        (0x1C, 0x1C, AArch64AddrType::Immd26),
        (0x20, 0x20, AArch64AddrType::Immd26),
        (0x24, 0x24, AArch64AddrType::Immd26),
    ];
    let image = ConstBufferView::new(DATA_AARCH64);
    let translator = trivial_translator(image.size());
    let mut rel32_finder = Rel32FinderAArch64::new(image, &translator);
    let results: Vec<_> = extract_rel32(image, &VecDeque::new(), 8, &mut rel32_finder)
        .iter()
        .map(|r| (r.location, r.target_rva, r.type_))
        .collect();
    assert_eq!(expected_results, results);
}

#[test]
fn rel32_finder_aarch64_integrated_with_abs32() {
    let expected_results: Vec<(OffsetT, RvaT, AArch64AddrType)> = vec![
        (0x00, 0x00, AArch64AddrType::Immd14),
        (0x10, 0x10, AArch64AddrType::Immd19),
        (0x1C, 0x1C, AArch64AddrType::Immd26),
        (0x20, 0x20, AArch64AddrType::Immd26),
        (0x24, 0x24, AArch64AddrType::Immd26),
    ];
    let image = ConstBufferView::new(DATA_AARCH64);
    let abs32_locations = to_deque(&ABS32_AARCH64);
    let translator = trivial_translator(image.size());
    let mut rel32_finder = Rel32FinderAArch64::new(image, &translator);
    let results: Vec<_> = extract_rel32(image, &abs32_locations, 8, &mut rel32_finder)
        .iter()
        .map(|r| (r.location, r.target_rva, r.type_))
        .collect();
    assert_eq!(expected_results, results);
}
