// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/system_headers/linux_time.h`.
//!
//! The C++ header defines these names only when the system headers do not, so
//! the values are the ones of the header, which the Linux kernel uses.

/// `CPUCLOCK_CLOCK_MASK`: the bits of a CPU clock id that select the clock.
pub const CPUCLOCK_CLOCK_MASK: i32 = 3;
/// `CPUCLOCK_PROF`.
pub const CPUCLOCK_PROF: i32 = 0;
/// `CPUCLOCK_VIRT`.
pub const CPUCLOCK_VIRT: i32 = 1;
/// `CPUCLOCK_SCHED`.
pub const CPUCLOCK_SCHED: i32 = 2;
/// `CPUCLOCK_PERTHREAD_MASK`: the bit that marks a per-thread clock.
pub const CPUCLOCK_PERTHREAD_MASK: i32 = 4;
/// `CLOCKFD`: the clock id of the file descriptor clocks of the kernel.
pub const CLOCKFD: i32 = 3;
/// `CLOCK_MONOTONIC_RAW`.
pub const CLOCK_MONOTONIC_RAW: i32 = 4;
/// `CLOCK_REALTIME_COARSE`.
pub const CLOCK_REALTIME_COARSE: i32 = 5;
/// `CLOCK_MONOTONIC_COARSE`.
pub const CLOCK_MONOTONIC_COARSE: i32 = 6;
/// `CLOCK_BOOTTIME`.
pub const CLOCK_BOOTTIME: i32 = 7;

/// `MAKE_PROCESS_CPUCLOCK(pid, clock)`: the clock id of a process clock. The C
/// macro computes `~(unsigned)pid << 3` with unsigned wrap-around, and the
/// port does the same.
#[must_use]
pub const fn make_process_cpuclock(pid: i32, clock: i32) -> i32 {
    ((!(pid as u32)) << 3) as i32 | clock
}

/// `MAKE_THREAD_CPUCLOCK(tid, clock)`: the clock id of a thread clock. The
/// per-thread bit is set in `clock`.
#[must_use]
pub const fn make_thread_cpuclock(tid: i32, clock: i32) -> i32 {
    ((!(tid as u32)) << 3) as i32 | (clock | CPUCLOCK_PERTHREAD_MASK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_constants_have_the_header_values() {
        assert_eq!(CPUCLOCK_CLOCK_MASK, 3);
        assert_eq!(CPUCLOCK_PROF, 0);
        assert_eq!(CPUCLOCK_VIRT, 1);
        assert_eq!(CPUCLOCK_SCHED, 2);
        assert_eq!(CPUCLOCK_PERTHREAD_MASK, 4);
        assert_eq!(CLOCKFD, 3);
        assert_eq!(CLOCK_MONOTONIC_RAW, 4);
        assert_eq!(CLOCK_REALTIME_COARSE, 5);
        assert_eq!(CLOCK_MONOTONIC_COARSE, 6);
        assert_eq!(CLOCK_BOOTTIME, 7);
    }

    #[test]
    fn process_cpuclock_inverts_the_pid_and_keeps_the_clock() {
        // ~1 << 3 = 0xFFFFFFF0 as unsigned, which is -16 as int.
        assert_eq!(make_process_cpuclock(1, CPUCLOCK_VIRT), -16 | CPUCLOCK_VIRT);
        assert_eq!(make_process_cpuclock(0, CPUCLOCK_PROF), -8);
    }

    #[test]
    fn thread_cpuclock_sets_the_per_thread_bit() {
        assert_eq!(
            make_thread_cpuclock(0, CPUCLOCK_SCHED),
            -8 | CPUCLOCK_SCHED | CPUCLOCK_PERTHREAD_MASK
        );
    }
}
