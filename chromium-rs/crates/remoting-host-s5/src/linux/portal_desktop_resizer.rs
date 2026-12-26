// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/portal_desktop_resizer.{h,cc}`.
//!
//! The resizer reads and resizes the streams of a `CaptureStreamManager`. The
//! `CaptureStream` class of `capture_stream.h` is not ported, since it wraps
//! PipeWire. This module names the two methods that the resizer calls on a
//! stream, in [`CaptureStreamResolution`].
//!
//! The C++ has no unit tests for this class.
//!
//! Differences from the C++:
//! - The resizer holds a shared borrow of the manager, since it only calls
//!   `get_stream()`, which takes `&self`.
//! - `GetWeakPtr()` is not ported. A Rust value does not have a weak pointer to
//!   itself; callers that need one keep the resizer in an `Rc`.
//! - Logging is left out.
//! - `RestoreResolution()` and `SetVideoLayout()` do nothing, as the C++ does
//!   after `NOTIMPLEMENTED_LOG_ONCE()`.

use chromium_proto::remoting::proto::control::VideoLayout;
use remoting_base_s1::constants::DEFAULT_DPI;
use remoting_host_s1::base::screen_resolution::ScreenResolution;
use remoting_host_s1::webrtc_types::{DesktopSize, DesktopVector, ScreenId};
use remoting_host_s2::desktop_resizer::DesktopResizer;
use remoting_host_s2::linux::capture_stream_manager::CaptureStreamManager;

/// The methods of a `CaptureStream` that the resizer calls.
pub trait CaptureStreamResolution {
    /// The current resolution of the stream.
    fn resolution(&self) -> DesktopSize;

    /// Negotiates a new resolution. The stream uses interior mutability, so
    /// that a stream held through a weak pointer can be changed.
    fn set_resolution(&self, new_resolution: DesktopSize);
}

/// `PortalDesktopResizer`.
pub struct PortalDesktopResizer<'a, M>
where
    M: CaptureStreamManager + ?Sized,
{
    stream_manager: &'a M,
}

impl<'a, M> PortalDesktopResizer<'a, M>
where
    M: CaptureStreamManager + ?Sized,
{
    /// `stream_manager` must outlive the resizer.
    pub fn new(stream_manager: &'a M) -> Self {
        Self { stream_manager }
    }
}

impl<M> DesktopResizer for PortalDesktopResizer<'_, M>
where
    M: CaptureStreamManager + ?Sized,
    M::CaptureStream: CaptureStreamResolution,
{
    fn get_current_resolution(&mut self, screen_id: ScreenId) -> ScreenResolution {
        let Some(stream) = self.stream_manager.get_stream(screen_id).upgrade() else {
            return ScreenResolution::default();
        };
        // The DPI is the default until the platform reports one.
        ScreenResolution::new(
            stream.resolution(),
            DesktopVector::new(DEFAULT_DPI, DEFAULT_DPI),
        )
    }

    /// Only the preferred resolution is supported.
    fn get_supported_resolutions(
        &mut self,
        preferred: &ScreenResolution,
        _screen_id: ScreenId,
    ) -> Vec<ScreenResolution> {
        vec![*preferred]
    }

    fn set_resolution(&mut self, resolution: &ScreenResolution, screen_id: ScreenId) {
        // A stream that is not found is not an error the C++ reports to the
        // caller; the resize is skipped.
        let Some(stream) = self.stream_manager.get_stream(screen_id).upgrade() else {
            return;
        };
        // Only the default DPI is supported. A different DPI is accepted, and
        // the resolution is set regardless, as the C++ does after its warning.
        let dimensions = resolution.dimensions();
        stream.set_resolution(DesktopSize::new(dimensions.width(), dimensions.height()));
    }

    fn restore_resolution(&mut self, _original: &ScreenResolution, _screen_id: ScreenId) {}

    fn set_video_layout(&mut self, _layout: &VideoLayout) {}
}
