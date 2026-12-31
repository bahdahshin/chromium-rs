// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/fractional_input_filter.{h,cc}`.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_proto::remoting::proto::event::{KeyEvent, MouseEvent, TextEvent, TouchEvent};
use remoting_base_s2::protocol::input_stub::InputStub;
use remoting_protocol_s1::coordinate_converter::CoordinateConverter;
use remoting_protocol_s1::input_filter::InputFilter;

/// Filter which modifies each event's x,y values based on any fractional
/// coordinates in the event. Events without fractional coordinates are passed
/// through unmodified. The computed x,y values are suitable to be passed
/// directly to the InputInjector.
///
/// Absolute mouse events without a fractional coordinate are dropped, and so
/// are mouse events that have both a fractional coordinate and relative
/// deltas. A mouse event whose fractional coordinate cannot be converted is
/// dropped too. A touch event is dropped as a whole when one of its points
/// cannot be converted.
pub struct FractionalInputFilter<'a> {
    /// The C++ `InputFilter` base: forwards to the input stub.
    filter: InputFilter,
    converter: &'a CoordinateConverter,
}

impl<'a> FractionalInputFilter<'a> {
    /// `input_stub` receives the filtered events. `converter` must outlive the
    /// filter.
    pub fn new(
        input_stub: Weak<RefCell<dyn InputStub>>,
        converter: &'a CoordinateConverter,
    ) -> Self {
        Self {
            filter: InputFilter::new(Some(input_stub)),
            converter,
        }
    }
}

