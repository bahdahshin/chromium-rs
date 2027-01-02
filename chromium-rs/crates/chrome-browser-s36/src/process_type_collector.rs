// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Process and thread types of Chrome, from the output of `ps`. Port of
//! `chrome/browser/metrics/perf/process_type_collector.{h,cc}`.
//!
//! The C++ uses RE2 patterns. Their matching is written out here by hand for
//! the patterns of the file, with RE2's meaning of `\s` (`[\t\n\f\r ]`), `\d`
//! and greedy matching. Here `.` is any byte but `\n`; see `lib.rs`.

use chromium_base::metrics::Histograms;
use chromium_proto::third_party::metrics_proto::execution_context::{Process, Thread};
use std::collections::BTreeMap;

/// Name of the histogram for the success and failure modes of collection.
pub const UMA_HISTOGRAM_NAME: &str = "ChromeOS.CWP.CollectProcessTypes";

/// Executable of Chrome that the `ps` output must contain.
const CHROME_EXE_PATH: &[u8] = b"/opt/google/chrome/chrome";

/// Runs a command and returns its standard output (`base::GetAppOutput`).
/// `None` if the command fails.
pub trait AppOutput {
    fn get_app_output(&self, argv: &[&str]) -> Option<Vec<u8>>;
}

/// `ProcessTypeCollector::CollectionAttemptStatus`: the values are recorded in
/// the histogram and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CollectionAttemptStatus {
    ProcessTypeCmdError = 0,
    ThreadTypeCmdError = 1,
    EmptyProcessType = 2,
    EmptyThreadType = 3,
    ProcessTypeTruncated = 4,
    ThreadTypeTruncated = 5,
    ProcessTypeSuccess = 6,
    ThreadTypeSuccess = 7,
}

impl CollectionAttemptStatus {
    /// The last value, `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ThreadTypeSuccess;

    fn record(self, histograms: &Histograms) {
        histograms.record(UMA_HISTOGRAM_NAME, self as i64);
    }
}

/// Whether `byte` is matched by `\s` in RE2.
fn is_re2_space(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | 0x0c | b'\r' | b' ')
}

/// Index of the first byte at or after `index` that is not `\s`.
fn skip_spaces(text: &[u8], mut index: usize) -> usize {
    while index < text.len() && is_re2_space(text[index]) {
        index += 1;
    }
    index
}

/// `.+\n?` at the start of `text`: the rest after the first line. If the text
/// starts with a newline, `.+` cannot match and nothing is consumed.
fn skip_line(text: &[u8]) -> &[u8] {
    match text.first() {
        None | Some(b'\n') => text,
        Some(_) => match text.iter().position(|&b| b == b'\n') {
            Some(newline) => &text[newline + 1..],
            None => &text[text.len()..],
        },
    }
}

/// `(\d+)` at `index`: the value and the index after the digits. `None` if
/// there is no digit or the value does not fit in `u32`.
fn number_at(text: &[u8], index: usize) -> Option<(u32, usize)> {
    let end = text[index.min(text.len())..]
        .iter()
        .position(|b| !b.is_ascii_digit())
        .map_or(text.len(), |length| index + length);
    if end == index {
        return None;
    }
    let mut value: u32 = 0;
    for &digit in &text[index..end] {
        value = value
            .checked_mul(10)?
            .checked_add(u32::from(digit - b'0'))?;
    }
    Some((value, end))
}

