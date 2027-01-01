// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Memory statistics for the heads-up display, from `ash/hud_display/memory_status.h`
//! and `memory_status.cc`.
//!
//! The C++ reads `/proc`, `/sys/fs/cgroup` and the system memory counters
//! directly. Here every such read is a call on a [`MemoryStatusSource`] that
//! the caller supplies. The logic that adds up the memory of each group of
//! processes is ported as it is in the C++.

use std::collections::BTreeSet;

/// The result of `base::GetSystemMemoryInfo`: the total and free memory, in
/// bytes. A failed read gives zeros, as the C++ does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemMemoryInfo {
    pub total_bytes: i64,
    pub free_bytes: i64,
}

/// The operating system calls that [`MemoryStatus`] makes.
pub trait MemoryStatusSource {
    /// The ids of all processes, as `base::ProcessIterator` lists them.
    fn process_ids(&self) -> Vec<i32>;

    /// The id of this process, which `base::Process::is_current` compares with.
    fn current_process_id(&self) -> i32;

    /// Reads a whole file, as `base::ReadFileToString` does. `None` when the
    /// read fails. The C++ then uses an empty string.
    fn read_file(&self, path: &str) -> Option<Vec<u8>>;

    /// The page size in bytes, as `getpagesize()` returns it.
    fn page_size(&self) -> i64;

    /// The result of `base::GetSystemMemoryInfo`, with zeros where it fails.
    fn system_memory_info(&self) -> SystemMemoryInfo;

    /// The result of `base::GetGraphicsMemoryInfo`: the `gpu_memory_size` it
    /// reports, or `None` when it fails.
    fn graphics_memory_size(&self) -> Option<i64>;
}

/// The memory statistics of the browser, the GPU process, the renderers and
/// the ARC container.
#[derive(Debug)]
pub struct MemoryStatus {
    total_ram_size: i64,
    total_free: i64,
    browser_rss: i64,
    browser_rss_shared: i64,
    gpu_kernel: i64,
    renderers: ProcessMemoryCountersByFlag,
    gpu: ProcessMemoryCountersByFlag,
    arc: ProcessMemoryCountersByCgroup,
}

impl MemoryStatus {
    /// Reads the statistics once. The C++ does this in its constructor and does
    /// not update them afterwards.
    pub fn new(source: &dyn MemoryStatusSource) -> Self {
        let mut status = Self {
            total_ram_size: 0,
            total_free: 0,
            browser_rss: 0,
            browser_rss_shared: 0,
            gpu_kernel: 0,
            renderers: ProcessMemoryCountersByFlag::new("--type=renderer"),
            gpu: ProcessMemoryCountersByFlag::new("--type=gpu-process"),
            arc: ProcessMemoryCountersByCgroup::new(source, "session_manager_containers/android"),
        };
        status.update_per_process_stat(source);
        status.update_meminfo(source);
        status
    }

    pub fn total_ram_size(&self) -> i64 {
        self.total_ram_size
    }

    pub fn total_free(&self) -> i64 {
        self.total_free
    }

    pub fn gpu_kernel(&self) -> i64 {
        self.gpu_kernel
    }

    pub fn browser_rss(&self) -> i64 {
        self.browser_rss
    }

    pub fn browser_rss_shared(&self) -> i64 {
        self.browser_rss_shared
    }

    pub fn arc_rss(&self) -> i64 {
        self.arc.rss()
    }

    pub fn arc_rss_shared(&self) -> i64 {
        self.arc.rss_shared()
    }

    pub fn gpu_rss(&self) -> i64 {
        self.gpu.rss()
    }

    pub fn gpu_rss_shared(&self) -> i64 {
        self.gpu.rss_shared()
    }

    pub fn renderers_rss(&self) -> i64 {
        self.renderers.rss()
    }

    pub fn renderers_rss_shared(&self) -> i64 {
        self.renderers.rss_shared()
    }

    fn update_per_process_stat(&mut self, source: &dyn MemoryStatusSource) {
        let current = source.current_process_id();
        for pid in source.process_ids() {
            if pid == current {
                self.browser_rss = get_proc_vm_rss(source, pid);
                self.browser_rss_shared = get_proc_vm_shared(source, pid);
                continue;
            }
            let cmdline = get_proc_cmdline(source, pid);
            if self.gpu.try_read(source, pid, &cmdline)
                || self.renderers.try_read(source, pid, &cmdline)
            {
                continue;
            }
            self.arc.try_read(source, pid);
        }
    }

