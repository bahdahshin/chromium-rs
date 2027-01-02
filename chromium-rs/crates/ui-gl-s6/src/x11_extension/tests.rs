// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the property functions of the X11 extension. The C++ file has no
//! unit test of its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ui_base_s1::class_property::PropertyHandler;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;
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
struct FakeExtension {
    override_redirect: Cell<bool>,
}

impl X11Extension for FakeExtension {
    fn is_sync_extension_available(&self) -> bool {
        true
    }

    fn is_wm_tiling(&self) -> bool {
        false
    }

    fn on_complete_swap_after_resize(&mut self, _new_size: &Size) {}

    fn get_x_root_window_outer_bounds(&self) -> Rect {
        Rect::default()
    }

    fn lower_x_window(&mut self) {}

    fn set_override_redirect(&mut self, override_redirect: bool) {
        self.override_redirect.set(override_redirect);
    }

    fn can_reset_override_redirect(&self) -> bool {
        true
    }

    fn set_x11_extension_delegate(&mut self, _delegate: Option<Weak<dyn X11ExtensionDelegate>>) {}

    fn is_wm_sync_active_for_test(&mut self) -> bool {
        false
    }

    fn on_frame_type_changed(&mut self) {}
}

#[test]
fn window_without_extension_gives_none() {
    let window = FakeWindow::default();
    assert!(get_x11_extension(&window).is_none());
}

#[test]
fn extension_is_found_through_the_window_and_dropped_with_it() {
    let mut window = FakeWindow::default();
    let extension: Rc<RefCell<dyn X11Extension>> = Rc::new(RefCell::new(FakeExtension::default()));
    set_x11_extension(&mut window, Some(&extension));

    let found = get_x11_extension(&window).expect("the extension is set");
    assert!(Rc::ptr_eq(&found, &extension));
    found.borrow_mut().set_override_redirect(true);
    assert!(found.borrow().can_reset_override_redirect());

    // The window keeps no reference: the extension is gone when its owner is.
    drop(found);
    drop(extension);
    assert!(get_x11_extension(&window).is_none());
}

#[test]
fn setting_none_removes_the_extension() {
    let mut window = FakeWindow::default();
    let extension: Rc<RefCell<dyn X11Extension>> = Rc::new(RefCell::new(FakeExtension::default()));
    set_x11_extension(&mut window, Some(&extension));
    set_x11_extension(&mut window, None);
    assert!(get_x11_extension(&window).is_none());
}
