// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/schedule_enums.h` and `.cc`.

use std::fmt;

/// `ash::ScheduleType`. The values are written to logs. New values can be
/// added, but existing values must not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScheduleType {
    /// Automatic toggling of the scheduled feature is off.
    None = 0,
    /// The feature is turned on at the local sunset, and off at the local
    /// sunrise.
    SunsetToSunrise = 1,
    /// The feature is toggled by the start and end times that the user set in
    /// the system settings.
    Custom = 2,
}

impl ScheduleType {
    /// `kMaxValue`, which UMA_HISTOGRAM_ENUMERATION needs.
    pub const MAX_VALUE: Self = Self::Custom;
}

/// `ash::ScheduleCheckpoint`: the states that a scheduled feature can be in
/// during one day. They are not written to logs.
///
/// `Enabled` and `Disabled` are for `None` and `Custom`. For `SunsetToSunrise`,
/// the checkpoints are `Sunset`, `Sunrise`, `Morning` and `LateAfternoon`.
/// `Morning` is at sunrise plus a third of the daylight, and `LateAfternoon`
/// is at sunset minus a sixth of the daylight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScheduleCheckpoint {
    Enabled,
    Disabled,
    Sunset,
    Sunrise,
    Morning,
    LateAfternoon,
}

impl fmt::Display for ScheduleCheckpoint {
    /// Writes the C++ enumerator name, such as `kDisabled`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Disabled => "kDisabled",
            Self::Enabled => "kEnabled",
            Self::LateAfternoon => "kLateAfternoon",
            Self::Morning => "kMorning",
            Self::Sunrise => "kSunrise",
            Self::Sunset => "kSunset",
        };
        f.write_str(name)
    }
}
