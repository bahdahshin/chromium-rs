// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/diagnostics_ui/backend/system/cpu_usage_data.{h,cc}`.
//!
//! The times are `u64` and the arithmetic wraps on overflow and underflow, as
//! unsigned arithmetic does in C++.

use std::ops::{Add, AddAssign, Sub, SubAssign};

/// `ash::diagnostics::CpuUsageData`: user, system and idle CPU times.
///
/// A new value has all three times set to `u64::MAX`, which means that it is
/// not initialized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuUsageData {
    user_time: u64,
    system_time: u64,
    idle_time: u64,
}

impl Default for CpuUsageData {
    fn default() -> Self {
        Self {
            user_time: u64::MAX,
            system_time: u64::MAX,
            idle_time: u64::MAX,
        }
    }
}

impl CpuUsageData {
    /// `CpuUsageData(user_time, system_time, idle_time)`.
    pub fn new(user_time: u64, system_time: u64, idle_time: u64) -> Self {
        Self {
            user_time,
            system_time,
            idle_time,
        }
    }

    /// `IsInitialized()`: none of the three times is `u64::MAX`.
    pub fn is_initialized(&self) -> bool {
        self.user_time != u64::MAX && self.system_time != u64::MAX && self.idle_time != u64::MAX
    }

    /// `GetUserTime()`.
    pub fn get_user_time(&self) -> u64 {
        self.user_time
    }

    /// `GetSystemTime()`.
    pub fn get_system_time(&self) -> u64 {
        self.system_time
    }

    /// `GetIdleTime()`.
    pub fn get_idle_time(&self) -> u64 {
        self.idle_time
    }

    /// `GetTotalTime()`: the sum of the three times, wrapping on overflow.
    pub fn get_total_time(&self) -> u64 {
        self.user_time
            .wrapping_add(self.system_time)
            .wrapping_add(self.idle_time)
    }
}

impl Add for CpuUsageData {
    type Output = CpuUsageData;

    /// `operator+`, wrapping on overflow.
    fn add(self, other: CpuUsageData) -> CpuUsageData {
        CpuUsageData::new(
            self.user_time.wrapping_add(other.user_time),
            self.system_time.wrapping_add(other.system_time),
            self.idle_time.wrapping_add(other.idle_time),
        )
    }
}

impl AddAssign for CpuUsageData {
    /// `operator+=`, wrapping on overflow.
    fn add_assign(&mut self, other: CpuUsageData) {
        *self = *self + other;
    }
}

impl Sub for CpuUsageData {
    type Output = CpuUsageData;

    /// `operator-`, wrapping on underflow.
    fn sub(self, other: CpuUsageData) -> CpuUsageData {
        CpuUsageData::new(
            self.user_time.wrapping_sub(other.user_time),
            self.system_time.wrapping_sub(other.system_time),
            self.idle_time.wrapping_sub(other.idle_time),
        )
    }
}

impl SubAssign for CpuUsageData {
    /// `operator-=`, wrapping on underflow.
    fn sub_assign(&mut self, other: CpuUsageData) {
        *self = *self - other;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn arithmetic_wraps_like_unsigned_cpp() {
        let data_1 = CpuUsageData::new(u64::MAX, 0, 1);
        let data_2 = CpuUsageData::new(1, 1, 1);
        assert_eq!((data_1 + data_2).get_user_time(), 0);
        assert_eq!((data_2 - data_1).get_system_time(), 1);
        assert_eq!(CpuUsageData::new(u64::MAX, 1, 0).get_total_time(), 0);
    }
}
