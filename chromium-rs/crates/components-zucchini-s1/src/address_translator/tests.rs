// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/zucchini/address_translator_unittest.cc`.

use components_signin_s1::image_utils::{OffsetT, INVALID_OFFSET};

use super::{
    AddressTranslator, OffsetToRvaCache, RvaT, RvaToOffsetCache, Status, Unit, INVALID_RVA,
};

const K_OK: Status = Status::Success;

fn unit(offset_begin: OffsetT, offset_size: OffsetT, rva_begin: RvaT, rva_size: RvaT) -> Unit {
    Unit {
        offset_begin,
        offset_size,
        rva_begin,
        rva_size,
    }
}

// Initializes `translator` from specs of the form "..AAA...|....aaaa". The
// text before '|' gives the offset range and the text after it gives the RVA
// range. A '.' is blank, and a '!' is a special character that counts as
// blank but adds no size. The C++ `InitializeWithStrings()`.
fn initialize_with_strings(translator: &mut AddressTranslator, specs: &[&str]) -> Status {
    let mut units = Vec::new();
    for spec in specs {
        let (s1, s2) = spec.split_once('|').expect("spec needs a '|'");
        let first_non_blank = |t: &str| t.chars().take_while(|&ch| ch == '.').count();
        let count_non_special = |t: &str| t.chars().filter(|&ch| ch != '.' && ch != '!').count();
        units.push(unit(
            first_non_blank(s1) as OffsetT,
            count_non_special(s1) as OffsetT,
            first_non_blank(s2) as RvaT,
            count_non_special(s2) as RvaT,
        ));
    }
    translator.initialize(units)
}

// Simple test: initializes a translator from `specs`, and checks `expected`.
fn simple_test(specs: &[&str], expected: Status, case_name: &str) {
    let mut translator = AddressTranslator::new();
    let result = initialize_with_strings(&mut translator, specs);
    assert_eq!(expected, result, "{case_name}");
}

// Replaces every `ch` in `s` with '.'.
fn to_period(s: &str, ch: char) -> String {
    s.replace(ch, ".")
}

// Rearranges `v` into the next lexicographic permutation. Returns false if `v`
// was the last permutation, in which case `v` is sorted again.
fn next_permutation<T: Ord>(v: &mut [T]) -> bool {
    let Some(i) = (1..v.len()).rev().find(|&i| v[i - 1] < v[i]) else {
        v.reverse();
        return false;
    };
    let j = (i..v.len()).rev().find(|&j| v[i - 1] < v[j]).unwrap_or(i);
    v.swap(i - 1, j);
    v[i..].reverse();
    true
}

#[test]
fn empty() {
    let mut translator = AddressTranslator::new();
    assert_eq!(K_OK, translator.initialize(Vec::new()));
    let fake_offset_begin = translator.fake_offset_begin();

    // Optimized versions.
    let offset_to_rva = OffsetToRvaCache::new(&translator);
    let rva_to_offset = RvaToOffsetCache::new(&translator);

    assert_eq!(INVALID_RVA, translator.offset_to_rva(0));
    assert_eq!(INVALID_RVA, translator.offset_to_rva(100));
    assert_eq!(INVALID_RVA, offset_to_rva.convert(0));
    assert_eq!(INVALID_RVA, offset_to_rva.convert(100));

    assert_eq!(INVALID_OFFSET, translator.rva_to_offset(0));
    assert_eq!(INVALID_OFFSET, translator.rva_to_offset(100));
    assert_eq!(INVALID_OFFSET, rva_to_offset.convert(0));
    assert_eq!(INVALID_OFFSET, rva_to_offset.convert(100));

    assert_eq!(INVALID_RVA, translator.offset_to_rva(fake_offset_begin));
    assert_eq!(INVALID_RVA, offset_to_rva.convert(fake_offset_begin));
}

