// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `tab_drag_target.rs`. The C++ header has no unit test.

use std::cell::Cell;

use ui_gfx_s1::geometry::Point;

use crate::tab_drag_target::{TabDragController, TabDragTarget};

struct FakeController {
    detached: Cell<i32>,
}

impl TabDragController for FakeController {
    type TabModel = i32;
    type DragSession = ();
    type ContextId = u32;

    fn detach_tab_at_for_insertion(&mut self, drag_idx: i32) -> Box<i32> {
        self.detached.set(drag_idx);
        Box::new(drag_idx)
    }

    fn get_session_data(&self) -> &() {
        &()
    }

    fn get_attached_context(&self) -> Option<u32> {
        Some(9)
    }
}

/// A target that attaches to context 9 and accepts drops.
#[derive(Default)]
struct FakeTarget {
    entered: bool,
}

impl TabDragTarget for FakeTarget {
    type Controller = FakeController;
    type Subscription = ();

    fn on_tab_drag_entered(&mut self) {
        self.entered = true;
    }

    fn on_tab_drag_updated(
        &mut self,
        _controller: &mut FakeController,
        _point: Point,
    ) -> Option<u32> {
        Some(9)
    }

    fn on_tab_drag_exited(&mut self, _point: Point) {
        self.entered = false;
    }

    fn on_tab_drag_ended(&mut self) {}

    fn can_drop_tab(&mut self) -> bool {
        true
    }

    fn handle_tab_drop(&mut self, controller: &mut FakeController) {
        controller.detach_tab_at_for_insertion(2);
    }

    fn register_will_destroy_callback(&mut self, _callback: Box<dyn FnOnce()>) {}
}

#[test]
fn a_drop_detaches_the_tab_the_controller_names() {
    let mut controller = FakeController {
        detached: Cell::new(-1),
    };
    let mut target = FakeTarget::default();
    target.on_tab_drag_entered();
    assert!(target.entered);
    assert_eq!(
        target.on_tab_drag_updated(&mut controller, Point::default()),
        Some(9)
    );
    assert!(target.can_drop_tab());
    target.handle_tab_drop(&mut controller);
    assert_eq!(controller.detached.get(), 2);
    assert_eq!(controller.get_attached_context(), Some(9));
    target.on_tab_drag_exited(Point::default());
    assert!(!target.entered);
}
