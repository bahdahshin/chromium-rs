// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/egl_timestamps.h`: the interface to query EGL timestamps.

use chromium_base::time::{TimeDelta, TimeTicks};

/// Interface to query EGL timestamps. It has only pure virtual methods, so it
/// is a trait.
pub trait EglTimestampClient {
    /// Returns whether EGL Timestamps are supported or not.
    fn is_egl_timestamp_supported(&self) -> bool;

    /// Returns false if the EGL timestamps are pending for the given frame id.
    /// If timestamps are pending, the frame is not yet done. Also sets the
    /// presentation time, composite interval, writes done time and
    /// presentation flags for the frame.
    fn get_frame_timestamp_info_if_available(
        &self,
        presentation_time: &mut TimeTicks,
        composite_interval: &mut TimeDelta,
        writes_done_time: &mut TimeTicks,
        presentation_flags: &mut u32,
        frame_id: i32,
    ) -> bool;
}
