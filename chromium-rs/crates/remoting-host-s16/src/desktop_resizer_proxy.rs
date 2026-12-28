// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/desktop_resizer_proxy.{h,cc}`.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_proto::remoting::proto::control::VideoLayout;
use remoting_host_s1::base::screen_resolution::ScreenResolution;
use remoting_host_s1::webrtc_types::ScreenId;
use remoting_host_s2::desktop_resizer::DesktopResizer;

/// Forwards calls to a `DesktopResizer` that may have been destroyed. When the
/// target is gone, queries return a default value and setters do nothing.
pub struct DesktopResizerProxy {
    desktop_resizer: Weak<RefCell<dyn DesktopResizer>>,
}

impl DesktopResizerProxy {
    /// `desktop_resizer` must be alive when the proxy is created.
    pub fn new(desktop_resizer: Weak<RefCell<dyn DesktopResizer>>) -> Self {
        debug_assert!(desktop_resizer.upgrade().is_some());
        Self { desktop_resizer }
    }
}

impl DesktopResizer for DesktopResizerProxy {
    fn get_current_resolution(&mut self, screen_id: ScreenId) -> ScreenResolution {
        match self.desktop_resizer.upgrade() {
            Some(resizer) => resizer.borrow_mut().get_current_resolution(screen_id),
            None => ScreenResolution::default(),
        }
    }

    fn get_supported_resolutions(
        &mut self,
        preferred: &ScreenResolution,
        screen_id: ScreenId,
    ) -> Vec<ScreenResolution> {
        match self.desktop_resizer.upgrade() {
            Some(resizer) => resizer
                .borrow_mut()
                .get_supported_resolutions(preferred, screen_id),
            None => Vec::new(),
        }
    }

    fn set_resolution(&mut self, resolution: &ScreenResolution, screen_id: ScreenId) {
        if let Some(resizer) = self.desktop_resizer.upgrade() {
            resizer.borrow_mut().set_resolution(resolution, screen_id);
        }
    }

    fn restore_resolution(&mut self, original: &ScreenResolution, screen_id: ScreenId) {
        if let Some(resizer) = self.desktop_resizer.upgrade() {
            resizer.borrow_mut().restore_resolution(original, screen_id);
        }
    }

    fn set_video_layout(&mut self, layout: &VideoLayout) {
        if let Some(resizer) = self.desktop_resizer.upgrade() {
            resizer.borrow_mut().set_video_layout(layout);
        }
    }
}
