// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/system_cpu/procfs_stat_cpu_parser_unittest.cc`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use components_offline_pages_s1::core_times::CoreTimes;

use crate::procfs_stat_cpu_parser::ProcfsStatCpuParser;

/// A temporary directory with a fake `stat` file, removed on drop. This is the
/// fixture of the C++ test (`temp_dir_` and `fake_stat_path_`).
struct FakeStatFile {
    dir: PathBuf,
    path: PathBuf,
}

impl FakeStatFile {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "procfs_stat_cpu_parser_test_{}_{}",
            std::process::id(),
            n
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("stat");
        // Create the file before the parser is created, as the C++ SetUp does.
        std::fs::write(&path, b"").expect("create fake stat file");
        FakeStatFile { dir, path }
    }

    /// Replaces the contents of the fake file. This is `WriteFakeStat`.
    fn write(&self, contents: &str) {
        std::fs::write(&self.path, contents.as_bytes()).expect("write fake stat file");
    }
}

impl Drop for FakeStatFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The ten numbers of a `CoreTimes` in the order of `/proc/stat`.
fn values(core: &CoreTimes) -> [u64; 10] {
    [
        core.user(),
        core.nice(),
        core.system(),
        core.idle(),
        core.iowait(),
        core.irq(),
        core.softirq(),
        core.steal(),
        core.guest(),
        core.guest_nice(),
    ]
}

const ZERO: [u64; 10] = [0; 10];

#[test]
fn production_data_no_crash() {
    let mut parser = ProcfsStatCpuParser::for_production();
    assert!(
        parser.update(),
        "could not parse {}",
        crate::procfs_stat_cpu_parser::PROCFS_STAT_PATH
    );
}

#[test]
fn missing_file() {
    let fake = FakeStatFile::new();
    let parser_fixture = ProcfsStatCpuParser::new(&fake.path);
    std::fs::remove_file(&fake.path).expect("delete fake stat file");
    let mut parser = ProcfsStatCpuParser::new(&fake.path);

    assert!(!parser.update());
    assert_eq!(parser.core_times().len(), 0);
    assert_eq!(parser_fixture.core_times().len(), 0);
}

#[test]
fn empty_file() {
    let fake = FakeStatFile::new();
    let mut parser = ProcfsStatCpuParser::new(&fake.path);
    fake.write("");
    assert_eq!(std::fs::metadata(&fake.path).map(|m| m.len()).ok(), Some(0));
    assert!(parser.update());

    assert_eq!(parser.core_times().len(), 0);
}

#[test]
fn single_core_single_digit() {
    // Zero is not used as a value, because it is the initial value of CoreTimes
    // members. Avoiding that value brings assurance that update() modified the
    // CoreTimes member.
    let fake = FakeStatFile::new();
    let mut parser = ProcfsStatCpuParser::new(&fake.path);
    fake.write("cpu0 1 2 3 4 5 6 7 8 9 1");
    assert!(parser.update());

    assert_eq!(parser.core_times().len(), 1);
    assert_eq!(
        values(&parser.core_times()[0]),
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 1]
    );
}

#[test]
fn single_core_multiple_digits() {
    // Checks that the number parser can parse numbers of various sizes. The sizes
    // are not in ascending order, to make sure that the number size isn't in sync
    // with a loop counter.
    //
    // Number of digits in each number: 2 4 3 6 5 8 7 9 1 10
    let fake = FakeStatFile::new();
    let mut parser = ProcfsStatCpuParser::new(&fake.path);
    fake.write("cpu0 12 3456 789 102345 67890 12345678 9012345 678901234 5 1234567890");
    assert!(parser.update());

    assert_eq!(parser.core_times().len(), 1);
    assert_eq!(
        values(&parser.core_times()[0]),
        [12, 3456, 789, 102345, 67890, 12345678, 9012345, 678901234, 5, 1234567890]
    );
}

#[test]
fn single_core_too_many_numbers() {
    let fake = FakeStatFile::new();
    let mut parser = ProcfsStatCpuParser::new(&fake.path);
    fake.write("cpu0 10 11 12 13 14 15 16 17 18 19 20 21 22 23");
    assert!(parser.update());

    assert_eq!(parser.core_times().len(), 1);
    assert_eq!(
        values(&parser.core_times()[0]),
        [10, 11, 12, 13, 14, 15, 16, 17, 18, 19]
    );
}