    fn update_meminfo(&mut self, source: &dyn MemoryStatusSource) {
        let meminfo = source.system_memory_info();
        self.total_ram_size = meminfo.total_bytes;
        self.total_free = meminfo.free_bytes;
        self.gpu_kernel = source.graphics_memory_size().unwrap_or(0);
    }
}

/// Totals for the processes whose command line contains a flag.
#[derive(Debug)]
struct ProcessMemoryCountersByFlag {
    /// The flag as the C++ stores it. A `const char*` ends at its first NUL.
    flag: Vec<u8>,
    rss: i64,
    rss_shared: i64,
}

impl ProcessMemoryCountersByFlag {
    fn new(cmd_line_flag: &str) -> Self {
        Self {
            flag: cmd_line_flag.as_bytes().to_vec(),
            rss: 0,
            rss_shared: 0,
        }
    }

    /// Returns true if `pid` belongs to the class matched by this object.
    fn try_read(&mut self, source: &dyn MemoryStatusSource, pid: i32, cmdline: &[u8]) -> bool {
        if !contains_subslice(cmdline, &self.flag) {
            return false;
        }
        self.rss = self.rss.wrapping_add(get_proc_vm_rss(source, pid));
        self.rss_shared = self
            .rss_shared
            .wrapping_add(get_proc_vm_shared(source, pid));
        true
    }

    fn rss(&self) -> i64 {
        self.rss
    }

    fn rss_shared(&self) -> i64 {
        self.rss_shared
    }
}

/// Totals for the processes in one cgroup.
#[derive(Debug)]
struct ProcessMemoryCountersByCgroup {
    pids: BTreeSet<i32>,
    rss: i64,
    rss_shared: i64,
}

impl ProcessMemoryCountersByCgroup {
    /// Reads the member list of the cgroup. A failed read gives no members.
    fn new(source: &dyn MemoryStatusSource, expected_cgroup: &str) -> Self {
        let path = format!("/sys/fs/cgroup/cpu/{expected_cgroup}/cgroup.procs");
        let mut pids = BTreeSet::new();
        let pids_list_str = read_proc_file(source, &path);
        for piece in split_trimmed(&pids_list_str, b"\n") {
            let (pid, valid) = string_to_int64(piece);
            if valid {
                // The C++ stores the `int64_t` in a `base::ProcessId`, which is
                // `pid_t`. The value is cut to 32 bits in the same way.
                pids.insert(pid as i32);
            }
        }
        Self {
            pids,
            rss: 0,
            rss_shared: 0,
        }
    }

    /// Returns true if `pid` belongs to the class matched by this object.
    fn try_read(&mut self, source: &dyn MemoryStatusSource, pid: i32) -> bool {
        if !self.pids.contains(&pid) {
            return false;
        }
        self.rss = self.rss.wrapping_add(get_proc_vm_rss(source, pid));
        self.rss_shared = self
            .rss_shared
            .wrapping_add(get_proc_vm_shared(source, pid));
        true
    }

    fn rss(&self) -> i64 {
        self.rss
    }

    fn rss_shared(&self) -> i64 {
        self.rss_shared
    }
}

/// The fields of `/proc/<pid>/statm` that are read. The fields are, in order:
/// size, resident, shared, text, lib, data and dt.
const VM_RSS_FIELD: usize = 1;
const VM_SHARED_FIELD: usize = 2;

/// The folder of a process in `/proc`, which the C++ `GetProcPidDir` builds.
fn get_proc_pid_dir(pid: i32) -> String {
    format!("/proc/{pid}")
}

/// `/proc/<pid>/cmdline` as the C++ `GetProcCmdline` reads it. The NUL bytes that
/// separate the arguments are kept.
fn get_proc_cmdline(source: &dyn MemoryStatusSource, pid: i32) -> Vec<u8> {
    read_proc_file(source, &format!("{}/cmdline", get_proc_pid_dir(pid)))
}

fn get_proc_vm_rss(source: &dyn MemoryStatusSource, pid: i32) -> i64 {
    get_statm_field_bytes(source, pid, VM_RSS_FIELD)
}

fn get_proc_vm_shared(source: &dyn MemoryStatusSource, pid: i32) -> i64 {
    get_statm_field_bytes(source, pid, VM_SHARED_FIELD)
}