#[test]
fn single() {
    let mut translator = AddressTranslator::new();
    // Offsets to RVA: [10, 30) -> [100, 120).
    assert_eq!(K_OK, translator.initialize(vec![unit(10, 20, 100, 20)]));
    let fake_offset_begin = translator.fake_offset_begin();

    // Optimized versions.
    let offset_to_rva = OffsetToRvaCache::new(&translator);
    let rva_to_offset = RvaToOffsetCache::new(&translator);
    assert_eq!(30, fake_offset_begin); // Test implementation detail.

    // Offsets to RVAs.
    let test_cases1: [(OffsetT, RvaT); 6] = [
        (0, INVALID_RVA),
        (9, INVALID_RVA),
        (10, 100),
        (20, 110),
        (29, 119),
        (30, INVALID_RVA),
    ];
    for (input, expect) in test_cases1 {
        assert_eq!(expect, translator.offset_to_rva(input));
        assert_eq!(expect, offset_to_rva.convert(input));
    }

    // RVAs to offsets.
    let test_cases2: [(RvaT, OffsetT); 6] = [
        (0, INVALID_OFFSET),
        (99, INVALID_OFFSET),
        (100, 10),
        (110, 20),
        (119, 29),
        (120, INVALID_OFFSET),
    ];
    for (input, expect) in test_cases2 {
        assert_eq!(expect, translator.rva_to_offset(input));
        assert_eq!(expect, rva_to_offset.convert(input));
    }
}

#[test]
fn single_dangling_rva() {
    let mut translator = AddressTranslator::new();
    // Offsets to RVA: [10, 30) -> [100, 120 + 7), so has dangling RVAs.
    assert_eq!(K_OK, translator.initialize(vec![unit(10, 20, 100, 20 + 7)]));
    let fake_offset_begin = translator.fake_offset_begin();

    assert_eq!(30, fake_offset_begin); // Test implementation detail.

    // Optimized versions.
    let offset_to_rva = OffsetToRvaCache::new(&translator);
    let rva_to_offset = RvaToOffsetCache::new(&translator);

    // Offsets to RVAs.
    let test_cases1: [(OffsetT, RvaT); 11] = [
        (0, INVALID_RVA),
        (9, INVALID_RVA),
        (10, 100),
        (20, 110),
        (29, 119),
        (30, INVALID_RVA),
        // Fake offsets to dangling RVAs.
        (fake_offset_begin + 100, INVALID_RVA),
        (fake_offset_begin + 119, INVALID_RVA),
        (fake_offset_begin + 120, 120),
        (fake_offset_begin + 126, 126),
        (fake_offset_begin + 127, INVALID_RVA),
    ];
    for (input, expect) in test_cases1 {
        assert_eq!(expect, translator.offset_to_rva(input));
        assert_eq!(expect, offset_to_rva.convert(input));
    }

    // RVAs to offsets.
    let test_cases2: [(RvaT, OffsetT); 8] = [
        (0, INVALID_OFFSET),
        (99, INVALID_OFFSET),
        (100, 10),
        (110, 20),
        (119, 29),
        // Dangling RVAs to fake offsets.
        (120, fake_offset_begin + 120),
        (126, fake_offset_begin + 126),
        (127, INVALID_OFFSET),
    ];
    for (input, expect) in test_cases2 {
        assert_eq!(expect, translator.rva_to_offset(input));
        assert_eq!(expect, rva_to_offset.convert(input));
    }
}

