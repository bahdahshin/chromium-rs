// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/frame_data.cc`. `FrameData` is in `ui-gfx-s1`. Its destructor and
//! move operations are the Rust ones.

use ui_gfx_s1::frame_data::FrameData;

/// `FrameData::FrameData(int64_t seq)`.
pub fn frame_data_new(seq: i64) -> FrameData {
    FrameData::new(seq)
}
