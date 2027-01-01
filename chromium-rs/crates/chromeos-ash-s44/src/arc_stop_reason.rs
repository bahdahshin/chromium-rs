// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/session/arc_stop_reason.{h,cc}`.

use std::fmt;

/// `arc::ArcStopReason`. These values are persisted to logs. Entries should not
/// be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ArcStopReason {
    /// ARC instance has been gracefully shut down.
    Shutdown = 0,
    /// Errors occurred during the ARC instance boot. This includes any failures
    /// before the instance is actually attempted to be started, and also a
    /// "clean" (non crashy) but unexpected container shutdown.
    GenericBootFailure = 1,
    /// The device is critically low on disk space.
    LowDiskSpace = 2,
    /// ARC instance has crashed.
    Crash = 3,
}

impl ArcStopReason {
    /// `kMaxValue`, the last value.
    pub const MAX_VALUE: Self = Self::Crash;
}

impl fmt::Display for ArcStopReason {
    /// `operator<<(std::ostream&, ArcStopReason)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shutdown => f.write_str("SHUTDOWN"),
            Self::GenericBootFailure => f.write_str("GENERIC_BOOT_FAILURE"),
            Self::LowDiskSpace => f.write_str("LOW_DISK_SPACE"),
            Self::Crash => f.write_str("CRASH"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tests "<<" operator for ArcStopReason type.
    #[test]
    fn default() {
        assert_eq!(ArcStopReason::Shutdown.to_string(), "SHUTDOWN");
        assert_eq!(
            ArcStopReason::GenericBootFailure.to_string(),
            "GENERIC_BOOT_FAILURE"
        );
        assert_eq!(ArcStopReason::LowDiskSpace.to_string(), "LOW_DISK_SPACE");
        assert_eq!(ArcStopReason::Crash.to_string(), "CRASH");
    }

    #[test]
    fn values_match_the_persisted_numbers() {
        assert_eq!(ArcStopReason::Shutdown as i32, 0);
        assert_eq!(ArcStopReason::GenericBootFailure as i32, 1);
        assert_eq!(ArcStopReason::LowDiskSpace as i32, 2);
        assert_eq!(ArcStopReason::Crash as i32, 3);
        assert_eq!(ArcStopReason::MAX_VALUE, ArcStopReason::Crash);
    }
}
