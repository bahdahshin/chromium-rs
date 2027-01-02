// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/gesture_detection/scale_gesture_listeners.h` and `.cc`: the
//! listener of scale gestures.

use ui_events_s1::gesture_listeners::MotionEvent;

/// `ui::ScaleGestureDetector`. The detector is in no crate, and the listener
/// only passes it on, so it is a marker trait.
pub trait ScaleGestureDetector {}

/// `ui::ScaleGestureListener`: the client of a scale gesture detector.
pub trait ScaleGestureListener {
    /// Called when the scale changes. Returns true if the event was handled.
    fn on_scale(&mut self, detector: &dyn ScaleGestureDetector, e: &dyn MotionEvent) -> bool;

    /// Called when a scale gesture begins. Returns true to continue.
    fn on_scale_begin(&mut self, detector: &dyn ScaleGestureDetector, e: &dyn MotionEvent) -> bool;

    /// Called when a scale gesture ends.
    fn on_scale_end(&mut self, detector: &dyn ScaleGestureDetector, e: &dyn MotionEvent);
}

/// `ui::SimpleScaleGestureListener`: does nothing, so that a client can listen
/// to a subset of the scale events. `on_scale` returns false, and
/// `on_scale_begin` returns true.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SimpleScaleGestureListener;

impl ScaleGestureListener for SimpleScaleGestureListener {
    fn on_scale(&mut self, _detector: &dyn ScaleGestureDetector, _e: &dyn MotionEvent) -> bool {
        false
    }

    fn on_scale_begin(
        &mut self,
        _detector: &dyn ScaleGestureDetector,
        _e: &dyn MotionEvent,
    ) -> bool {
        true
    }

    fn on_scale_end(&mut self, _detector: &dyn ScaleGestureDetector, _e: &dyn MotionEvent) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Detector;
    impl ScaleGestureDetector for Detector {}

    struct Motion;
    impl MotionEvent for Motion {}

    #[test]
    fn simple_listener_defaults() {
        let mut listener = SimpleScaleGestureListener;
        assert!(!listener.on_scale(&Detector, &Motion));
        assert!(listener.on_scale_begin(&Detector, &Motion));
        listener.on_scale_end(&Detector, &Motion);
    }
}
