// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/video_stream.h`.

use std::rc::Rc;

use chromium_base::time::TimeDelta;

use crate::input_event_timestamps::InputEventTimestampsSource;

/// A running video stream of a session. `ScreenId` is `i64`, as in the
/// `remoting-base-s2` port.
pub trait VideoStream {
    /// Sets event timestamps source to be used for the video stream.
    fn set_event_timestamps_source(
        &mut self,
        event_timestamps_source: Rc<dyn InputEventTimestampsSource>,
    );

    /// Pauses or resumes scheduling of frame captures. Pausing/resuming captures
    /// only affects capture scheduling and does not stop/start the capturer.
    fn pause(&mut self, pause: bool);

    /// Selects the current desktop display (if multiple displays).
    fn select_source(&mut self, id: i64);

    /// Sets the target/max video framerate for the host.
    fn set_target_framerate(&mut self, framerate: i32);

    /// Allows the owner of the stream to request a different `capture_interval`
    /// for the specified `boost_duration`. After `boost_duration` has elapsed,
    /// the capture rate returns to normal. The default does nothing, as in C++.
    fn boost_framerate(&mut self, capture_interval: TimeDelta, boost_duration: TimeDelta) {
        let _ = (capture_interval, boost_duration);
    }
}
