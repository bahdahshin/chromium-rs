// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/video_stats_stub.h`.

use crate::frame_stats::HostFrameStats;

/// `VideoStatsStub`: receives the statistics of the frames that the host sent.
pub trait VideoStatsStub {
    /// `OnVideoFrameStats()`.
    fn on_video_frame_stats(&mut self, frame_id: u32, frame_stats: &HostFrameStats);
}