#[test]
fn single_core_too_few_numbers() {
    let test_cases = [
        "cpu0 1 2 3 4 5 6 7 8 9",
        "cpu0 1 2 3 4 5 6 7 8",
        "cpu0 1 2 3 4 5 6 7",
        "cpu0 1 2 3 4 5 6",
        "cpu0 1 2 3 4 5",
        "cpu0 1 2 3 4",
        "cpu0 1 2 3",
        "cpu0 1 2",
        "cpu0 1",
    ];

    for test_case in test_cases {
        let fake = FakeStatFile::new();
        let mut parser = ProcfsStatCpuParser::new(&fake.path);
        fake.write(test_case);
        assert!(parser.update(), "{test_case}");

        assert_eq!(parser.core_times().len(), 1, "{test_case}");
        assert_eq!(values(&parser.core_times()[0]), ZERO, "{test_case}");
    }
}

#[test]
fn single_core_no_numbers() {
    let fake = FakeStatFile::new();
    let mut parser = ProcfsStatCpuParser::new(&fake.path);
    fake.write("cpu0");
    assert!(parser.update());
    assert_eq!(parser.core_times().len(), 0);
}

#[test]
fn incorrect_core_specifier() {
    let test_cases = [
        "dpu0 1 2 3 4 5 6 7 8 9 0",
        "cru0 1 2 3 4 5 6 7 8 9 0",
        "cpv0 1 2 3 4 5 6 7 8 9 0",
        "cpu 1 2 3 4 5 6 7 8 9 0",
        "cpua 1 2 3 4 5 6 7 8 9 0",
        "cpu- 1 2 3 4 5 6 7 8 9 0",
        "cpu-1 1 2 3 4 5 6 7 8 9 0",
        "cpu-100 1 2 3 4 5 6 7 8 9 0",
        "cpu1a 1 2 3 4 5 6 7 8 9 0",
        "cpu1- 1 2 3 4 5 6 7 8 9 0",
        "cpu\u{1f41b} 1 2 3 4 5 6 7 8 9 0",
        "cpu1\u{1f41b} 1 2 3 4 5 6 7 8 9 0",
        "cpu\u{1f41b}1 1 2 3 4 5 6 7 8 9 0",
    ];
    for test_case in test_cases {
        let fake = FakeStatFile::new();
        let mut parser = ProcfsStatCpuParser::new(&fake.path);
        fake.write(test_case);
        assert!(parser.update(), "{test_case}");
        assert_eq!(parser.core_times().len(), 0, "{test_case}");
    }
}

#[test]
fn invalid_first_number() {
    let test_cases = [
        "cpu0 a 2 3 4 5 6 7 8 9 10",
        "cpu0 - 2 3 4 5 6 7 8 9 10",
        "cpu0 -1 2 3 4 5 6 7 8 9 10",
        "cpu0 -100 2 3 4 5 6 7 8 9 10",
        "cpu0 1a 2 3 4 5 6 7 8 9 10",
        "cpu0 1234a 2 3 4 5 6 7 8 9 10",
        "cpu0 123456789012345678901 2 3 4 5 6 7 8 9 10",
        "cpu0 -123456789012345678901 2 3 4 5 6 7 8 9 10",
        "cpu0 18446744073709551616 2 3 4 5 6 7 8 9 10",
        "cpu0 \u{1f41b} 2 3 4 5 6 7 8 9 10",
        "cpu0 1\u{1f41b} 2 3 4 5 6 7 8 9 10",
        "cpu0 \u{1f41b}1 2 3 4 5 6 7 8 9 10",
    ];
    for test_case in test_cases {
        let fake = FakeStatFile::new();
        let mut parser = ProcfsStatCpuParser::new(&fake.path);
        fake.write(test_case);
        assert!(parser.update(), "{test_case}");

        assert_eq!(parser.core_times().len(), 1, "{test_case}");
        assert_eq!(values(&parser.core_times()[0]), ZERO, "{test_case}");
    }
}

