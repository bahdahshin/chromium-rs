// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/system_cpu/core_times.h` and `core_times.cc`.
//!
//! The C++ keeps the ten times in an array. Here they are ten fields, in the
//! order of `/proc/stat`, so that no index can be out of range. The
//! `CHECK_EQ(size, 10)` of the C++ constructor is the type of the array
//! argument of [`CoreTimes::new_for_test`].

/// `system_cpu::CoreTimes`: the times that a CPU core has spent, as in the
/// `cpu` line of `/proc/stat`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CoreTimes {
    user: u64,
    nice: u64,
    system: u64,
    idle: u64,
    iowait: u64,
    irq: u64,
    softirq: u64,
    steal: u64,
    guest: u64,
    guest_nice: u64,
}

impl CoreTimes {
    /// Normal processes executing in user mode.
    pub fn user(&self) -> u64 {
        self.user
    }

    /// Niced processes executing in user mode.
    pub fn nice(&self) -> u64 {
        self.nice
    }

    /// Processes executing in kernel mode.
    pub fn system(&self) -> u64 {
        self.system
    }

    /// Twiddling thumbs.
    pub fn idle(&self) -> u64 {
        self.idle
    }

    /// Waiting for I/O to complete. Unreliable.
    pub fn iowait(&self) -> u64 {
        self.iowait
    }

    /// Servicing interrupts.
    pub fn irq(&self) -> u64 {
        self.irq
    }

    /// Servicing softirqs.
    pub fn softirq(&self) -> u64 {
        self.softirq
    }

    /// Involuntary wait.
    pub fn steal(&self) -> u64 {
        self.steal
    }

    /// Running a normal guest.
    pub fn guest(&self) -> u64 {
        self.guest
    }

    /// Running a niced guest.
    pub fn guest_nice(&self) -> u64 {
        self.guest_nice
    }

    // Setters.
    //
    // Ensure that the reported core usage times are monotonically increasing.
    // Any decrease is assumed to be a temporary blip, so it is ignored.

    /// Sets the user time, unless it would decrease.
    pub fn set_user(&mut self, time: u64) {
        if self.user < time {
            self.user = time;
        }
    }

    /// Sets the nice time, unless it would decrease.
    pub fn set_nice(&mut self, time: u64) {
        if self.nice < time {
            self.nice = time;
        }
    }

    /// Sets the system time, unless it would decrease.
    pub fn set_system(&mut self, time: u64) {
        if self.system < time {
            self.system = time;
        }
    }

    /// Sets the idle time, unless it would decrease.
    pub fn set_idle(&mut self, time: u64) {
        if self.idle < time {
            self.idle = time;
        }
    }

    /// Sets the iowait time, unless it would decrease.
    pub fn set_iowait(&mut self, time: u64) {
        if self.iowait < time {
            self.iowait = time;
        }
    }

    /// Sets the irq time, unless it would decrease.
    pub fn set_irq(&mut self, time: u64) {
        if self.irq < time {
            self.irq = time;
        }
    }

    /// Sets the softirq time, unless it would decrease.
    pub fn set_softirq(&mut self, time: u64) {
        if self.softirq < time {
            self.softirq = time;
        }
    }

    /// Sets the steal time, unless it would decrease.
    pub fn set_steal(&mut self, time: u64) {
        if self.steal < time {
            self.steal = time;
        }
    }

    /// Sets the guest time, unless it would decrease.
    pub fn set_guest(&mut self, time: u64) {
        if self.guest < time {
            self.guest = time;
        }
    }

    /// Sets the guest nice time, unless it would decrease.
    pub fn set_guest_nice(&mut self, time: u64) {
        if self.guest_nice < time {
            self.guest_nice = time;
        }
    }

    /// Computes a CPU's utilization over the time between two stat snapshots.
    ///
    /// Returns a value between 0.0 and 1.0 on success, and -1.0 when given
    /// invalid data, such as a `baseline` that does not represent a stat
    /// snapshot collected before `self`.
    pub fn time_utilization(&self, baseline: &CoreTimes) -> f64 {
        // Each of the blocks below is a check and a subtraction. The check
        // bails on invalid input (/proc/stat counters never decrease), and it
        // keeps each subtraction from going negative.
        if self.user < baseline.user {
            return -1.0;
        }
        let mut active_delta = (self.user - baseline.user) as f64;
        if self.nice < baseline.nice {
            return -1.0;
        }
        active_delta += (self.nice - baseline.nice) as f64;
        if self.system < baseline.system {
            return -1.0;
        }
        active_delta += (self.system - baseline.system) as f64;
        if self.idle < baseline.idle {
            return -1.0;
        }
        let idle_delta = self.idle - baseline.idle;
        // iowait() is unreliable, according to the Linux kernel documentation.
        if self.irq < baseline.irq {
            return -1.0;
        }
        active_delta += (self.irq - baseline.irq) as f64;
        if self.softirq < baseline.softirq {
            return -1.0;
        }
        active_delta += (self.softirq - baseline.softirq) as f64;
        if self.steal < baseline.steal {
            return -1.0;
        }
        active_delta += (self.steal - baseline.steal) as f64;
        // guest and guest_nice are included in user. See
        // https://unix.stackexchange.com/a/303224/
        let total_delta = active_delta + idle_delta as f64;
        if total_delta == 0.0 {
            // The two snapshots represent the same point in time, so the time
            // interval between them is empty.
            return -1.0;
        }
        active_delta / total_delta
    }