#[test]
fn basic_usage() {
    let mut translator = AddressTranslator::new();
    // Offsets covered: [10, 30), [40, 70), [70, 110).
    // Map to RVAs: [200, 220 + 5), [300, 330), [100, 140), so has dangling RVAs.
    let result = translator.initialize(vec![
        unit(10, 20, 200, 20 + 5), // Has dangling RVAs.
        unit(40, 30, 300, 20),     // Extra offset truncated and ignored.
        unit(50, 20, 310, 20),     // Overlap with previous: Merged.
        unit(70, 40, 100, 20),     // Tangent with previous but inconsistent; extra
        // offset truncated and ignored.
        unit(90, 20, 120, 20), // Tangent with previous and consistent: Merged.
    ]);
    assert_eq!(K_OK, result);
    let fake_offset_begin = translator.fake_offset_begin();
    assert_eq!(110, fake_offset_begin); // Test implementation detail.

    // Optimized versions.
    let offset_to_rva = OffsetToRvaCache::new(&translator);
    let rva_to_offset = RvaToOffsetCache::new(&translator);

    // Offsets to RVAs.
    let test_cases1: [(OffsetT, RvaT); 17] = [
        (0, INVALID_RVA),
        (9, INVALID_RVA),
        (10, 200),
        (20, 210),
        (29, 219),
        (30, INVALID_RVA),
        (39, INVALID_RVA),
        (40, 300),
        (55, 315),
        (69, 329),
        (70, 100),
        (90, 120),
        (109, 139),
        (110, INVALID_RVA),
        // Fake offsets to dangling RVAs.
        (fake_offset_begin + 220, 220),
        (fake_offset_begin + 224, 224),
        (fake_offset_begin + 225, INVALID_RVA),
    ];
    for (input, expect) in test_cases1 {
        assert_eq!(expect, translator.offset_to_rva(input));
        assert_eq!(expect, offset_to_rva.convert(input));
    }

    // RVAs to offsets.
    let test_cases2: [(RvaT, OffsetT); 19] = [
        (0, INVALID_OFFSET),
        (99, INVALID_OFFSET),
        (100, 70),
        (120, 90),
        (139, 109),
        (140, INVALID_OFFSET),
        (199, INVALID_OFFSET),
        (200, 10),
        (210, 20),
        (219, 29),
        (225, INVALID_OFFSET),
        (299, INVALID_OFFSET),
        (300, 40),
        (315, 55),
        (329, 69),
        (330, INVALID_OFFSET),
        // Dangling RVAs to fake offsets.
        (220, fake_offset_begin + 220),
        (224, fake_offset_begin + 224),
        (225, INVALID_OFFSET),
    ];
    for (input, expect) in test_cases2 {
        assert_eq!(expect, translator.rva_to_offset(input));
        assert_eq!(expect, rva_to_offset.convert(input));
    }
}

#[test]
fn overflow() {
    {
        let mut translator1 = AddressTranslator::new();
        assert_eq!(
            Status::ErrorOverflow,
            translator1.initialize(vec![unit(0, 0xC000_0000, 0, 0xC000_0000)])
        );
    }
    {
        let mut translator2 = AddressTranslator::new();
        assert_eq!(
            Status::ErrorOverflow,
            translator2.initialize(vec![unit(0, 0, 0, 0xC000_0000)])
        );
    }
    {
        // Units are okay, but the limitations of the heuristic to convert
        // dangling RVA to fake offset make `initialize()` fail.
        let mut translator3 = AddressTranslator::new();
        assert_eq!(
            Status::ErrorFakeOffsetBeginTooLarge,
            translator3.initialize(vec![
                unit(32, 0, 32, 0x5000_0000),
                unit(0x5000_0000, 16, 0, 16),
            ])
        );
    }
}

// Sanity test for `initialize_with_strings()`.
#[test]
fn add_unit_as_string() {
    {
        let mut translator1 = AddressTranslator::new();
        assert_eq!(
            K_OK,
            initialize_with_strings(&mut translator1, &["..A..|.aaa."])
        );
        let unit1 = translator1.units_sorted_by_offset()[0];
        assert_eq!(2, unit1.offset_begin);
        assert_eq!(1, unit1.offset_size);
        assert_eq!(1, unit1.rva_begin);
        assert_eq!(3, unit1.rva_size);
    }
    {
        let mut translator2 = AddressTranslator::new();
        assert_eq!(
            K_OK,
            initialize_with_strings(&mut translator2, &[".....!...|.bbbbbb..."])
        );
        let unit2 = translator2.units_sorted_by_offset()[0];
        assert_eq!(5, unit2.offset_begin);
        assert_eq!(0, unit2.offset_size);
        assert_eq!(1, unit2.rva_begin);
        assert_eq!(6, unit2.rva_size);
    }
}

