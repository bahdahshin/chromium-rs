// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The monitor of the mouse cursor. Ports
//! `remoting/protocol/mouse_cursor_monitor.h`.
//!
//! `webrtc::MouseCursor` is not ported, so the cursor type is a type parameter.

use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;

/// The callback of a [`MouseCursorMonitor`]. Both methods have empty defaults,
/// as in the C++ class.
pub trait MouseCursorCallback<Cursor: ?Sized> {
    /// Called when the cursor shape has changed.
    fn on_mouse_cursor(&mut self, cursor: Box<Cursor>) {
        // The C++ default does nothing, and the cursor is destroyed.
        drop(cursor);
    }

    /// Called when the cursor position has changed. See the comment in
    /// `remoting/proto/coordinates.proto`.
    fn on_mouse_cursor_fractional_position(&mut self, _fractional_position: &FractionalCoordinate) {
    }
}

pub trait MouseCursorMonitor {
    /// The cursor type, `webrtc::MouseCursor`.
    type Cursor: ?Sized;

    /// Initializes the monitor with `callback`. The monitor owns the callback
    /// until it is destroyed. The C++ monitor keeps a pointer that must stay valid
    /// until the capturer is destroyed.
    fn init(&mut self, callback: Box<dyn MouseCursorCallback<Self::Cursor>>);

    /// Sets the preferred interval between two cursor captures. Not every
    /// implementation honours it: one may keep its own capture frequency, or use
    /// a push model that does not poll.
    fn set_preferred_capture_interval(&mut self, interval: TimeDelta);
}