/// `\s+(.+)\n?` at `index`. Returns the rest of the line, which starts after
/// the longest run of spaces that is followed by a byte other than a newline,
/// and the index after the consumed text (including the newline).
fn rest_of_line(text: &[u8], index: usize) -> Option<(&[u8], usize)> {
    let spaces_end = skip_spaces(text, index);
    let count = spaces_end - index;
    for length in (1..=count).rev() {
        let start = index + length;
        if start < text.len() && text[start] != b'\n' {
            let line_end = text[start..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(text.len(), |offset| start + offset);
            let consumed = if line_end < text.len() {
                line_end + 1
            } else {
                line_end
            };
            return Some((&text[start..line_end], consumed));
        }
    }
    None
}

/// `\s*(\d+)\s+(.+)\n?` at the start of `text`: the process ID, the rest of
/// the line, and the index after the consumed text.
fn process_line(text: &[u8]) -> Option<(u32, &[u8], usize)> {
    let (pid, digits_end) = number_at(text, skip_spaces(text, 0))?;
    let (command_line, consumed) = rest_of_line(text, digits_end)?;
    Some((pid, command_line, consumed))
}

/// `\s*(\d+)\s+(\d+)\s+(.+)\n?` at the start of `text`: the process ID, the
/// thread ID, the rest of the line, and the index after the consumed text.
fn thread_line(text: &[u8]) -> Option<(u32, u32, &[u8], usize)> {
    let (pid, pid_end) = number_at(text, skip_spaces(text, 0))?;
    let tid_start = skip_spaces(text, pid_end);
    if tid_start == pid_end {
        return None;
    }
    let (tid, tid_end) = number_at(text, tid_start)?;
    let (comm_cmd, consumed) = rest_of_line(text, tid_end)?;
    Some((pid, tid, comm_cmd, consumed))
}

/// Whether `needle` occurs in `haystack`.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// The value of the last `--type=` in `command_line`, as `.*--type=(\S*)` with
/// `Consume` gives it. Empty if there is no such flag.
fn type_flag(command_line: &[u8]) -> &[u8] {
    const FLAG: &[u8] = b"--type=";
    let Some(start) = (0..command_line.len().saturating_sub(FLAG.len() - 1))
        .rev()
        .find(|&i| command_line[i..].starts_with(FLAG))
    else {
        return &[];
    };
    let value_start = start + FLAG.len();
    let value_end = command_line[value_start..]
        .iter()
        .position(|&b| is_re2_space(b))
        .map_or(command_line.len(), |offset| value_start + offset);
    &command_line[value_start..value_end]
}

/// `ProcessTypeCollector`: the static functions of the class.
#[derive(Debug)]
pub struct ProcessTypeCollector;

impl ProcessTypeCollector {
    /// Collects process types by running `ps`. Returns a map of Chrome PIDs to
    /// their process types. Records the status in `histograms`.
    pub fn chrome_process_types(
        runner: &dyn AppOutput,
        histograms: &Histograms,
    ) -> BTreeMap<u32, Process> {
        let Some(output) = runner.get_app_output(&["ps", "-ewwo", "pid,cmd"]) else {
            CollectionAttemptStatus::ProcessTypeCmdError.record(histograms);
            return BTreeMap::new();
        };
        Self::parse_process_types(&output, histograms)
    }

    /// Collects thread types by running `ps`. Returns a map of Chrome TIDs to
    /// their thread types. Records the status in `histograms`.
    pub fn chrome_thread_types(
        runner: &dyn AppOutput,
        histograms: &Histograms,
    ) -> BTreeMap<u32, Thread> {
        let Some(output) = runner.get_app_output(&["ps", "-ewLo", "pid,lwp,comm,cmd"]) else {
            CollectionAttemptStatus::ThreadTypeCmdError.record(histograms);
            return BTreeMap::new();
        };
        Self::parse_thread_types(&output, histograms)
    }

    /// Parses the output of `ps -ewwo pid,cmd`.
    ///
    /// A line that no pattern matches, or a repeated PID, marks the result as
    /// truncated. If a line that no pattern matches starts with a newline, the
    /// parsing stops there (the rest of the input is not read) and the result
    /// counts as truncated.
    pub fn parse_process_types(contents: &[u8], histograms: &Histograms) -> BTreeMap<u32, Process> {
        // Skip header.
        let mut contents = skip_line(contents);
        let mut process_types = BTreeMap::new();
        let mut is_truncated = false;
        while !contents.is_empty() {
            let Some((pid, command_line, consumed)) = process_line(contents) else {
                let rest = skip_line(contents);
                is_truncated = true;
                if rest.len() == contents.len() {
                    break;
                }
                contents = rest;
                continue;
            };
            contents = &contents[consumed..];

            if process_types.contains_key(&pid) {
                is_truncated = true;
                continue;
            }

            let Some(command_line) = command_line.strip_prefix(CHROME_EXE_PATH) else {
                continue;
            };

            let process_type = type_flag(command_line);
            let process = if process_type.is_empty() {
                Process::BROWSER_PROCESS
            } else if process_type == b"renderer" {
                Process::RENDERER_PROCESS
            } else if process_type == b"gpu-process" {
                Process::GPU_PROCESS
            } else if process_type == b"utility" {
                Process::UTILITY_PROCESS
            } else if process_type == b"zygote" {
                Process::ZYGOTE_PROCESS
            } else {
                Process::OTHER_PROCESS
            };
            process_types.insert(pid, process);
        }

        if process_types.is_empty() {
            CollectionAttemptStatus::EmptyProcessType.record(histograms);
        } else if is_truncated {
            CollectionAttemptStatus::ProcessTypeTruncated.record(histograms);
        } else {
            CollectionAttemptStatus::ProcessTypeSuccess.record(histograms);
        }
        process_types
    }

    /// Parses the output of `ps -ewLo pid,lwp,comm,cmd`. The same rules as
    /// `parse_process_types` apply.
    pub fn parse_thread_types(contents: &[u8], histograms: &Histograms) -> BTreeMap<u32, Thread> {
        // Skip header.
        let mut contents = skip_line(contents);
        let mut thread_types = BTreeMap::new();
        let mut is_truncated = false;
        while !contents.is_empty() {
            let Some((pid, tid, comm_cmd, consumed)) = thread_line(contents) else {
                let rest = skip_line(contents);
                is_truncated = true;
                if rest.len() == contents.len() {
                    break;
                }
                contents = rest;
                continue;
            };
            contents = &contents[consumed..];

            if !contains(comm_cmd, CHROME_EXE_PATH) {
                continue;
            }

            if thread_types.contains_key(&tid) {
                is_truncated = true;
                continue;
            }

            let thread = thread_of_name(pid, tid, comm_cmd);
            thread_types.insert(tid, thread);
        }

        if thread_types.is_empty() {
            CollectionAttemptStatus::EmptyThreadType.record(histograms);
        } else if is_truncated {
            CollectionAttemptStatus::ThreadTypeTruncated.record(histograms);
        } else {
            CollectionAttemptStatus::ThreadTypeSuccess.record(histograms);
        }
        thread_types
    }
}

/// The thread type of a Chrome thread, from its PID, TID and name and command.
fn thread_of_name(pid: u32, tid: u32, comm_cmd: &[u8]) -> Thread {
    let starts = |prefix: &str| comm_cmd.starts_with(prefix.as_bytes());
    if pid == tid {
        Thread::MAIN_THREAD
    } else if starts("Chrome_IOThread") || starts("Chrome_ChildIOT") {
        Thread::IO_THREAD
    } else if starts("CompositorTileW") {
        Thread::COMPOSITOR_TILE_WORKER_THREAD
    } else if starts("Compositor") || starts("VizCompositorTh") {
        Thread::COMPOSITOR_THREAD
    } else if starts("ThreadPool") {
        Thread::THREAD_POOL_THREAD
    } else if starts("DrmThread") {
        Thread::DRM_THREAD
    } else if starts("GpuMemory") {
        Thread::GPU_MEMORY_THREAD
    } else if starts("MemoryInfra") {
        Thread::MEMORY_INFRA_THREAD
    } else if starts("Media") {
        Thread::MEDIA_THREAD
    } else if starts("DedicatedWorker") {
        Thread::DEDICATED_WORKER_THREAD
    } else if starts("ServiceWorker") {
        Thread::SERVICE_WORKER_THREAD
    } else if starts("WebRTC") {
        Thread::WEBRTC_THREAD
    } else if starts("dav1d-worker") {
        Thread::DAV1D_WORKER_THREAD
    } else if starts("AudioThread") {
        Thread::AUDIO_THREAD
    } else if starts("AudioOutputDevi") {
        Thread::AUDIO_DEVICE_THREAD
    } else if starts("StackSamplingPr") {
        Thread::STACK_SAMPLING_THREAD
    } else if starts("VideoFrameCompo") {
        Thread::VIDEO_FRAME_COMPOSITOR_THREAD
    } else if starts("CodecWorker") {
        Thread::CODEC_WORKER_THREAD
    } else {
        Thread::OTHER_THREAD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PS_PROCESS_OUTPUT: &str = "PID   CMD
    1000 /opt/google/chrome/chrome --type=
    1500 /opt/google/chrome/chrome --type= --some-flag
    2000 /opt/google/chrome/chrome --type=renderer --enable-logging
    3000 /opt/google/chrome/chrome --type=gpu-process
    4000 /opt/google/chrome/chrome --log-level=1 --type=utility
    5000 /opt/google/chrome/chrome --type=zygote
    6000 /opt/google/chrome/chrome --type=ppapi
    7100 /opt/google/chrome/chrome --type=random-type
    7200 /opt/google/chrome/chrome --no_type
  129000 /opt/google/chrome/chrome --ppapi-flash-path=..../libpepflashplayer.so\"
  180000 [kswapd0]";

    fn want_process_types() -> BTreeMap<u32, Process> {
        BTreeMap::from([
            (1000, Process::BROWSER_PROCESS),
            (1500, Process::BROWSER_PROCESS),
            (2000, Process::RENDERER_PROCESS),
            (3000, Process::GPU_PROCESS),
            (4000, Process::UTILITY_PROCESS),
            (5000, Process::ZYGOTE_PROCESS),
            (6000, Process::OTHER_PROCESS),
            (7100, Process::OTHER_PROCESS),
            (7200, Process::BROWSER_PROCESS),
            (129000, Process::BROWSER_PROCESS),
        ])
    }

    const PS_THREAD_OUTPUT: &str = "  PID   LWP   COMMAND     CMD
      1     1 init              /sbin/init
  12000 12000 chrome            /opt/google/chrome/chrome --ppapi-flash-path=...
   3000  1107 irq/5-E:<L0000>   [irq/5-E:<L0000>]
   4000  4726 Chrome_IOThread   /opt/google/chrome/chrome --ppapi-flash-path=...
   7274  7495 AudioOutputDevi   /opt/google/chrome/chrome --type=renderer
  10000 12107 Chrome_ChildIOT   /opt/google/chrome/chrome --type=gpu-process
  11000 12207 VizCompositorTh   /opt/google/chrome/chrome --type=gpu-process
  12103 12112 Compositor/7      /opt/google/chrome/chrome --type=gpu-process
  12304 12699 Compositor        /opt/google/chrome/chrome --type=gpu-process
  13001 13521 GpuMemoryThread   /opt/google/chrome/chrome --type=renderer
  15000 15112 ThreadPoolForeg   /opt/google/chrome/chrome --type=renderer
  16000 16112 CompositorTileW   /opt/google/chrome/chrome --type=renderer
  17001 17021 MemoryInfra       /opt/google/chrome/chrome --type=renderer
  18020 18211 Media             /opt/google/chrome/chrome --type=renderer
  18887 19060 dav1d-worker      /opt/google/chrome/chrome --type=renderer
  19001 19008 DedicatedWorker   /opt/google/chrome/chrome --type=renderer
  19123 19234 ServiceWorker t   /opt/google/chrome/chrome --type=renderer
  19321 19335 WebRTC_Signalin   /opt/google/chrome/chrome --type=renderer
  19321 19336 StackSamplingPr   /opt/google/chrome/chrome --type=renderer
  19321 19337 VideoFrameCompo   /opt/google/chrome/chrome --type=renderer
  19321 19338 CodecWorker       /opt/google/chrome/chrome --type=renderer
  19321 19345 DrmThread         /opt/google/chrome/chrome --type=gpu-process
  19390 19428 AudioThread       /opt/google/chrome/chrome
  12345 12456 OtherThread       /opt/google/chrome/chrome --ppapi-flash-path=...
  13456 13566 Compositor/6      non_chrome_exec --some-flag=foo";

    fn want_thread_types() -> BTreeMap<u32, Thread> {
        BTreeMap::from([
            (12000, Thread::MAIN_THREAD),
            (4726, Thread::IO_THREAD),
            (7495, Thread::AUDIO_DEVICE_THREAD),
            (12107, Thread::IO_THREAD),
            (12207, Thread::COMPOSITOR_THREAD),
            (12112, Thread::COMPOSITOR_THREAD),
            (12699, Thread::COMPOSITOR_THREAD),
            (15112, Thread::THREAD_POOL_THREAD),
            (13521, Thread::GPU_MEMORY_THREAD),
            (16112, Thread::COMPOSITOR_TILE_WORKER_THREAD),
            (17021, Thread::MEMORY_INFRA_THREAD),
            (18211, Thread::MEDIA_THREAD),
            (19008, Thread::DEDICATED_WORKER_THREAD),
            (19060, Thread::DAV1D_WORKER_THREAD),
            (19234, Thread::SERVICE_WORKER_THREAD),
            (19335, Thread::WEBRTC_THREAD),
            (19336, Thread::STACK_SAMPLING_THREAD),
            (19337, Thread::VIDEO_FRAME_COMPOSITOR_THREAD),
            (19338, Thread::CODEC_WORKER_THREAD),
            (19345, Thread::DRM_THREAD),
            (19428, Thread::AUDIO_THREAD),
            (12456, Thread::OTHER_THREAD),
        ])
    }

    fn status_count(histograms: &Histograms, status: CollectionAttemptStatus) -> usize {
        histograms.count(UMA_HISTOGRAM_NAME, status as i64)
    }

    #[test]
    fn valid_process_type_input() {
        let histograms = Histograms::default();
        let got =
            ProcessTypeCollector::parse_process_types(PS_PROCESS_OUTPUT.as_bytes(), &histograms);
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ProcessTypeSuccess)
        );
        assert_eq!(want_process_types(), got);
    }

    #[test]
    fn process_type_input_with_corrupted_line() {
        let input = "PPID   CMD   COMMAND\n  PID /opt/google/chrome/chrome --type=\n  1000 /opt/google/chrome/chrome --type=";
        let histograms = Histograms::default();
        let got = ProcessTypeCollector::parse_process_types(input.as_bytes(), &histograms);
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ProcessTypeTruncated)
        );
        assert_eq!(BTreeMap::from([(1000, Process::BROWSER_PROCESS)]), got);
    }

    #[test]
    fn process_type_input_with_duplicate_pids() {
        let input = "PID   CMD\n  1000 /opt/google/chrome/chrome --type=\n  1000 /opt/google/chrome/chrome --type=";
        let histograms = Histograms::default();
        let got = ProcessTypeCollector::parse_process_types(input.as_bytes(), &histograms);
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ProcessTypeTruncated)
        );
        assert_eq!(BTreeMap::from([(1000, Process::BROWSER_PROCESS)]), got);
    }

    #[test]
    fn process_type_input_with_empty_line() {
        let input = "PPID   CMD   COMMAND\n  1000 /opt/google/chrome/chrome --type=\n  ";
        let histograms = Histograms::default();
        let got = ProcessTypeCollector::parse_process_types(input.as_bytes(), &histograms);
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ProcessTypeTruncated)
        );
        assert_eq!(BTreeMap::from([(1000, Process::BROWSER_PROCESS)]), got);
    }

    #[test]
    fn process_type_input_without_chrome_is_empty() {
        let histograms = Histograms::default();
        let got = ProcessTypeCollector::parse_process_types(b"PID CMD\n 12 /bin/sh\n", &histograms);
        assert!(got.is_empty());
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::EmptyProcessType)
        );
    }

    #[test]
    fn valid_thread_type_input() {
        let histograms = Histograms::default();
        let got =
            ProcessTypeCollector::parse_thread_types(PS_THREAD_OUTPUT.as_bytes(), &histograms);
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ThreadTypeSuccess)
        );
        assert_eq!(want_thread_types(), got);
    }

    #[test]
    fn thread_type_input_with_corrupted_line() {
        let input = "  PID   LWPCMD\n  PID     LWP init\n  4000  4726 Chrome_IOThread /opt/google/chrome/chrome --ppapi-flash=...";
        let histograms = Histograms::default();
        let got = ProcessTypeCollector::parse_thread_types(input.as_bytes(), &histograms);
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ThreadTypeTruncated)
        );
        assert_eq!(BTreeMap::from([(4726, Thread::IO_THREAD)]), got);
    }

    #[test]
    fn thread_type_input_with_duplicate_tids() {
        let input = "  PID   LWP CMD\n  4000 4726 Chrome_IOThread  /opt/google/chrome/chrome --ppapi-flash-path=...\n  4000 4726 VizCompositorTh  /opt/google/chrome/chrome --type=gpu-process";
        let histograms = Histograms::default();
        let got = ProcessTypeCollector::parse_thread_types(input.as_bytes(), &histograms);
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ThreadTypeTruncated)
        );
        assert_eq!(BTreeMap::from([(4726, Thread::IO_THREAD)]), got);
    }

    #[test]
    fn thread_type_input_with_empty_line() {
        let input = "  PID   LWPCMD\n  4000  4726 Chrome_IOThread /opt/google/chrome/chrome --ppapi-flash=...\n  ";
        let histograms = Histograms::default();
        let got = ProcessTypeCollector::parse_thread_types(input.as_bytes(), &histograms);
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ThreadTypeTruncated)
        );
        assert_eq!(BTreeMap::from([(4726, Thread::IO_THREAD)]), got);
    }

    /// Returns the output of each command, or fails.
    struct FakeRunner {
        output: Option<Vec<u8>>,
        argv: std::cell::RefCell<Vec<String>>,
    }

    impl AppOutput for FakeRunner {
        fn get_app_output(&self, argv: &[&str]) -> Option<Vec<u8>> {
            *self.argv.borrow_mut() = argv.iter().map(|s| (*s).to_owned()).collect();
            self.output.clone()
        }
    }

    #[test]
    fn command_failures_are_recorded() {
        let histograms = Histograms::default();
        let failing = FakeRunner {
            output: None,
            argv: Default::default(),
        };
        assert!(ProcessTypeCollector::chrome_process_types(&failing, &histograms).is_empty());
        assert_eq!(
            ["ps", "-ewwo", "pid,cmd"],
            failing
                .argv
                .borrow()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()[..]
        );
        assert!(ProcessTypeCollector::chrome_thread_types(&failing, &histograms).is_empty());
        assert_eq!(
            ["ps", "-ewLo", "pid,lwp,comm,cmd"],
            failing
                .argv
                .borrow()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()[..]
        );
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ProcessTypeCmdError)
        );
        assert_eq!(
            1,
            status_count(&histograms, CollectionAttemptStatus::ThreadTypeCmdError)
        );
    }

    #[test]
    fn collects_through_the_command() {
        let histograms = Histograms::default();
        let runner = FakeRunner {
            output: Some(PS_PROCESS_OUTPUT.as_bytes().to_vec()),
            argv: Default::default(),
        };
        assert_eq!(
            want_process_types(),
            ProcessTypeCollector::chrome_process_types(&runner, &histograms)
        );
    }

    #[test]
    fn non_utf8_command_lines_are_read() {
        let histograms = Histograms::default();
        let mut input =
            b"PID CMD\n  77 /opt/google/chrome/chrome --type=renderer \xff\xfe\n".to_vec();
        input.extend_from_slice(b"  78 /opt/google/chrome/chrome --type=zygote\n");
        let got = ProcessTypeCollector::parse_process_types(&input, &histograms);
        assert_eq!(
            BTreeMap::from([
                (77, Process::RENDERER_PROCESS),
                (78, Process::ZYGOTE_PROCESS),
            ]),
            got
        );
    }

    #[test]
    fn type_flag_takes_the_last_flag() {
        assert_eq!(
            b"gpu-process",
            type_flag(b" --type=renderer --type=gpu-process")
        );
        assert_eq!(b"", type_flag(b" --type= --x"));
        assert_eq!(b"", type_flag(b" --no_type"));
    }
}
