// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of base/memory_coordinator/memory_limit.h (`base::MemoryLimit`) and of
//! base/memory/memory_pressure_level.h (`base::MemoryPressureLevel`).
//!
//! No crate has these base headers, and this slice is the only user, so they
//! are ported here. `MemoryLimit::Scale(ByteSize)` is not ported: `ByteSize` is
//! in no crate, and this slice only scales sizes of type `size_t`.

/// `base::MemoryPressureLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MemoryPressureLevel {
    /// No problems, there is enough memory to use.
    None = 0,
    /// Modules are advised to free buffers that are cheap to re-allocate and not
    /// immediately needed.
    Moderate = 1,
    /// Modules are advised to free all possible memory.
    Critical = 2,
}

/// `base::MemoryLimit`: a percentage of the baseline memory, in the range
/// [0, ...). 100 is the baseline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemoryLimit {
    percent: i32,
}

const DEFAULT_PERCENT: i32 = 100;
const MODERATE_PRESSURE_PERCENT: i32 = 50;
const CRITICAL_PRESSURE_PERCENT: i32 = 0;

impl Default for MemoryLimit {
    /// `MemoryLimit::Default()`: the default memory limit (100%).
    fn default() -> Self {
        MemoryLimit {
            percent: DEFAULT_PERCENT,
        }
    }
}

impl MemoryLimit {
    /// Threshold helpers that correspond to the legacy `MemoryPressureListener`
    /// levels.
    pub fn no_pressure_threshold() -> Self {
        MemoryLimit::from_percent(DEFAULT_PERCENT)
    }

    pub fn moderate_pressure_threshold() -> Self {
        MemoryLimit::from_percent(MODERATE_PRESSURE_PERCENT)
    }

    pub fn critical_pressure_threshold() -> Self {
        MemoryLimit::from_percent(CRITICAL_PRESSURE_PERCENT)
    }

    /// `FromPercent`. Memory limits cannot be negative (a CHECK in C++).
    ///
    /// # Panics
    ///
    /// Panics if `percent` is negative.
    pub fn from_percent(percent: i32) -> Self {
        assert!(percent >= 0, "memory limits cannot be negative");
        MemoryLimit { percent }
    }

    pub fn percent(&self) -> i32 {
        self.percent
    }

    /// The percentage as a ratio: 50% is 0.5.
    pub fn ratio(&self) -> f64 {
        f64::from(self.percent) / 100.0
    }

    /// `Scale(baseline)` for an integral baseline. The result is truncated
    /// towards zero and clamped to the range of the type. Rust float to integer
    /// casts do the same.
    pub fn scale(&self, baseline: usize) -> usize {
        (baseline as f64 * self.ratio()) as usize
    }
}
