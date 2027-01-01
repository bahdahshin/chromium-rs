// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/oobe_dialog_util.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use ui_gfx_s1::geometry::Size;

use crate::singleton;

/// `ash::OobeDialogUtil`.
pub trait OobeDialogUtil {
    /// Returns the shadow elevation of the OOBE dialog.
    fn get_shadow_elevation(&self) -> i32;

    /// Returns the corner radius of the OOBE dialog.
    fn get_corner_radius(&self) -> i32;

    /// Returns the size of the OOBE dialog in a host of `host_size`.
    fn calculate_dialog_size(
        &self,
        host_size: Size,
        shelf_height: i32,
        is_horizontal: bool,
    ) -> Size;
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn OobeDialogUtil>>> = const { RefCell::new(None) };
}

/// `OobeDialogUtil::Get()`. The C++ code has `CHECK_DEREF`, so this panics
/// when there is no instance.
///
/// # Panics
///
/// Panics when no `OobeDialogUtil` is alive.
pub fn get() -> Rc<dyn OobeDialogUtil> {
    match singleton::get(&INSTANCE) {
        Some(instance) => instance,
        None => panic!("OobeDialogUtil::Get: no instance"),
    }
}

/// `OobeDialogUtil::OobeDialogUtil()`: makes `instance` the global one. The C++
/// code has `CHECK_EQ(g_instance, nullptr)`.
///
/// # Panics
///
/// Panics when another instance is alive.
pub fn set_instance(instance: &Rc<dyn OobeDialogUtil>) {
    assert!(
        singleton::register(&INSTANCE, instance),
        "OobeDialogUtil: an instance exists"
    );
}