#[test]
fn invalid_number_skipped() {
    // (line, index of the invalid number, or 10 when none is invalid)
    let test_cases = [
        ("cpu0 1 2 3 4 5 6 7 8 9 10", 10),
        ("cpu0 a 2 3 4 5 6 7 8 9 10", 0),
        ("cpu0 1 a 3 4 5 6 7 8 9 10", 1),
        ("cpu0 1 2 a 4 5 6 7 8 9 10", 2),
        ("cpu0 1 2 3 a 5 6 7 8 9 10", 3),
        ("cpu0 1 2 3 4 a 6 7 8 9 10", 4),
        ("cpu0 1 2 3 4 5 a 7 8 9 10", 5),
        ("cpu0 1 2 3 4 5 6 a 8 9 10", 6),
        ("cpu0 1 2 3 4 5 6 7 a 9 10", 7),
        ("cpu0 1 2 3 4 5 6 7 8 a 10", 8),
        ("cpu0 1 2 3 4 5 6 7 8 9 a", 9),
        ("cpu0 1 \u{1f41b} 3 4 5 6 7 8 9 10", 1),
        ("cpu0 1 2 3\u{1f41b} 4 5 6 7 8 9 10", 2),
        ("cpu0 1 2 3 \u{1f41b}4 5 6 7 8 9 10", 3),
    ];
    for (line, invalid_index) in test_cases {
        let fake = FakeStatFile::new();
        let mut parser = ProcfsStatCpuParser::new(&fake.path);
        fake.write(line);
        assert!(parser.update(), "{line}");

        assert_eq!(parser.core_times().len(), 1, "{line}");
        let expected: Vec<u64> = (0..10)
            .map(|i| if invalid_index <= i { 0 } else { i as u64 + 1 })
            .collect();
        assert_eq!(values(&parser.core_times()[0]).to_vec(), expected, "{line}");
    }
}

#[test]
fn single_core_ignores_counter_decrease() {
    // (line, index of the counter that decreases, or 10 when none does)
    let test_cases = [
        ("cpu0 106 116 126 136 146 156 166 176 186 196", 10),
        ("cpu0 104 116 126 136 146 156 166 176 186 196", 0),
        ("cpu0 106 114 126 136 146 156 166 176 186 196", 1),
        ("cpu0 106 116 124 136 146 156 166 176 186 196", 2),
        ("cpu0 106 116 126 134 146 156 166 176 186 196", 3),
        ("cpu0 106 116 126 136 144 156 166 176 186 196", 4),
        ("cpu0 106 116 126 136 146 154 166 176 186 196", 5),
        ("cpu0 106 116 126 136 146 156 164 176 186 196", 6),
        ("cpu0 106 116 126 136 146 156 166 174 186 196", 7),
        ("cpu0 106 116 126 136 146 156 166 176 184 196", 8),
        ("cpu0 106 116 126 136 146 156 166 176 186 194", 9),
    ];
    for (line, decreasing_index) in test_cases {
        let fake = FakeStatFile::new();
        let mut parser = ProcfsStatCpuParser::new(&fake.path);
        fake.write("cpu0 105 115 125 135 145 155 165 175 185 195");
        assert!(parser.update());
        assert_eq!(parser.core_times().len(), 1, "{line}");
        fake.write(line);
        assert!(parser.update(), "{line}");

        assert_eq!(parser.core_times().len(), 1, "{line}");
        let expected: Vec<u64> = (0..10)
            .map(|i| {
                let previous = 105 + 10 * i as u64;
                if decreasing_index == i {
                    previous
                } else {
                    previous + 1
                }
            })
            .collect();
        assert_eq!(values(&parser.core_times()[0]).to_vec(), expected, "{line}");
    }
}

#[test]
fn missing_cores() {
    let fake = FakeStatFile::new();
    let mut parser = ProcfsStatCpuParser::new(&fake.path);
    fake.write("cpu5 1 2 3 4 5 6 7 8 9 1");
    assert!(parser.update());
    assert_eq!(parser.core_times().len(), 6);
    assert_eq!(
        values(&parser.core_times()[5]),
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 1]
    );
    for core in &parser.core_times()[..5] {
        assert_eq!(values(core), ZERO);
    }
}

#[test]
fn multiple_cores() {
    let fake = FakeStatFile::new();
    let mut parser = ProcfsStatCpuParser::new(&fake.path);
    fake.write(
        "
cpu 100 101 102 103 104 105 106 107 108 109
cpu2 30 31 32 33 34 35 36 37 38 39
cpu3 40 41 42 43 44 45 46 47 48 49
cpu0 10 11 12 13 14 15 16 17 18 19
cpu5 60 61 62 63 64 65 66 67 68 69
cpu1 20 21 22 23 24 25 26 27 28 29
cpu4 50 51 52 53 54 55 56 57 58 59
intr 200 201 202 203 204 205 206 207 208 209 210 211 212 213 214 215 216 217
ctxt 23456789012
btime 1234567890
processes 6789012
procs_running 700
procs_blocked 600
softirq 900 901 902 903 904 905 906 907 908 909 910
",
    );
    assert!(parser.update());
    assert_eq!(parser.core_times().len(), 6);
    for i in 0..6u64 {
        let base = i * 10 + 10;
        let expected = [
            base,
            base + 1,
            base + 2,
            base + 3,
            base + 4,
            base + 5,
            base + 6,
            base + 7,
            base + 8,
            base + 9,
        ];
        assert_eq!(values(&parser.core_times()[i as usize]), expected);
    }
}