impl InputStub for FractionalInputFilter<'_> {
    fn inject_key_event(&mut self, event: &KeyEvent) {
        self.filter.inject_key_event(event);
    }

    fn inject_text_event(&mut self, event: &TextEvent) {
        self.filter.inject_text_event(event);
    }

    fn inject_mouse_event(&mut self, event: &MouseEvent) {
        let Some(fractional) = event.fractional_coordinate.as_ref() else {
            if event.x.is_some() || event.y.is_some() {
                // Drop absolute mouse events that lack fractional coordinates.
                // In multi-stream mode, absolute positioning requires a
                // screen_id to scale and clamp to the correct display. Legacy
                // absolute coordinates lack a screen_id, and there is no
                // fallback geometry to clamp against.
                return;
            }
            self.filter.inject_mouse_event(event);
            return;
        };
        if event.delta_x.is_some() || event.delta_y.is_some() {
            // Drop mouse events that contain both fractional coordinates and
            // relative deltas, as absolute and relative mouse modes are mutually
            // exclusive.
            return;
        }
        if let Some((x, y)) = self.converter.to_global_absolute_coordinate(fractional) {
            let mut new_event = event.clone();
            new_event.x = Some(x);
            new_event.y = Some(y);
            self.filter.inject_mouse_event(&new_event);
        }
    }

    fn inject_touch_event(&mut self, event: &TouchEvent) {
        for touch_point in &event.touch_points {
            if touch_point.fractional_coordinate.is_none()
                && (touch_point.x.is_some() || touch_point.y.is_some())
            {
                // Drop absolute touch events that lack fractional coordinates,
                // as they lack a screen_id and cannot be safely scaled or
                // clamped.
                return;
            }
        }
        // Copy the event, so that it can be mutated.
        let mut new_event = event.clone();
        for touch_point in &mut new_event.touch_points {
            let Some(fractional) = touch_point.fractional_coordinate.as_ref() else {
                continue;
            };
            let Some((x, y)) = self.converter.to_global_absolute_coordinate(fractional) else {
                // A fractional coordinate was found, but the calculation
                // failed, so drop the event completely.
                return;
            };
            // The C++ sets float fields from the integer result.
            touch_point.x = Some(x as f32);
            touch_point.y = Some(y as f32);
        }
        self.filter.inject_touch_event(&new_event);
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromium_proto::remoting::proto::control::{VideoLayout, VideoTrackLayout};
    use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;
    use chromium_proto::remoting::proto::event::TouchEventPoint;

    use super::*;

    /// A screen of the layout: `(id, x, y, width, height)`.
    struct Screen {
        id: i64,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    }

    //  o--------------+
    //  | screen_id 1  |
    //  | 200x100      |
    //  +--------------+------------------+
    //                 | screen_id 2      |
    //                 | 300x200          |
    //                 |                  |
    //                 +------------------+
    const SIMPLE_LAYOUT: [Screen; 2] = [
        Screen {
            id: 1,
            x: 0,
            y: 0,
            width: 200,
            height: 100,
        },
        Screen {
            id: 2,
            x: 200,
            y: 100,
            width: 300,
            height: 200,
        },
    ];

    fn build_layout(screens: &[Screen]) -> VideoLayout {
        VideoLayout {
            video_track: screens
                .iter()
                .map(|screen| VideoTrackLayout {
                    screen_id: Some(screen.id),
                    position_x: Some(screen.x),
                    position_y: Some(screen.y),
                    width: Some(screen.width),
                    height: Some(screen.height),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// `id` of 0 means no screen_id.
    fn build_fractional_coordinates(id: i64, x: f32, y: f32) -> FractionalCoordinate {
        FractionalCoordinate {
            screen_id: if id != 0 { Some(id) } else { None },
            x: Some(x),
            y: Some(y),
            ..Default::default()
        }
    }

    fn mouse_move_event(id: i64, x: f32, y: f32) -> MouseEvent {
        MouseEvent {
            fractional_coordinate: Some(build_fractional_coordinates(id, x, y)),
            ..Default::default()
        }
    }

    /// Records the events that reach it.
    #[derive(Default)]
    struct MockInputStub {
        mouse: Vec<MouseEvent>,
        touch: Vec<TouchEvent>,
    }

    impl InputStub for MockInputStub {
        fn inject_key_event(&mut self, _event: &KeyEvent) {}
        fn inject_text_event(&mut self, _event: &TextEvent) {}
        fn inject_mouse_event(&mut self, event: &MouseEvent) {
            self.mouse.push(event.clone());
        }
        fn inject_touch_event(&mut self, event: &TouchEvent) {
            self.touch.push(event.clone());
        }
    }

    /// The fixture of the C++ test: a stub, a converter and a filter.
    struct Fixture {
        stub: Rc<RefCell<MockInputStub>>,
        converter: CoordinateConverter,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                stub: Rc::new(RefCell::new(MockInputStub::default())),
                converter: CoordinateConverter::new(),
            }
        }

        fn set_layout(&mut self, screens: &[Screen]) {
            self.converter.set_video_layout(build_layout(screens));
        }

        /// Runs `f` with a filter that forwards to the stub.
        fn with_filter(&self, f: impl FnOnce(&mut FractionalInputFilter<'_>)) {
            let stub: Rc<RefCell<dyn InputStub>> = self.stub.clone();
            let mut filter = FractionalInputFilter::new(Rc::downgrade(&stub), &self.converter);
            f(&mut filter);
        }
    }

    #[test]
    fn mouse_event_calculation() {
        let mut fixture = Fixture::new();
        fixture.set_layout(&SIMPLE_LAYOUT);
        fixture.with_filter(|filter| filter.inject_mouse_event(&mouse_move_event(2, 0.5, 0.5)));
        let stub = fixture.stub.borrow();
        assert_eq!(stub.mouse.len(), 1);
        assert_eq!(stub.mouse[0].x, Some(350));
        assert_eq!(stub.mouse[0].y, Some(200));
    }

    #[test]
    fn mouse_event_relative_is_passed_through() {
        let fixture = Fixture::new();
        let event = MouseEvent {
            delta_x: Some(42),
            delta_y: Some(99),
            ..Default::default()
        };
        fixture.with_filter(|filter| filter.inject_mouse_event(&event));
        let stub = fixture.stub.borrow();
        assert_eq!(stub.mouse, vec![event]);
    }

    #[test]
    fn mouse_event_invalid_screen_is_dropped() {
        let mut fixture = Fixture::new();
        fixture.set_layout(&SIMPLE_LAYOUT);
        fixture.with_filter(|filter| filter.inject_mouse_event(&mouse_move_event(9, 0.5, 0.5)));
        assert!(fixture.stub.borrow().mouse.is_empty());
    }

    #[test]
    fn touch_event_calculation() {
        let mut fixture = Fixture::new();
        fixture.set_layout(&SIMPLE_LAYOUT);
        let event = TouchEvent {
            touch_points: vec![
                TouchEventPoint {
                    fractional_coordinate: Some(build_fractional_coordinates(1, 0.5, 0.5)),
                    ..Default::default()
                },
                TouchEventPoint {
                    fractional_coordinate: Some(build_fractional_coordinates(2, 0.5, 0.5)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut expected = event.clone();
        expected.touch_points[0].x = Some(100.0);
        expected.touch_points[0].y = Some(50.0);
        expected.touch_points[1].x = Some(350.0);
        expected.touch_points[1].y = Some(200.0);
        fixture.with_filter(|filter| filter.inject_touch_event(&event));
        assert_eq!(fixture.stub.borrow().touch, vec![expected]);
    }

    #[test]
    fn touch_event_invalid_screen_is_dropped() {
        let mut fixture = Fixture::new();
        fixture.set_layout(&SIMPLE_LAYOUT);
        let event = TouchEvent {
            touch_points: vec![
                TouchEventPoint {
                    fractional_coordinate: Some(build_fractional_coordinates(1, 0.5, 0.5)),
                    ..Default::default()
                },
                TouchEventPoint {
                    fractional_coordinate: Some(build_fractional_coordinates(9, 0.5, 0.5)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        fixture.with_filter(|filter| filter.inject_touch_event(&event));
        assert!(fixture.stub.borrow().touch.is_empty());
    }

    #[test]
    fn event_with_no_screen_id_is_dropped() {
        let mut fixture = Fixture::new();
        fixture.set_layout(&SIMPLE_LAYOUT);
        fixture.with_filter(|filter| filter.inject_mouse_event(&mouse_move_event(0, 0.5, 0.5)));
        assert!(fixture.stub.borrow().mouse.is_empty());
    }

    #[test]
    fn mouse_event_with_both_fractional_and_relative_is_dropped() {
        let mut fixture = Fixture::new();
        fixture.set_layout(&SIMPLE_LAYOUT);
        let mut event = mouse_move_event(2, 0.5, 0.5);
        event.delta_x = Some(10);
        event.delta_y = Some(20);
        fixture.with_filter(|filter| filter.inject_mouse_event(&event));
        assert!(fixture.stub.borrow().mouse.is_empty());
    }
}
