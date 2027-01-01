// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/events/gesture_detection/gesture_listeners.h` and `.cc`.

/// Stand-in for `ui::MotionEvent` (ui/events/gesture_detection/motion_event.h),
/// which no crate has yet. The listeners only pass events on, so the trait has
/// no methods here. The real class supplies them when it is ported.
pub trait MotionEvent {}

/// `ui::GestureListener`: client through which `GestureDetector` signals
/// gesture detection.
pub trait GestureListener {
    fn on_down(&mut self, e: &dyn MotionEvent, tap_down_count: i32) -> bool;
    fn on_show_press(&mut self, e: &dyn MotionEvent);
    fn on_single_tap_up(&mut self, e: &dyn MotionEvent, tap_count: i32) -> bool;
    fn on_short_press(&mut self, e: &dyn MotionEvent);
    fn on_long_press(&mut self, e: &dyn MotionEvent);
    /// Returns true if the scroll was accepted. Returning false before a
    /// scroll has started leaves the detector out of scrolling state
    /// (preventing flings) until a subsequent on_scroll() returns true.
    fn on_scroll(
        &mut self,
        e1: &dyn MotionEvent,
        e2: &dyn MotionEvent,
        secondary_pointer_down: &dyn MotionEvent,
        distance_x: f32,
        distance_y: f32,
    ) -> bool;
    fn on_fling(
        &mut self,
        e1: &dyn MotionEvent,
        e2: &dyn MotionEvent,
        velocity_x: f32,
        velocity_y: f32,
    ) -> bool;
    /// Added for Chromium (Aura).
    fn on_swipe(
        &mut self,
        e1: &dyn MotionEvent,
        e2: &dyn MotionEvent,
        velocity_x: f32,
        velocity_y: f32,
    ) -> bool;
    fn on_two_finger_tap(&mut self, e1: &dyn MotionEvent, e2: &dyn MotionEvent) -> bool;
    fn on_tap_cancel(&mut self, e: &dyn MotionEvent);
}

/// `ui::DoubleTapListener`: client through which `GestureDetector` signals
/// double-tap detection.
pub trait DoubleTapListener {
    fn on_single_tap_confirmed(&mut self, e: &dyn MotionEvent) -> bool;
    fn on_double_tap(&mut self, e: &dyn MotionEvent) -> bool;
    fn on_double_tap_event(&mut self, e: &dyn MotionEvent) -> bool;
}

/// `ui::SimpleGestureListener`: a convenience class to extend when you only
/// want to listen for a subset of all the gestures. It implements all methods
/// of `GestureListener` and `DoubleTapListener`, does nothing, and returns
/// false for all applicable methods.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SimpleGestureListener;

impl GestureListener for SimpleGestureListener {
    fn on_down(&mut self, _e: &dyn MotionEvent, _tap_down_count: i32) -> bool {
        false
    }

    fn on_show_press(&mut self, _e: &dyn MotionEvent) {}

    fn on_single_tap_up(&mut self, _e: &dyn MotionEvent, _repeat_count: i32) -> bool {
        false
    }

    fn on_short_press(&mut self, _e: &dyn MotionEvent) {}

    fn on_long_press(&mut self, _e: &dyn MotionEvent) {}

    fn on_scroll(
        &mut self,
        _e1: &dyn MotionEvent,
        _e2: &dyn MotionEvent,
        _secondary_pointer_down: &dyn MotionEvent,
        _distance_x: f32,
        _distance_y: f32,
    ) -> bool {
        false
    }

    fn on_fling(
        &mut self,
        _e1: &dyn MotionEvent,
        _e2: &dyn MotionEvent,
        _velocity_x: f32,
        _velocity_y: f32,
    ) -> bool {
        false
    }

    fn on_swipe(
        &mut self,
        _e1: &dyn MotionEvent,
        _e2: &dyn MotionEvent,
        _velocity_x: f32,
        _velocity_y: f32,
    ) -> bool {
        false
    }

    fn on_two_finger_tap(&mut self, _e1: &dyn MotionEvent, _e2: &dyn MotionEvent) -> bool {
        false
    }

    fn on_tap_cancel(&mut self, _e: &dyn MotionEvent) {}
}

impl DoubleTapListener for SimpleGestureListener {
    fn on_single_tap_confirmed(&mut self, _e: &dyn MotionEvent) -> bool {
        false
    }

    fn on_double_tap(&mut self, _e: &dyn MotionEvent) -> bool {
        false
    }

    fn on_double_tap_event(&mut self, _e: &dyn MotionEvent) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeEvent;
    impl MotionEvent for FakeEvent {}

    #[test]
    fn simple_listener_returns_false_for_every_callback() {
        let mut listener = SimpleGestureListener;
        let e = FakeEvent;
        assert!(!listener.on_down(&e, 1));
        listener.on_show_press(&e);
        assert!(!listener.on_single_tap_up(&e, 2));
        listener.on_short_press(&e);
        listener.on_long_press(&e);
        assert!(!listener.on_scroll(&e, &e, &e, 1.0, -1.0));
        assert!(!listener.on_fling(&e, &e, 2.0, 3.0));
        assert!(!listener.on_swipe(&e, &e, 2.0, 3.0));
        assert!(!listener.on_two_finger_tap(&e, &e));
        listener.on_tap_cancel(&e);
        assert!(!listener.on_single_tap_confirmed(&e));
        assert!(!listener.on_double_tap(&e));
        assert!(!listener.on_double_tap_event(&e));
    }

    #[test]
    fn simple_listener_can_be_used_as_either_listener() {
        fn takes_gesture(_l: &mut dyn GestureListener) {}
        fn takes_double_tap(_l: &mut dyn DoubleTapListener) {}
        let mut listener = SimpleGestureListener;
        takes_gesture(&mut listener);
        takes_double_tap(&mut listener);
    }
}
