// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The CPU counters of `/proc/stat`, from `ash/hud_display/cpu_stats.h` and
//! `cpu_stats.cc`.

use std::path::Path;

use chromium_base::strings::string_to_int;

/// The ASCII whitespace that `base::kWhitespaceASCII` holds.
const WHITESPACE_ASCII: &[u8] = b" \x0c\n\r\t\x0b";

/// All CPU entries from `/proc/stat`. The values are the raw counters, in units
/// of USER_HZ. Only the relative values are used, so their absolute values are
/// not important.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuStats {
    /// Time spent in user mode.
    pub user: u64,
    /// Time spent in user mode with low priority (nice).
    pub nice: u64,
    /// Time spent in system mode.
    pub system: u64,
    /// Time spent in the idle task. Follows `/proc/uptime`.
    pub idle: u64,
    /// Time waiting for I/O to complete. Not reliable.
    pub iowait: u64,
    /// Time servicing interrupts.
    pub irq: u64,
    /// Time servicing softirqs.
    pub softirq: u64,
    /// Stolen time: the time spent in other operating systems when running in
    /// a virtualized environment.
    pub steal: u64,
    /// Time spent running a virtual CPU for guest operating systems.
    pub guest: u64,
    /// Time spent running a niced guest.
    pub guest_nice: u64,
}

/// `internal::ReadProcStatCPU`: reads and parses the aggregate CPU line of the
/// stat file at `path`. A file that cannot be read is empty, as in C++, and
/// then the parse fails.
///
/// # Panics
///
/// Panics when the content does not start with a `cpu ` line with ten numbers,
/// as the C++ `CHECK`s and `NOTREACHED` do.
pub fn read_proc_stat_cpu(path: &Path) -> CpuStats {
    parse_proc_stat_cpu(&read_proc_file(path))
}

/// `ReadProcFile`: the bytes of the file, or none when it cannot be read.
fn read_proc_file(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}

/// `GetProcStatCPU`: parses the current `/proc/stat`. It reads the file, so it
/// must run where blocking I/O is allowed.
///
/// # Panics
///
/// See [`read_proc_stat_cpu`].
pub fn get_proc_stat_cpu() -> CpuStats {
    read_proc_stat_cpu(Path::new("/proc/stat"))
}

/// Parses the first line of `stat`, which must start with `cpu `. Fields are
/// ASCII-whitespace separated, as in the kernel's `fs/proc/stat.c`.
fn parse_proc_stat_cpu(stat: &[u8]) -> CpuStats {
    // First string should be total Cpu statistics.
    assert!(
        stat.starts_with(b"cpu "),
        "the stat file must start with a cpu line"
    );
    let Some(newline_pos) = stat.iter().position(|&byte| byte == b'\n') else {
        unreachable!("the cpu line must end with a newline");
    };

    // Parse first line only.
    let first_line = &stat[..newline_pos];
    let mut tokens = first_line
        .split(|byte| WHITESPACE_ASCII.contains(byte))
        .filter(|token| !token.is_empty());

    let label = tokens.next();
    assert_eq!(label, Some(&b"cpu"[..]), "the first token must be cpu");

    let mut next_field = || -> u64 {
        let token = tokens.next().expect("the cpu line has ten numbers");
        let text = std::str::from_utf8(token).ok();
        text.and_then(string_to_int::<u64>)
            .expect("each cpu field is an unsigned number")
    };
    CpuStats {
        user: next_field(),
        nice: next_field(),
        system: next_field(),
        idle: next_field(),
        iowait: next_field(),
        irq: next_field(),
        softirq: next_field(),
        steal: next_field(),
        guest: next_field(),
        guest_nice: next_field(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    /// A temporary directory, removed when dropped.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> TempDir {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos());
            let unique = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "ash-public-s4-cpu-stats-{}-{nanos}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create the temporary directory");
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_and_parses_aggregate_cpu_line() {
        let temp_dir = TempDir::new();
        let proc_stat_path = temp_dir.0.join("stat");
        let proc_stat = "cpu  101\t102 103 104 105 106 107 108 109 110\n\
                         cpu0 201 202 203 204 205 206 207 208 209 210\n";
        std::fs::write(&proc_stat_path, proc_stat).expect("write the stat file");

        let stats = read_proc_stat_cpu(&proc_stat_path);
        assert_eq!(stats.user, 101);
        assert_eq!(stats.nice, 102);
        assert_eq!(stats.system, 103);
        assert_eq!(stats.idle, 104);
        assert_eq!(stats.iowait, 105);
        assert_eq!(stats.irq, 106);
        assert_eq!(stats.softirq, 107);
        assert_eq!(stats.steal, 108);
        assert_eq!(stats.guest, 109);
        assert_eq!(stats.guest_nice, 110);
    }

    #[test]
    #[should_panic]
    fn missing_file_is_a_parse_failure() {
        let temp_dir = TempDir::new();
        let _ = read_proc_stat_cpu(&temp_dir.0.join("absent"));
    }

    #[test]
    #[should_panic]
    fn a_field_that_is_not_a_number_panics() {
        let _ = parse_proc_stat_cpu(b"cpu 1 2 3 4 5 6 7 8 x\n");
    }
}
