// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The desktop capturer of the host. Ports `remoting/protocol/desktop_capturer.{h,cc}`.
//!
//! The C++ class is a wrapper over `webrtc::DesktopCapturer`. webrtc is not
//! ported, so its `Callback`, `SourceId` and `SharedMemoryFactory` are associated
//! types that an implementation chooses.

use chromium_base::time::TimeDelta;

/// A desktop capturer. Every method except `start` has an empty default, as in
/// the C++ class.
pub trait DesktopCapturer {
    /// `webrtc::DesktopCapturer::Callback`, which receives the captured frames.
    type Callback: ?Sized;
    /// `webrtc::DesktopCapturer::SourceId`.
    type SourceId: Copy;
    /// `webrtc::SharedMemoryFactory`.
    type SharedMemoryFactory: ?Sized;

    /// Starts capturing. The capturer owns `callback` from now on. The C++
    /// capturer keeps a pointer that the caller owns.
    fn start(&mut self, callback: Box<Self::Callback>);

    fn set_shared_memory_factory(&mut self, shared_memory_factory: Box<Self::SharedMemoryFactory>) {
        // The C++ default does nothing, and the factory is destroyed.
        drop(shared_memory_factory);
    }

    fn select_source(&mut self, _id: Self::SourceId) {}

    /// Captures one frame. The C++ method stays until the fake capturer, which
    /// schedules its own frames, no longer needs it.
    fn capture_frame(&mut self) {}

    fn set_max_frame_rate(&mut self, _max_frame_rate: u32) {}

    /// Pauses or unpauses the capturer.
    fn pause(&mut self, _pause: bool) {}

    /// Temporarily adjusts the capture rate to `capture_interval` for the next
    /// `duration`.
    fn boost_capture_rate(&mut self, _capture_interval: TimeDelta, _duration: TimeDelta) {}

    /// Returns the 64-bit `perfetto::Flow::Global` ID of the current frame, or 0
    /// if it is not set. Pull based capturers may assign the next ID at the
    /// start of a capture, so callers must read this value synchronously inside
    /// `Callback::OnCaptureResult()`.
    fn get_last_frame_trace_id(&self) -> u64 {
        0
    }
}
