// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the property functions of the move loop handler. The C++ file has
//! no unit test of its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ui_base_s1::class_property::PropertyHandler;
use ui_gfx_s1::geometry::vector2d::Vector2d;
use ui_gfx_s9::platform_window_properties::PlatformWindowProperties;

use super::*;

#[derive(Default)]
struct FakeWindow {
    properties: PropertyHandler,
}

impl PlatformWindowProperties for FakeWindow {
    fn properties(&self) -> &PropertyHandler {
        &self.properties
    }

    fn properties_mut(&mut self) -> &mut PropertyHandler {
        &mut self.properties
    }
}

#[derive(Default)]
struct FakeHandler {
    runs: Cell<u32>,
    ends: Cell<u32>,
}

impl WmMoveLoopHandler for FakeHandler {
    fn run_move_loop(&mut self, drag_offset: &Vector2d) -> bool {
        self.runs.set(self.runs.get() + 1);
        *drag_offset == Vector2d::new(3, 4)
    }

    fn end_move_loop(&mut self) {
        self.ends.set(self.ends.get() + 1);
    }
}

#[test]
fn handler_is_found_through_the_window_until_it_is_dropped() {
    let mut window = FakeWindow::default();
    assert!(get_wm_move_loop_handler(&window).is_none());

    let handler: Rc<RefCell<dyn WmMoveLoopHandler>> = Rc::new(RefCell::new(FakeHandler::default()));
    set_wm_move_loop_handler(&mut window, Some(&handler));
    let found = get_wm_move_loop_handler(&window).expect("the handler is set");
    assert!(found.borrow_mut().run_move_loop(&Vector2d::new(3, 4)));
    found.borrow_mut().end_move_loop();
    drop(found);

    drop(handler);
    assert!(get_wm_move_loop_handler(&window).is_none());
}
