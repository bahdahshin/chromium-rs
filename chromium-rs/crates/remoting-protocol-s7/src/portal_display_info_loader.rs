// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/portal_display_info_loader.{h,cc}`.

use std::rc::{Rc, Weak};

use remoting_base_s1::constants::DEFAULT_DPI;
use remoting_host_s1::desktop_display_info::{DesktopDisplayInfo, DisplayGeometry, PixelType};
use remoting_host_s18::linux::portal_capture_stream_manager::PortalCaptureStreamManager;
use remoting_host_s2::linux::capture_stream_manager::CaptureStreamManager;
use remoting_host_s5::desktop_display_info_loader::DesktopDisplayInfoLoader;
use remoting_host_s5::linux::capture_stream::CaptureStream;
use remoting_host_s8::pipewire_capture_stream::DesktopRect;

/// Builds the display info of a portal session from the streams that the
/// session has active.
pub struct PortalDisplayInfoLoader<'a> {
    /// Must outlive the loader.
    stream_manager: &'a PortalCaptureStreamManager,
    /// The liveness token of the loader. The weak pointers of
    /// [`Self::get_weak_ptr`] stop upgrading when it is dropped.
    liveness: Rc<()>,
}

impl<'a> PortalDisplayInfoLoader<'a> {
    pub fn new(stream_manager: &'a PortalCaptureStreamManager) -> Self {
        Self {
            stream_manager,
            liveness: Rc::new(()),
        }
    }

    /// `GetWeakPtr()`. The C++ `base::WeakPtr<PortalDisplayInfoLoader>` is
    /// `Weak<()>` here: it upgrades while the loader is alive, and not after
    /// the loader is dropped.
    pub fn get_weak_ptr(&self) -> Weak<()> {
        Rc::downgrade(&self.liveness)
    }
}

impl DesktopDisplayInfoLoader for PortalDisplayInfoLoader<'_> {
    fn get_current_display_info(&mut self) -> DesktopDisplayInfo {
        let mut display_info = DesktopDisplayInfo::default();
        // The portal API does not return the display scales or pixel type, so
        // the sizes are taken as physical pixels.
        display_info.set_pixel_type(Some(PixelType::Physical));
        let mut first = true;
        let initial_rects = self.stream_manager.get_active_stream_initial_rects();
        for (id, stream) in self.stream_manager.get_active_streams() {
            let Some(stream) = stream.upgrade() else {
                continue;
            };
            // A stream without an initial rect starts at the origin with an
            // empty size.
            let mut rect = initial_rects
                .get(&id)
                .copied()
                .unwrap_or_else(|| DesktopRect::make_xywh(0, 0, 0, 0));
            let resolution = CaptureStream::resolution(&*stream.borrow());
            if !resolution.is_empty() {
                rect = DesktopRect::make_xywh(
                    rect.left(),
                    rect.top(),
                    resolution.width(),
                    resolution.height(),
                );
            }
            // The left-most display is taken as the primary display.
            display_info.add_display(DisplayGeometry::new(
                id,
                rect.left(),
                rect.top(),
                u32::try_from(rect.right().saturating_sub(rect.left())).unwrap_or(0),
                u32::try_from(rect.bottom().saturating_sub(rect.top())).unwrap_or(0),
                DEFAULT_DPI as u32,
                32,
                first,
                String::new(),
            ));
            first = false;
        }
        display_info
    }
}
