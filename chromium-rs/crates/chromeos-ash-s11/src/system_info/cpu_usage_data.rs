// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system_info/cpu_usage_data.h` and `.cc`.
//!
//! The C++ counters are `uint64_t`, which wrap on overflow. The arithmetic
//! here wraps the same way.

use std::ops::{Add, AddAssign, Sub, SubAssign};

/// The value that marks a counter as not yet read.
const UNINITIALIZED: u64 = u64::MAX;

/// `system_info::CpuUsageData`: user, system and idle time counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuUsageData {
    user_time: u64,
    system_time: u64,
    idle_time: u64,
}

impl Default for CpuUsageData {
    /// The counters start as `u64::MAX`, which means not initialized.
    fn default() -> Self {
        Self {
            user_time: UNINITIALIZED,
            system_time: UNINITIALIZED,
            idle_time: UNINITIALIZED,
        }
    }
}

impl CpuUsageData {
    pub fn new(user_time: u64, system_time: u64, idle_time: u64) -> Self {
        Self {
            user_time,
            system_time,
            idle_time,
        }
    }

    pub fn is_initialized(&self) -> bool {
        self.user_time != UNINITIALIZED
            && self.system_time != UNINITIALIZED
            && self.idle_time != UNINITIALIZED
    }

    pub fn get_user_time(&self) -> u64 {
        self.user_time
    }

    pub fn get_system_time(&self) -> u64 {
        self.system_time
    }

    pub fn get_idle_time(&self) -> u64 {
        self.idle_time
    }

    pub fn get_total_time(&self) -> u64 {
        self.user_time
            .wrapping_add(self.system_time)
            .wrapping_add(self.idle_time)
    }
}

impl Add for CpuUsageData {
    type Output = CpuUsageData;

    fn add(self, other: CpuUsageData) -> CpuUsageData {
        CpuUsageData::new(
            self.user_time.wrapping_add(other.user_time),
            self.system_time.wrapping_add(other.system_time),
            self.idle_time.wrapping_add(other.idle_time),
        )
    }
}

impl AddAssign for CpuUsageData {
    fn add_assign(&mut self, other: CpuUsageData) {
        *self = *self + other;
    }
}

impl Sub for CpuUsageData {
    type Output = CpuUsageData;

    fn sub(self, other: CpuUsageData) -> CpuUsageData {
        CpuUsageData::new(
            self.user_time.wrapping_sub(other.user_time),
            self.system_time.wrapping_sub(other.system_time),
            self.idle_time.wrapping_sub(other.idle_time),
        )
    }
}

impl SubAssign for CpuUsageData {
    fn sub_assign(&mut self, other: CpuUsageData) {
        *self = *self - other;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // cpu_usage_data_unittest.cc: CpuUsageDataTest.

    #[test]
    fn initialized() {
        let mut data = CpuUsageData::default();
        assert!(!data.is_initialized());
        data = CpuUsageData::new(1, 2, 3);
        assert!(data.is_initialized());
    }

    #[test]
    fn total() {
        let data = CpuUsageData::new(1, 2, 3);
        assert_eq!(6, data.get_total_time());
    }

    #[test]
    fn addition() {
        let data_1 = CpuUsageData::new(1, 2, 3);
        let data_2 = CpuUsageData::new(4, 5, 6);
        let data_3 = data_1 + data_2;
        assert_eq!(5, data_3.get_user_time());
        assert_eq!(7, data_3.get_system_time());
        assert_eq!(9, data_3.get_idle_time());
    }

    #[test]
    fn compound_addition() {
        let mut data_1 = CpuUsageData::new(1, 2, 3);
        let data_2 = CpuUsageData::new(4, 5, 6);
        data_1 += data_2;
        assert_eq!(5, data_1.get_user_time());
        assert_eq!(7, data_1.get_system_time());
        assert_eq!(9, data_1.get_idle_time());
    }

    #[test]
    fn subtraction() {
        let data_1 = CpuUsageData::new(1, 2, 3);
        let data_2 = CpuUsageData::new(4, 5, 6);
        let data_3 = data_2 - data_1;
        assert_eq!(3, data_3.get_user_time());
        assert_eq!(3, data_3.get_system_time());
        assert_eq!(3, data_3.get_idle_time());
    }

    #[test]
    fn compound_subtraction() {
        let data_1 = CpuUsageData::new(1, 2, 3);
        let mut data_2 = CpuUsageData::new(4, 5, 6);
        data_2 -= data_1;
        assert_eq!(3, data_2.get_user_time());
        assert_eq!(3, data_2.get_system_time());
        assert_eq!(3, data_2.get_idle_time());
    }
}
