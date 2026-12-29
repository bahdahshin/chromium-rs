// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Changes the screen resolution and layout. Ports
//! `remoting/host/base/screen_controls.h`.

use chromium_proto::remoting::proto::control::VideoLayout;

use crate::base::screen_resolution::ScreenResolution;
use crate::webrtc_types::ScreenId;

/// `ScreenControls`.
pub trait ScreenControls {
    /// If `resolution` is not empty, sets the resolution of the monitor
    /// `screen_id`. If it is empty, restores the original resolution. Resizing
    /// one monitor may move others. With no `screen_id` and more than one
    /// monitor, implementations fall back to the behaviour of older hosts.
    fn set_screen_resolution(&mut self, resolution: &ScreenResolution, screen_id: Option<ScreenId>);

    fn set_video_layout(&mut self, video_layout: &VideoLayout);
}