// `initialize()` lists Unit merging examples in comments. The format is
// different from that used by `initialize_with_strings()`, but adapting them
// is easy, so we may as well do so.
#[test]
fn overlap_from_comment() {
    // (rva, offset, expected). RVA comes first in these cases.
    let test_cases = [
        ("..ssssffff..", "..SSSSFFFF..", K_OK),
        ("..ssssffff..", "..SSSS..FFFF..", K_OK),
        ("..ssssffff..", "..FFFF..SSSS..", K_OK),
        ("..ssssffff..", "..SSOOFF..", Status::ErrorBadOverlap),
        ("..sssooofff..", "..SSSOOOFFF..", K_OK),
        ("..sssooofff..", "..SSSSSOFFFFF..", Status::ErrorBadOverlap),
        ("..sssooofff..", "..FFOOOOSS..", Status::ErrorBadOverlap),
        ("..sssooofff..", "..SSSOOOF..", K_OK),
        ("..sssooofff..", "..SSSOOOF..", K_OK),
        ("..sssooosss..", "..SSSOOOS..", K_OK),
        ("..sssooofff..", "..SSSOO..", K_OK),
        (
            "..sssooofff..",
            "..SSSOFFF..",
            Status::ErrorBadOverlapDanglingRva,
        ),
        (
            "..sssooosss..",
            "..SSSOOSSSS..",
            Status::ErrorBadOverlapDanglingRva,
        ),
        ("..oooooo..", "..OOO..", K_OK),
    ];

    for (idx, (rva_str, offset_str, expected)) in test_cases.into_iter().enumerate() {
        let base_str = format!("{offset_str}|{rva_str}");
        let unit_str1 = to_period(&to_period(&base_str, 'S'), 's');
        let unit_str2 = to_period(&to_period(&base_str, 'F'), 'f');
        simple_test(
            &[unit_str1.as_str(), unit_str2.as_str()],
            expected,
            &format!("Case #{idx}"),
        );
    }
}

// Runs each of `test_cases` against `unit_str1`, in both orders.
fn run_two_unit_overlap_test(unit_str1: &str, test_cases: &[(&str, Status)]) {
    for (i, (unit_str2, expected)) in test_cases.iter().enumerate() {
        let case = format!("Case #{i}: {unit_str2}");
        simple_test(&[unit_str1, unit_str2], *expected, &case);
        // Switch order. Expect same results.
        simple_test(&[unit_str2, unit_str1], *expected, &case);
    }
}

#[test]
fn overlap() {
    let unit_str1 = "....AAA.......|.....aaa......";

    let test_cases = [
        //....AAA.......|.....aaa......   The first Unit.
        ("....BBB.......|.....bbb......", K_OK),
        ("..BBB.........|...bbb........", K_OK),
        ("......BBB.....|.......bbb....", K_OK),
        ("..BBBBBBBBB...|...bbb........", K_OK), // Extra offset gets truncated.
        ("......BBBBBBBB|.......bbb....", K_OK),
        ("....BBB.......|.......bbb....", Status::ErrorBadOverlap),
        ("..BBB.........|.......bbb....", Status::ErrorBadOverlap),
        (".......BBB....|.......bbb....", Status::ErrorBadOverlap),
        //....AAA.......|.....aaa......   The first Unit.
        ("....BBB.......|..........bbb.", Status::ErrorBadOverlap),
        ("..........BBB.|.......bbb....", Status::ErrorBadOverlap),
        ("......BBB.....|.....bbb......", Status::ErrorBadOverlap),
        ("......BBB.....|..bbb.........", Status::ErrorBadOverlap),
        ("......BBB.....|bbb...........", Status::ErrorBadOverlap),
        ("BBB...........|bbb...........", K_OK), // Disjoint.
        ("........BBB...|.........bbb..", K_OK), // Disjoint.
        ("BBB...........|..........bbb.", K_OK), // Disjoint, offset elsewhere.
        //....AAA.......|.....aaa......   The first Unit.
        (".BBB..........|..bbb.........", K_OK), // Tangent.
        (".......BBB....|........bbb...", K_OK), // Tangent.
        (".BBB..........|........bbb...", K_OK), // Tangent, offset elsewhere.
        ("BBBBBB........|bbb...........", K_OK), // Repeat, with extra offsets.
        ("........BBBB..|.........bbb..", K_OK),
        ("BBBBBB........|..........bbb.", K_OK),
        (".BBBBBB.......|..bbb.........", K_OK),
        (".......BBBBB..|........bbb...", K_OK),
        //....AAA.......|.....aaa......   The first Unit.
        (".BBB..........|........bbb...", K_OK), // Tangent, offset elsewhere.
        ("..BBB.........|........bbb...", Status::ErrorBadOverlap),
        ("...BB.........|....bb........", K_OK),
        ("....BB........|.....bb.......", K_OK),
        (".......BB.....|........bb....", K_OK),
        ("...BBBBBB.....|....bbbbbb....", K_OK),
        ("..BBBBBB......|...bbbbbb.....", K_OK),
        ("......BBBBBB..|.......bbbbbb.", K_OK),
        //....AAA.......|.....aaa......   The first Unit.
        ("BBBBBBBBBBBBBB|bbbbbbbbbbbbbb", Status::ErrorBadOverlap),
        ("B.............|b.............", K_OK),
        ("B.............|.............b", K_OK),
        ("....B.........|.....b........", K_OK),
        ("....B.........|......b.......", Status::ErrorBadOverlap),
        ("....B.........|......b.......", Status::ErrorBadOverlap),
        ("....BBB.......|.....bb.......", K_OK),
        ("....BBBB......|.....bbb......", K_OK),
        //....AAA.......|.....aaa......   The first Unit.
        (".........BBBBB|.b............", K_OK),
        ("....AAA.......|.....!........", K_OK),
        ("....!.........|.....!........", K_OK), // Empty units get deleted early.
        ("....!.........|..........!...", K_OK), // Forgiving!
    ];

    run_two_unit_overlap_test(unit_str1, &test_cases);
}

