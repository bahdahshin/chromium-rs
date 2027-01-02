// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `modules/mediastream/video_track_adapter_settings.h` and `.cc`.

use ui_gfx_s1::geometry::size::Size;

/// `VideoTrackAdapterSettings`: the resolution and frame rate that a video
/// track is adapted to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoTrackAdapterSettings {
    target_size: Option<Size>,
    min_aspect_ratio: f64,
    max_aspect_ratio: f64,
    max_frame_rate: Option<f64>,
}

impl Default for VideoTrackAdapterSettings {
    /// Creates settings with no target resolution or frame rate, and without
    /// any constraints on the resolution.
    fn default() -> Self {
        Self::new(None, 0.0, f64::MAX, None)
    }
}

impl VideoTrackAdapterSettings {
    /// Creates settings with a given target resolution and frame rate, and
    /// without any constraints on the resolution.
    pub fn with_target_size(target_size: Size, max_frame_rate: Option<f64>) -> Self {
        Self::new(Some(target_size), 0.0, f64::INFINITY, max_frame_rate)
    }

    /// Creates settings with the specified resolution, frame rate and
    /// resolution constraints. If `target_size` is `None`, no video processing
    /// is desired.
    ///
    /// The inputs are checked with `debug_assert!` only, as the C++ DCHECKs
    /// them.
    pub fn new(
        target_size: Option<Size>,
        min_aspect_ratio: f64,
        max_aspect_ratio: f64,
        max_frame_rate: Option<f64>,
    ) -> Self {
        debug_assert!(target_size.is_none_or(|s| s.width() >= 0 && s.height() >= 0));
        debug_assert!(!min_aspect_ratio.is_nan());
        debug_assert!(min_aspect_ratio >= 0.0);
        debug_assert!(!max_aspect_ratio.is_nan());
        debug_assert!(max_aspect_ratio >= min_aspect_ratio);
        debug_assert!(max_frame_rate.is_none_or(|f| !f.is_nan()));
        debug_assert!(max_frame_rate.is_none_or(|f| f >= 0.0));
        Self {
            target_size,
            min_aspect_ratio,
            max_aspect_ratio,
            max_frame_rate,
        }
    }

    pub fn target_size(&self) -> Option<Size> {
        self.target_size
    }

    /// The target width. The C++ DCHECKs that a target size is set; without
    /// one this returns 0.
    pub fn target_width(&self) -> i32 {
        debug_assert!(self.target_size.is_some());
        self.target_size.map_or(0, |s| s.width())
    }

    /// The target height. The C++ DCHECKs that a target size is set; without
    /// one this returns 0.
    pub fn target_height(&self) -> i32 {
        debug_assert!(self.target_size.is_some());
        self.target_size.map_or(0, |s| s.height())
    }

    pub fn min_aspect_ratio(&self) -> f64 {
        self.min_aspect_ratio
    }

    pub fn max_aspect_ratio(&self) -> f64 {
        self.max_aspect_ratio
    }

    pub fn max_frame_rate(&self) -> Option<f64> {
        self.max_frame_rate
    }

    pub fn set_max_frame_rate(&mut self, max_frame_rate: f64) {
        self.max_frame_rate = Some(max_frame_rate);
    }
}
