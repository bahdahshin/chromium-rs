// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/metrics/pip_uma.h`: the histogram names and enums of picture in picture.

/// `kAshPipEventsHistogramName`.
pub const ASH_PIP_EVENTS_HISTOGRAM_NAME: &str = "Ash.Pip.Events";
/// `kAshPipAndroidPipUseTimeHistogramName`.
pub const ASH_PIP_ANDROID_PIP_USE_TIME_HISTOGRAM_NAME: &str = "Ash.Pip.AndroidPipUseTime";

/// `ash::AshPipEvents`. The values are recorded in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AshPipEvents {
    PipStart = 0,
    PipEnd = 1,
    AndroidPipStart = 2,
    AndroidPipEnd = 3,
    ChromePipStart = 4,
    ChromePipEnd = 5,
    FreeResize = 6,
    ChromeResizeHandleResize = 7,
}

impl AshPipEvents {
    /// `AshPipEvents::kMaxValue`.
    pub const MAX_VALUE: AshPipEvents = AshPipEvents::ChromeResizeHandleResize;
}

/// `ash::AshPipPosition`. The values are recorded in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AshPipPosition {
    Middle = 0,
    TopMiddle = 1,
    MiddleLeft = 2,
    MiddleRight = 3,
    BottomMiddle = 4,
    TopLeft = 5,
    TopRight = 6,
    BottomLeft = 7,
    BottomRight = 8,
}

impl AshPipPosition {
    /// `AshPipPosition::kMaxValue`.
    pub const MAX_VALUE: AshPipPosition = AshPipPosition::BottomRight;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_names() {
        assert_eq!(ASH_PIP_EVENTS_HISTOGRAM_NAME, "Ash.Pip.Events");
        assert_eq!(
            ASH_PIP_ANDROID_PIP_USE_TIME_HISTOGRAM_NAME,
            "Ash.Pip.AndroidPipUseTime"
        );
    }

    #[test]
    fn enum_values_and_max() {
        assert_eq!(AshPipEvents::PipStart as i32, 0);
        assert_eq!(AshPipEvents::ChromeResizeHandleResize as i32, 7);
        assert_eq!(AshPipEvents::MAX_VALUE as i32, 7);
        assert_eq!(AshPipPosition::Middle as i32, 0);
        assert_eq!(AshPipPosition::BottomRight as i32, 8);
        assert_eq!(AshPipPosition::MAX_VALUE as i32, 8);
    }
}