#[test]
fn overlap_offset_multiple() {
    // Simple case. Note that RVA ranges don't get merged.
    simple_test(&["A..|a....", ".A.|..a..", "..A|....a"], K_OK, "Case #0");

    // Offset range 1 overlaps 2 and 3, but truncation takes place to trim down
    // offset ranges, so still successful.
    simple_test(&["..A|a....", ".AA|..a..", "AAA|....a"], K_OK, "Case #1");

    // Offset range 2 and 3 overlap, so fail.
    simple_test(
        &["A..|a....", ".A.|..a..", ".A.|....a"],
        Status::ErrorBadOverlap,
        "Case #2",
    );
}

#[test]
fn overlap_dangling() {
    // The first Unit has dangling RVAs.
    let unit_str1 = "....AAA.......|.....aaaaaa...";

    let test_cases = [
        //....AAA.......|.....aaaaaa...   The first Unit.
        ("....BBB.......|.....bbbbbb...", K_OK),
        ("....BBB.......|.....bbbbb....", K_OK),
        ("....BBB.......|.....bbbb.....", K_OK),
        ("....BBB.......|.....bbb......", K_OK),
        (
            ".....BBB......|......bbb.....",
            Status::ErrorBadOverlapDanglingRva,
        ),
        (".....BB.......|......bbb.....", K_OK),
        ("....BBB.......|.....bbbbbbbb.", K_OK),
        ("..BBBBB.......|...bbbbbbbb...", K_OK),
        //....AAA.......|.....aaaaaa...   The first Unit.
        ("......!.......|.bbb..........", Status::ErrorBadOverlap),
        ("..BBBBB.......|...bbbbb......", K_OK),
        (".......BBB....|.bbb..........", K_OK), // Tangent: Can go elsewhere.
        (".......BBB....|.bbbb.........", K_OK), // Can be another dangling RVA.
        (".......!......|.bbbb.........", K_OK), // Same with empty.
        ("......!.......|.......!......", K_OK), // Okay, but gets deleted.
        (
            "......!.......|.......b......",
            Status::ErrorBadOverlapDanglingRva,
        ),
        ("......B.......|.......b......", K_OK),
        //....AAA.......|.....aaaaaa...   The first Unit.
        (
            "......BBBB....|.......bbbb...",
            Status::ErrorBadOverlapDanglingRva,
        ),
        (
            "......BB......|.......bb.....",
            Status::ErrorBadOverlapDanglingRva,
        ),
        ("......BB......|bb............", Status::ErrorBadOverlap),
    ];

    run_two_unit_overlap_test(unit_str1, &test_cases);
}

