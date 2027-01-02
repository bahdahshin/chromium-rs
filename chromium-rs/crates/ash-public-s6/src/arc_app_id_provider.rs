// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/arc_app_id_provider.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::singleton;

/// `ash::ArcAppIdProvider`.
pub trait ArcAppIdProvider {
    /// Returns the app id of the ARC package `package_name`.
    fn get_app_id_by_package_name(&self, package_name: &str) -> String;
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn ArcAppIdProvider>>> = const { RefCell::new(None) };
}

/// `ArcAppIdProvider::Get()`: the global provider, or `None` when there is none.
pub fn get() -> Option<Rc<dyn ArcAppIdProvider>> {
    singleton::get(&INSTANCE)
}

/// `ArcAppIdProvider::ArcAppIdProvider()`: makes `instance` the global one.
/// The slot holds a `Weak`, so the destructor's reset is the drop of
/// `instance`.
pub fn set_instance(instance: &Rc<dyn ArcAppIdProvider>) {
    let registered = singleton::register(&INSTANCE, instance);
    debug_assert!(registered, "ArcAppIdProvider: an instance exists");
}
