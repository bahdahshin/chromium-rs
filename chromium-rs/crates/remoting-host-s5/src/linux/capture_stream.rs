// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/capture_stream.h`: the interface of a capture
//! stream for one logical monitor. The implementation uses PipeWire and is not
//! in this slice, so the class is the trait [`CaptureStream`].
//!
//! The webrtc types that the interface uses are associated types: the shared
//! memory factory, the callback that receives frames, and the mouse cursor.
//! Their own crates, if any, implement them.
//!
//! Differences from the C++:
//! - `SetPipeWireStream()` without a file descriptor is the default method
//!   `set_pipewire_stream_default()`, which passes `INVALID_PIPEWIRE_FD`.
//!   `webrtc::kInvalidPipeWireFd` is not in the source tree, so its value
//!   (-1) is not compared with the webrtc header.
//! - `GetWeakPtr()` is not ported. A Rust value does not have a weak pointer
//!   to itself; the streams are held in an `Rc`, and the caller makes the
//!   `Weak` from that.
//! - `resolution()` returns the size by value, since `DesktopSize` is a small
//!   copyable type.

use std::rc::{Rc, Weak};

use chromium_base::observers::Subscription;
use remoting_host_s1::webrtc_types::{DesktopSize, DesktopVector, ScreenId};

/// `webrtc::kInvalidPipeWireFd`, as passed when there is no file descriptor.
pub const INVALID_PIPEWIRE_FD: i32 = -1;

/// `CaptureStream::CursorObserver`: told when the cursor changes. Both methods
/// do nothing by default, as the C++ ones do.
pub trait CursorObserver<S: ?Sized> {
    /// Called when the cursor shape changes.
    fn on_cursor_shape_changed(&self, _stream: &S) {}

    /// Called when the cursor position changes.
    fn on_cursor_position_changed(&self, _stream: &S) {}
}

/// `CaptureStream`: wraps a capture stream that represents a logical monitor.
pub trait CaptureStream {
    /// `webrtc::SharedMemoryFactory`: creates the shared memory of the frames.
    type SharedMemoryFactory: ?Sized;

    /// `webrtc::DesktopCapturer::Callback`: receives each frame.
    type Callback: ?Sized;

    /// `webrtc::MouseCursor`: the shape of the cursor.
    type MouseCursor;

    /// Specifies the PipeWire node to capture from, and the resolution to
    /// negotiate. The node should provide the mouse cursor as metadata.
    /// `mapping_id` is an opaque ID that the remote desktop API may give, to
    /// match the monitor to its input region. It may be empty.
    /// `pipewire_fd` is used to talk to the PipeWire instance.
    fn set_pipewire_stream(
        &mut self,
        pipewire_node: u32,
        initial_resolution: DesktopSize,
        mapping_id: &str,
        pipewire_fd: i32,
    );

    /// `SetPipeWireStream()` without a file descriptor: connects to the default
    /// PipeWire instance.
    fn set_pipewire_stream_default(
        &mut self,
        pipewire_node: u32,
        initial_resolution: DesktopSize,
        mapping_id: &str,
    ) {
        self.set_pipewire_stream(
            pipewire_node,
            initial_resolution,
            mapping_id,
            INVALID_PIPEWIRE_FD,
        );
    }

    /// Starts capturing the video stream. The virtual monitor is not created
    /// until this is called. Can be called before `set_callback()`, and again
    /// after `stop_video_capture()`. Does nothing if capturing has started.
    fn start_video_capture(&mut self);

    /// Stops capturing the video stream. The virtual monitor stays. Does
    /// nothing if capturing has not started.
    fn stop_video_capture(&mut self);

    /// Sets the callback that receives each new frame. If capturing has
    /// started, the callback is called at once with the last frame. A dead
    /// callback is not called.
    fn set_callback(&mut self, callback: Weak<Self::Callback>);

    /// Sets whether the damage region is used. It is used by default.
    fn set_use_damage_region(&mut self, use_damage_region: bool);

    /// Negotiates a new resolution with PipeWire. A virtual monitor is resized
    /// to match.
    fn set_resolution(&mut self, new_resolution: DesktopSize);

    /// Sets the maximum rate at which new frames are delivered.
    fn set_max_frame_rate(&mut self, frame_rate: u32);

    /// Sets the shared memory factory that creates the frames.
    fn set_shared_memory_factory(&mut self, shared_memory_factory: Box<Self::SharedMemoryFactory>);

    /// Returns the most recent cursor shape, if one was received since the last
    /// call. Returns `None` otherwise, so a shape is returned once per change.
    fn capture_cursor(&mut self) -> Option<Box<Self::MouseCursor>>;

    /// Returns a copy of the most recent cursor position from PipeWire, if any.
    fn capture_cursor_position(&self) -> Option<DesktopVector>;

    /// Adds a cursor observer. Dropping the returned subscription removes it.
    fn add_cursor_observer(&mut self, observer: Rc<dyn CursorObserver<Self>>) -> Subscription
    where
        Self: 'static;

    /// The mapping ID that was set with `set_pipewire_stream()`.
    fn mapping_id(&self) -> &str;

    /// The current resolution.
    fn resolution(&self) -> DesktopSize;

    /// Sets the screen ID of the stream.
    fn set_screen_id(&mut self, screen_id: ScreenId);

    /// The screen ID of the stream.
    fn screen_id(&self) -> ScreenId;
}
