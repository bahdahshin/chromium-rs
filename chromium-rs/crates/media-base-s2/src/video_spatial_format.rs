// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_spatial_format.h` and `video_spatial_format.cc`.

use std::fmt;

/// `media::VideoStereoMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum VideoStereoMode {
    #[default]
    Mono = 0,
    SideBySideLeftFirst,
    TopBottomLeftFirst,
}

/// `VideoStereoMode::kMaxValue`.
pub const VIDEO_STEREO_MODE_MAX_VALUE: VideoStereoMode = VideoStereoMode::TopBottomLeftFirst;

/// `media::VideoProjectionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum VideoProjectionType {
    /// Standard flat video.
    #[default]
    None = 0,
    /// 180-degree VR video.
    Equirect180,
    /// 360-degree VR video.
    Equirect360,
}

/// `VideoProjectionType::kMaxValue`.
pub const VIDEO_PROJECTION_TYPE_MAX_VALUE: VideoProjectionType = VideoProjectionType::Equirect360;

/// `media::VideoSpatialFormat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct VideoSpatialFormat {
    pub projection_type: VideoProjectionType,
    pub stereo_mode: VideoStereoMode,
}

fn stereo_mode_to_string(mode: VideoStereoMode) -> &'static str {
    match mode {
        VideoStereoMode::Mono => "mono",
        VideoStereoMode::SideBySideLeftFirst => "side-by-side-left-first",
        VideoStereoMode::TopBottomLeftFirst => "top-bottom-left-first",
    }
}

fn projection_type_to_string(projection_type: VideoProjectionType) -> &'static str {
    match projection_type {
        VideoProjectionType::None => "none",
        VideoProjectionType::Equirect180 => "equirect180",
        VideoProjectionType::Equirect360 => "equirect360",
    }
}

/// `VideoSpatialFormat::ToString`, as `Display`, so `to_string` is also there.
impl fmt::Display for VideoSpatialFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "projection_type: {}, stereo_mode: {}",
            projection_type_to_string(self.projection_type),
            stereo_mode_to_string(self.stereo_mode)
        )
    }
}
