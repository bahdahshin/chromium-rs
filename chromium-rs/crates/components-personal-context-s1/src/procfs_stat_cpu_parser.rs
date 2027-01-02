// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/system_cpu/procfs_stat_cpu_parser.{h,cc}`.

use std::path::{Path, PathBuf};

use components_offline_pages_s1::core_times::CoreTimes;

/// The "production" path of `/proc/stat`, as `ProcfsStatCpuParser::kProcfsStatPath`.
pub const PROCFS_STAT_PATH: &str = "/proc/stat";

/// Parses CPU time usage stats from procfs (`/proc/stat`).
///
/// The C++ class checks that it is used on one sequence. In Rust, `update`
/// takes `&mut self`, so the borrow checker gives the same guarantee.
#[derive(Debug)]
pub struct ProcfsStatCpuParser {
    stat_path: PathBuf,
    core_times: Vec<CoreTimes>,
}

impl ProcfsStatCpuParser {
    /// `stat_path` is exposed for testing. Production instances should be
    /// constructed with `PROCFS_STAT_PATH`.
    pub fn new(stat_path: impl Into<PathBuf>) -> Self {
        // The C++ reserves `NumberOfProcessors()` entries. That count is not
        // needed for the behaviour, so no reservation is made here.
        ProcfsStatCpuParser {
            stat_path: stat_path.into(),
            core_times: Vec::new(),
        }
    }

    /// Returns the times of each core, indexed by core id.
    pub fn core_times(&self) -> &[CoreTimes] {
        &self.core_times
    }

    /// Reads `/proc/stat` and updates the vector returned by `core_times()`.
    ///
    /// Returns false if the file cannot be read. Invalid data is ignored.
    ///
    /// Cores without entries in `/proc/stat` remain unchanged. Counters that
    /// decrease below the last parsed value are ignored.
    pub fn update(&mut self) -> bool {
        let Ok(stat_bytes) = std::fs::read(&self.stat_path) else {
            return false;
        };
        for stat_line in stat_bytes.split(|&b| b == b'\n') {
            let Some(core_id) = core_id_from_line(stat_line) else {
                continue;
            };
            let Ok(needed) = usize::try_from(core_id).map(|id| id + 1) else {
                continue;
            };
            if needed > self.core_times.len() {
                // The core id comes from the kernel's file. Allocation failure
                // is reported as a failed update instead of aborting.
                if self
                    .core_times
                    .try_reserve_exact(needed - self.core_times.len())
                    .is_err()
                {
                    return false;
                }
                self.core_times.resize(needed, CoreTimes::default());
            }
            let Some(core_times) = self.core_times.get_mut(core_id as usize) else {
                continue;
            };
            update_core(stat_line, core_times);
        }
        true
    }

    /// Creates a parser for the production `/proc/stat` path.
    pub fn for_production() -> Self {
        Self::new(Path::new(PROCFS_STAT_PATH))
    }
}

/// Returns the core id of a line such as `cpu3 ...`, or `None` if the line
/// does not include a CPU. This is `CoreIdFromLine` of the C++ code.
fn core_id_from_line(stat_line: &[u8]) -> Option<i32> {
    // The first token of valid lines is cpu<number>. The token is at least 4
    // characters ("cpu" plus one digit).
    let space_index = stat_line.iter().position(|&b| b == b' ')?;
    if space_index < 4 {
        return None;
    }
    if stat_line[0] != b'c' || stat_line[1] != b'p' || stat_line[2] != b'u' {
        return None;
    }
    let core_id_bytes = &stat_line[3..space_index];
    let core_id_string = std::str::from_utf8(core_id_bytes).ok()?;
    // Like base::StringToInt, this accepts a leading '+' and rejects
    // whitespace and values out of range.
    let core_id: i32 = core_id_string.parse().ok()?;
    if core_id < 0 {
        return None;
    }
    Some(core_id)
}

/// Parses the numbers of one per-core line into `core_times`. This is
/// `UpdateCore` of the C++ code.
fn update_core(core_line: &[u8], core_times: &mut CoreTimes) {
    let tokens: Vec<&[u8]> = core_line.split(|&b| b == b' ').collect();
    // Accept lines with more than 10 numbers, so the code keeps working if
    // /proc/stat is extended with new per-core metrics.
    //
    // The first token on the line is the "cpuN" core ID. One core ID plus 10
    // numbers equals 11 tokens.
    if tokens.len() < 11 {
        return;
    }
    let mut parsed_numbers = [0u64; 10];
    for (i, parsed) in parsed_numbers.iter_mut().enumerate() {
        let Some(token) = tokens.get(i + 1) else {
            break;
        };
        // Like base::StringToUint64, this accepts a leading '+' and rejects a
        // '-' sign, whitespace and values out of range. On failure the rest of
        // the numbers keep the value 0, as in the C++ code.
        let Some(number) = std::str::from_utf8(token)
            .ok()
            .and_then(|text| text.parse::<u64>().ok())
        else {
            break;
        };
        *parsed = number;
    }
    core_times.set_user(parsed_numbers[0]);
    core_times.set_nice(parsed_numbers[1]);
    core_times.set_system(parsed_numbers[2]);
    core_times.set_idle(parsed_numbers[3]);
    core_times.set_iowait(parsed_numbers[4]);
    core_times.set_irq(parsed_numbers[5]);
    core_times.set_softirq(parsed_numbers[6]);
    core_times.set_steal(parsed_numbers[7]);
    core_times.set_guest(parsed_numbers[8]);
    core_times.set_guest_nice(parsed_numbers[9]);
}