/// The field at `index` of `/proc/<pid>/statm`, in pages, converted to bytes.
/// A missing field gives 0. A field that does not parse gives the value read
/// before the bad character, as `base::StringToInt64` leaves it, and the C++ uses
/// that value too.
fn get_statm_field_bytes(source: &dyn MemoryStatusSource, pid: i32, index: usize) -> i64 {
    let statm = read_proc_file(source, &format!("{}/statm", get_proc_pid_dir(pid)));
    let parts = split_trimmed(&statm, b" \n");
    let Some(field) = parts.get(index) else {
        return 0;
    };
    let (pages, _valid) = string_to_int64(field);
    pages.wrapping_mul(source.page_size())
}

/// `ReadProcFile` of the C++: the contents, or nothing when the read fails.
fn read_proc_file(source: &dyn MemoryStatusSource, path: &str) -> Vec<u8> {
    source.read_file(path).unwrap_or_default()
}

/// The pieces of `input` that are split at any byte of `separators`, with the
/// whitespace trimmed from each piece. Pieces that are empty after trimming are
/// dropped, as `base::SplitStringPiece` does with `TRIM_WHITESPACE` and
/// `SPLIT_WANT_NONEMPTY`.
fn split_trimmed<'a>(input: &'a [u8], separators: &[u8]) -> Vec<&'a [u8]> {
    input
        .split(|byte| separators.contains(byte))
        .map(trim_whitespace)
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// Trims the six ASCII whitespace characters that `base::TRIM_WHITESPACE` trims
/// from a narrow string: space, tab, newline, vertical tab, form feed and
/// carriage return.
fn trim_whitespace(bytes: &[u8]) -> &[u8] {
    let is_space = |byte: &u8| matches!(*byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r');
    let start = bytes
        .iter()
        .position(|b| !is_space(b))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |i| i + 1);
    bytes.get(start..end).unwrap_or_default()
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// `base::StringToInt64`: returns the value and whether the whole input was a
/// valid number. Like the C++, it returns the value read so far when a character
/// is not a digit, and the largest or smallest value of the type on overflow.
/// Leading whitespace makes the result invalid, but the value is still read. A
/// leading `+` or `-` is accepted.
fn string_to_int64(input: &[u8]) -> (i64, bool) {
    let is_space = |byte: u8| matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r');
    let leading = input.iter().take_while(|&&b| is_space(b)).count();
    let has_leading_whitespace = leading > 0;
    let rest = input.get(leading..).unwrap_or_default();
    let (value, valid) = match rest.first() {
        Some(b'-') => parse_digits(rest.get(1..).unwrap_or_default(), false),
        Some(b'+') => parse_digits(rest.get(1..).unwrap_or_default(), true),
        _ => parse_digits(rest, true),
    };
    (value, valid && !has_leading_whitespace)
}

/// Parses decimal digits with the bounds checks of the C++ `StringToNumberParser`.
fn parse_digits(digits: &[u8], positive: bool) -> (i64, bool) {
    if digits.is_empty() {
        return (0, false);
    }
    let mut value: i64 = 0;
    for (index, &byte) in digits.iter().enumerate() {
        if !byte.is_ascii_digit() {
            return (value, false);
        }
        let digit = i64::from(byte - b'0');
        if index != 0 {
            if positive {
                if value > i64::MAX / 10 || (value == i64::MAX / 10 && digit > i64::MAX % 10) {
                    return (i64::MAX, false);
                }
            } else if value < i64::MIN / 10 || (value == i64::MIN / 10 && digit > -(i64::MIN % 10))
            {
                return (i64::MIN, false);
            }
            value *= 10;
        }
        value = if positive {
            value + digit
        } else {
            value - digit
        };
    }
    (value, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A source with fixed processes and files. It records the paths read.
    #[derive(Default)]
    struct FakeSource {
        current: i32,
        pids: Vec<i32>,
        files: HashMap<String, Vec<u8>>,
        page_size: i64,
        meminfo: SystemMemoryInfo,
        graphics: Option<i64>,
        reads: RefCell<Vec<String>>,
    }

    impl FakeSource {
        fn new() -> Self {
            Self {
                page_size: 4096,
                ..Self::default()
            }
        }

        fn with_file(mut self, path: &str, contents: &[u8]) -> Self {
            self.files.insert(path.to_string(), contents.to_vec());
            self
        }
    }

    impl MemoryStatusSource for FakeSource {
        fn process_ids(&self) -> Vec<i32> {
            self.pids.clone()
        }

        fn current_process_id(&self) -> i32 {
            self.current
        }

        fn read_file(&self, path: &str) -> Option<Vec<u8>> {
            self.reads.borrow_mut().push(path.to_string());
            self.files.get(path).cloned()
        }

        fn page_size(&self) -> i64 {
            self.page_size
        }

        fn system_memory_info(&self) -> SystemMemoryInfo {
            self.meminfo
        }

        fn graphics_memory_size(&self) -> Option<i64> {
            self.graphics
        }
    }

    const CGROUP: &str = "/sys/fs/cgroup/cpu/session_manager_containers/android/cgroup.procs";

    #[test]
    fn string_to_int64_matches_the_cpp_parser() {
        assert_eq!(string_to_int64(b"123"), (123, true));
        assert_eq!(string_to_int64(b"+5"), (5, true));
        assert_eq!(string_to_int64(b"-5"), (-5, true));
        assert_eq!(string_to_int64(b"0"), (0, true));
        assert_eq!(string_to_int64(b""), (0, false));
        assert_eq!(string_to_int64(b"-"), (0, false));
        assert_eq!(string_to_int64(b"+"), (0, false));
        // A bad character keeps the value read before it.
        assert_eq!(string_to_int64(b"12x"), (12, false));
        assert_eq!(string_to_int64(b"1 2"), (1, false));
        // Leading whitespace makes the input invalid, but the value is read.
        assert_eq!(string_to_int64(b" 5"), (5, false));
        assert_eq!(string_to_int64(b"-\t5"), (0, false));
        // Overflow gives the bounds of the type.
        assert_eq!(string_to_int64(b"9223372036854775807"), (i64::MAX, true));
        assert_eq!(string_to_int64(b"9223372036854775808"), (i64::MAX, false));
        assert_eq!(string_to_int64(b"-9223372036854775808"), (i64::MIN, true));
        assert_eq!(string_to_int64(b"-9223372036854775809"), (i64::MIN, false));
        assert_eq!(
            string_to_int64(b"99999999999999999999999"),
            (i64::MAX, false)
        );
    }

    #[test]
    fn statm_fields_are_read_in_pages() {
        let source = FakeSource::new().with_file("/proc/10/statm", b"100 10 4 0 0 0 0\n");
        assert_eq!(get_proc_vm_rss(&source, 10), 10 * 4096);
        assert_eq!(get_proc_vm_shared(&source, 10), 4 * 4096);
    }

    #[test]
    fn missing_or_short_statm_gives_zero() {
        let source = FakeSource::new()
            .with_file("/proc/11/statm", b"100")
            .with_file("/proc/12/statm", b"100 7");
        assert_eq!(get_proc_vm_rss(&source, 11), 0);
        assert_eq!(get_proc_vm_shared(&source, 11), 0);
        assert_eq!(get_proc_vm_rss(&source, 12), 7 * 4096);
        assert_eq!(get_proc_vm_shared(&source, 12), 0);
        assert_eq!(get_proc_vm_rss(&source, 13), 0);
    }

    #[test]
    fn a_bad_statm_field_uses_the_value_read_before_it() {
        let source = FakeSource::new().with_file("/proc/14/statm", b"100 12x 4");
        assert_eq!(get_proc_vm_rss(&source, 14), 12 * 4096);
    }

    #[test]
    fn statm_is_split_on_spaces_and_newlines_only() {
        // Runs of separators count once, and an empty field is skipped.
        let source = FakeSource::new().with_file("/proc/15/statm", b"  100   20 \n 6 \n");
        assert_eq!(get_proc_vm_rss(&source, 15), 20 * 4096);
        assert_eq!(get_proc_vm_shared(&source, 15), 6 * 4096);
    }

    #[test]
    fn groups_are_totalled_and_each_process_counts_once() {
        let source = FakeSource {
            current: 1,
            pids: vec![1, 2, 3, 4, 5, 6],
            ..FakeSource::new()
        }
        .with_file("/proc/1/statm", b"100 10 4 0 0 0 0")
        .with_file("/proc/1/cmdline", b"chrome\0--type=browser\0")
        .with_file("/proc/2/statm", b"100 10 1 0 0 0 0")
        .with_file("/proc/2/cmdline", b"chrome\0--type=renderer\0")
        .with_file("/proc/3/statm", b"100 20 6 0 0 0 0")
        .with_file("/proc/3/cmdline", b"chrome\0--type=gpu-process\0")
        .with_file("/proc/4/statm", b"1 7 2 0 0 0 0")
        .with_file("/proc/4/cmdline", b"android\0")
        .with_file("/proc/5/statm", b"1 8 3 0 0 0 0")
        .with_file("/proc/5/cmdline", b"android\0")
        .with_file("/proc/6/statm", b"1 100 100 0 0 0 0")
        .with_file("/proc/6/cmdline", b"other\0")
        // Pid 2 is a renderer and also in the cgroup. It counts only as a renderer.
        .with_file(CGROUP, b"2\n4\n5\n\n x \n");

        let status = MemoryStatus::new(&source);

        assert_eq!(status.browser_rss(), 10 * 4096);
        assert_eq!(status.browser_rss_shared(), 4 * 4096);
        assert_eq!(status.renderers_rss(), 10 * 4096);
        assert_eq!(status.renderers_rss_shared(), 4096);
        assert_eq!(status.gpu_rss(), 20 * 4096);
        assert_eq!(status.gpu_rss_shared(), 6 * 4096);
        assert_eq!(status.arc_rss(), (7 + 8) * 4096);
        assert_eq!(status.arc_rss_shared(), (2 + 3) * 4096);
    }

    #[test]
    fn cgroup_members_that_do_not_parse_are_skipped() {
        let source = FakeSource {
            current: 1,
            pids: vec![2, 3],
            ..FakeSource::new()
        }
        .with_file("/proc/2/statm", b"1 5 1")
        .with_file("/proc/2/cmdline", b"bash")
        .with_file("/proc/3/statm", b"1 5 1")
        .with_file("/proc/3/cmdline", b"bash")
        .with_file(CGROUP, b"x\n3 \n");
        let status = MemoryStatus::new(&source);
        assert_eq!(status.arc_rss(), 5 * 4096);
    }

    #[test]
    fn missing_cgroup_file_gives_no_arc_members() {
        let source = FakeSource {
            current: 1,
            pids: vec![2],
            ..FakeSource::new()
        }
        .with_file("/proc/2/statm", b"1 5 1")
        .with_file("/proc/2/cmdline", b"android");
        let status = MemoryStatus::new(&source);
        assert_eq!(status.arc_rss(), 0);
        assert_eq!(status.arc_rss_shared(), 0);
        assert!(source.reads.borrow().iter().any(|path| path == CGROUP));
    }

    #[test]
    fn flag_match_uses_the_bytes_of_the_command_line() {
        // The flag has no NUL in it, so it matches the argument before the NUL.
        let mut counters = ProcessMemoryCountersByFlag::new("--type=renderer");
        let source = FakeSource::new().with_file("/proc/7/statm", b"1 3 1");
        assert!(counters.try_read(&source, 7, b"chrome\0--type=renderer\0"));
        assert!(!counters.try_read(&source, 7, b"chrome\0--type=gpu"));
        assert_eq!(counters.rss(), 3 * 4096);
    }

    #[test]
    fn meminfo_and_graphics_memory_are_copied() {
        let source = FakeSource {
            current: 1,
            meminfo: SystemMemoryInfo {
                total_bytes: 8 << 30,
                free_bytes: 1 << 30,
            },
            graphics: Some(256 << 20),
            ..FakeSource::new()
        };
        let status = MemoryStatus::new(&source);
        assert_eq!(status.total_ram_size(), 8 << 30);
        assert_eq!(status.total_free(), 1 << 30);
        assert_eq!(status.gpu_kernel(), 256 << 20);
    }

    #[test]
    fn failed_graphics_query_gives_zero() {
        let source = FakeSource {
            current: 1,
            graphics: None,
            ..FakeSource::new()
        };
        let status = MemoryStatus::new(&source);
        assert_eq!(status.gpu_kernel(), 0);
        assert_eq!(status.total_ram_size(), 0);
        assert_eq!(status.total_free(), 0);
    }

    #[test]
    fn the_current_process_is_not_counted_as_an_arc_member() {
        let source = FakeSource {
            current: 9,
            pids: vec![9],
            ..FakeSource::new()
        }
        .with_file("/proc/9/statm", b"1 5 1")
        .with_file("/proc/9/cmdline", b"chrome")
        .with_file(CGROUP, b"9\n");
        let status = MemoryStatus::new(&source);
        assert_eq!(status.browser_rss(), 5 * 4096);
        assert_eq!(status.arc_rss(), 0);
    }
}