    /// The constructor for tests: the times in the order of `/proc/stat`.
    #[cfg(test)]
    pub fn new_for_test(times: [u64; 10]) -> Self {
        let [user, nice, system, idle, iowait, irq, softirq, steal, guest, guest_nice] = times;
        Self {
            user,
            nice,
            system,
            idle,
            iowait,
            irq,
            softirq,
            steal,
            guest,
            guest_nice,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(values: [u64; 10]) -> CoreTimes {
        CoreTimes::new_for_test(values)
    }

    #[test]
    fn time_utilization_balanced() {
        let baseline = times([105, 205, 305, 405, 505, 605, 705, 805, 905, 1005]);
        let test_cases = [
            // Individual components get summed up correctly.
            times([115, 205, 305, 415, 505, 605, 705, 805, 905, 1005]),
            times([105, 215, 305, 415, 505, 605, 705, 805, 905, 1005]),
            times([105, 205, 315, 415, 505, 605, 705, 805, 905, 1005]),
            times([105, 205, 305, 415, 505, 615, 705, 805, 905, 1005]),
            times([105, 205, 305, 415, 505, 605, 715, 805, 905, 1005]),
            times([105, 205, 305, 415, 505, 605, 705, 815, 905, 1005]),
            // Ignored components are not added to the sum.
            times([115, 205, 305, 415, 595, 605, 705, 805, 905, 1005]),
            times([115, 205, 305, 415, 505, 605, 705, 805, 995, 1005]),
            times([115, 205, 305, 415, 505, 605, 705, 805, 905, 1095]),
            // Negative changes in ignored components are not flagged.
            times([115, 205, 305, 415, 500, 605, 705, 805, 905, 1005]),
            times([115, 205, 305, 415, 505, 605, 705, 805, 900, 1005]),
            times([115, 205, 305, 415, 505, 605, 705, 805, 905, 1000]),
        ];
        for times in test_cases {
            assert_eq!(0.5, times.time_utilization(&baseline));
        }
    }

    #[test]
    fn time_utilization_empty_range() {
        let baseline = times([105, 205, 305, 405, 505, 605, 705, 805, 905, 1005]);
        let test_cases = [
            // Identical times.
            times([105, 205, 305, 405, 505, 605, 705, 805, 905, 1005]),
            // Changes in ignored components.
            times([105, 205, 305, 405, 515, 605, 705, 805, 905, 1005]),
            times([105, 205, 305, 405, 505, 605, 705, 805, 915, 1005]),
            times([105, 205, 305, 405, 505, 605, 705, 805, 905, 1015]),
        ];
        for times in test_cases {
            assert_eq!(-1.0, times.time_utilization(&baseline));
        }
    }

    #[test]
    fn time_utilization_negative_range() {
        let baseline = times([105, 205, 305, 405, 505, 605, 705, 805, 905, 1005]);
        let test_cases = [
            times([100, 205, 305, 415, 505, 605, 705, 805, 905, 1005]),
            times([105, 200, 305, 415, 505, 605, 705, 805, 905, 1005]),
            times([105, 205, 300, 415, 505, 605, 705, 805, 905, 1005]),
            times([115, 205, 305, 400, 505, 605, 705, 805, 905, 1005]),
            times([105, 205, 305, 415, 505, 600, 705, 805, 905, 1005]),
            times([105, 205, 305, 415, 505, 605, 700, 805, 905, 1005]),
            times([105, 205, 305, 415, 505, 605, 705, 800, 905, 1005]),
        ];
        for times in test_cases {
            assert_eq!(-1.0, times.time_utilization(&baseline));
        }
    }

    #[test]
    fn time_utilization_computation() {
        let baseline = times([105, 205, 305, 405, 505, 605, 705, 805, 905, 1005]);
        let test_cases = [
            // No idling.
            (
                times([115, 205, 305, 405, 505, 605, 705, 805, 905, 1005]),
                1.0,
            ),
            (
                times([115, 215, 305, 405, 505, 605, 705, 805, 905, 1005]),
                1.0,
            ),
            (
                times([115, 215, 315, 405, 505, 605, 705, 805, 905, 1005]),
                1.0,
            ),
            (
                times([115, 215, 315, 405, 505, 615, 705, 805, 905, 1005]),
                1.0,
            ),
            (
                times([115, 215, 315, 405, 505, 615, 715, 805, 905, 1005]),
                1.0,
            ),
            (
                times([115, 215, 315, 405, 505, 615, 715, 815, 905, 1005]),
                1.0,
            ),
            // All idling.
            (
                times([105, 205, 305, 415, 505, 605, 705, 805, 905, 1005]),
                0.0,
            ),
            // Fractions.
            (
                times([115, 225, 305, 415, 505, 605, 705, 805, 905, 1005]),
                0.75,
            ),
            (
                times([115, 225, 345, 415, 505, 605, 705, 805, 905, 1005]),
                0.875,
            ),
            (
                times([115, 205, 305, 435, 505, 605, 705, 805, 905, 1005]),
                0.25,
            ),
            (
                times([115, 205, 305, 475, 505, 605, 705, 805, 905, 1005]),
                0.125,
            ),
        ];
        for (times, utilization) in test_cases {
            assert_eq!(utilization, times.time_utilization(&baseline));
        }
    }

    #[test]
    fn setters_never_decrease_a_time() {
        let mut core = CoreTimes::default();
        core.set_user(10);
        core.set_user(4);
        assert_eq!(core.user(), 10);
        core.set_guest_nice(3);
        assert_eq!(core.guest_nice(), 3);
    }
}