// Tests the implementation, since the algorithm is tricky.
#[test]
fn merge() {
    // Merge a bunch of overlapping Units into one big Unit.
    let mut test_case1 = vec![
        "AAA.......|.aaa......", // Comment to prevent wrap by formatter.
        "AA........|.aa.......",
        "..AAA.....|...aaa....",
        "....A.....|.....a....",
        ".....AAA..|......aaa.",
        "........A.|.........a",
    ];
    // Try all 6! permutations.
    test_case1.sort();
    loop {
        let mut translator1 = AddressTranslator::new();
        assert_eq!(K_OK, initialize_with_strings(&mut translator1, &test_case1));
        assert_eq!(9, translator1.fake_offset_begin());

        let expected = unit(0, 9, 1, 9);
        assert_eq!(1, translator1.units_sorted_by_offset().len());
        assert_eq!(expected, translator1.units_sorted_by_offset()[0]);
        assert_eq!(1, translator1.units_sorted_by_rva().len());
        assert_eq!(expected, translator1.units_sorted_by_rva()[0]);
        if !next_permutation(&mut test_case1) {
            break;
        }
    }

    // Merge RVA-adjacent Units into two Units.
    let mut test_case2 = vec![
        ".....A..|.a......", // First Unit.
        "......A.|..a.....",
        "A.......|...a....", // Second Unit: RVA-adjacent to first Unit, but
        ".A......|....a...", // offset would become inconsistent, so a new
        "..A.....|.....a..", // Unit gets created.
    ];
    // Try all 5! permutations.
    test_case2.sort();
    loop {
        let mut translator2 = AddressTranslator::new();
        assert_eq!(K_OK, initialize_with_strings(&mut translator2, &test_case2));
        assert_eq!(7, translator2.fake_offset_begin());

        let expected1 = unit(0, 3, 3, 3);
        let expected2 = unit(5, 2, 1, 2);
        assert_eq!(2, translator2.units_sorted_by_offset().len());
        assert_eq!(expected1, translator2.units_sorted_by_offset()[0]);
        assert_eq!(expected2, translator2.units_sorted_by_offset()[1]);
        assert_eq!(2, translator2.units_sorted_by_rva().len());
        assert_eq!(expected2, translator2.units_sorted_by_rva()[0]);
        assert_eq!(expected1, translator2.units_sorted_by_rva()[1]);
        if !next_permutation(&mut test_case2) {
            break;
        }
    }
}

#[test]
fn rva_to_offset_cache_is_valid() {
    let mut translator = AddressTranslator::new();
    // Notice that the second section has dangling RVA.
    assert_eq!(
        K_OK,
        translator.initialize(vec![
            unit(0x04, 0x28, 0x1A00, 0x28),
            unit(0x30, 0x10, 0x3A00, 0x30),
        ])
    );
    let rva_checker = RvaToOffsetCache::new(&translator);

    assert!(!rva_checker.is_valid(INVALID_RVA));

    for i in 0..0x28 {
        assert!(rva_checker.is_valid(0x1A00 + i));
    }
    assert!(!rva_checker.is_valid(0x1A00 + 0x28));
    assert!(!rva_checker.is_valid(0x1A00 + 0x29));
    assert!(!rva_checker.is_valid(0x1A00 - 1));
    assert!(!rva_checker.is_valid(0x1A00 - 2));

    for i in 0..0x30 {
        assert!(rva_checker.is_valid(0x3A00 + i));
    }
    assert!(!rva_checker.is_valid(0x3A00 + 0x30));
    assert!(!rva_checker.is_valid(0x3A00 + 0x31));
    assert!(!rva_checker.is_valid(0x3A00 - 1));
    assert!(!rva_checker.is_valid(0x3A00 - 2));

    assert!(!rva_checker.is_valid(0));
    assert!(!rva_checker.is_valid(0x10));
    assert!(!rva_checker.is_valid(0x7FFF_FFFF));
    assert!(!rva_checker.is_valid(0xFFFF_FFFF));
}
