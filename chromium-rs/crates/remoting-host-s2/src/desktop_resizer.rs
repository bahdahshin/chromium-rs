// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/desktop_resizer.h`.
//!
//! `DesktopResizer::Create` is missing. On Linux it is defined in
//! `linux/desktop_resizer_linux.cc`, which no crate has.

use chromium_proto::remoting::proto::control::VideoLayout;
use remoting_host_s1::base::screen_resolution::ScreenResolution;
use remoting_host_s1::webrtc_types::ScreenId;

/// Interface for resizing the desktop displays. The methods take a `screen_id`
/// to resize one monitor. If `screen_id` refers to a monitor that no longer
/// exists, the implementation does nothing, or returns empty data. If there is
/// only one monitor, the implementation may operate on it when no `screen_id`
/// is given. If there are several monitors, it falls back to the legacy
/// per-platform behaviour.
pub trait DesktopResizer {
    /// Returns the current resolution of the monitor.
    fn get_current_resolution(&mut self, screen_id: ScreenId) -> ScreenResolution;

    /// Returns the supported resolutions for the monitor, which should ideally
    /// include `preferred`. Implementations generally do one of the following:
    ///
    /// 1. Return the resolutions supported by the video driver, regardless of
    ///    `preferred`.
    /// 2. Return a list containing just `preferred`, perhaps after imposing a
    ///    minimum size. This is typical when the video driver imposes no
    ///    constraints.
    /// 3. Return an empty list if resize is not supported.
    fn get_supported_resolutions(
        &mut self,
        preferred: &ScreenResolution,
        screen_id: ScreenId,
    ) -> Vec<ScreenResolution>;

    /// Sets the resolution of the monitor. `resolution` must be one of the
    /// resolutions returned by `get_supported_resolutions()`. Implementations
    /// fail gracefully if it is no longer supported, since monitor
    /// configurations may change on the fly.
    fn set_resolution(&mut self, resolution: &ScreenResolution, screen_id: ScreenId);

    /// Restores the original monitor resolution. The caller passes the original
    /// resolution as a hint, which implementations may ignore. Virtual hosts
    /// typically ignore it, to avoid unnecessary resizes.
    fn restore_resolution(&mut self, original: &ScreenResolution, screen_id: ScreenId);

    /// Updates the current display layout to match `layout`. If a video track
    /// has no `screen_id`, a new monitor is added with the matching geometry.
    /// Same requirements and behaviour as `set_resolution()`.
    fn set_video_layout(&mut self, layout: &VideoLayout);
}
