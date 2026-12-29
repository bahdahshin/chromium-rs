// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Data about one frame swap. The Apple-only fields are not ported.

/// Data about one frame, for the swap that presents it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameData {
    /// The sequence number of the frame. -1 means there is none.
    pub seq: i64,
    /// Used to track the swap of this frame with tracing. -1 means none.
    pub swap_trace_id: i64,
    /// The HDR headroom of the display that the frame is swapped to.
    pub display_hdr_headroom: f32,
}

impl FrameData {
    /// Creates the data for the frame with sequence number `seq`.
    pub fn new(seq: i64) -> Self {
        Self {
            seq,
            swap_trace_id: -1,
            display_hdr_headroom: 1.0,
        }
    }
}

impl Default for FrameData {
    fn default() -> Self {
        Self::new(-1)
    }
}
