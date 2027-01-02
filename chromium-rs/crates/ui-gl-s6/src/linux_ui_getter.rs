// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/linux/linux_ui_getter.h` and `.cc`: the process-wide getter of the
//! Linux UI theme of a window.
//!
//! `aura::Window` and `ui::LinuxUiTheme` are not in this crate. The window is
//! passed as [`AuraWindow`] and the theme is returned as [`LinuxUiTheme`], and
//! their methods belong to the crates that have them.
//!
//! The C++ instance is a static pointer. Here it is a `thread_local!`, since a
//! `Weak` pointer to a trait object is not `Send`. Each thread has its own
//! instance, and the getter of a thread is set on that thread.
//!
//! The C++ constructor makes the object the instance, and the destructor clears
//! it if it is still the instance. A Rust object has no such constructor, so
//! [`LinuxUiGetterBase`] does both: create it for the getter, and keep it alive
//! as long as the getter.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `aura::Window`. Its methods are not in this crate.
pub trait AuraWindow {}

/// `ui::LinuxUiTheme`. Its methods are not in this crate.
pub trait LinuxUiTheme {}

/// `ui::LinuxUiGetter`.
pub trait LinuxUiGetter {
    /// Returns the theme of `window`, or `None` if there is none. `None` as
    /// the window stands for a null pointer.
    fn get_for_window(&self, window: Option<&dyn AuraWindow>) -> Option<&dyn LinuxUiTheme>;
}

thread_local! {
    /// `LinuxUiGetter::instance_`.
    static INSTANCE: RefCell<Option<Weak<dyn LinuxUiGetter>>> = const { RefCell::new(None) };
}

/// `LinuxUiGetter::instance()`: the getter of this thread, if one is set and
/// still alive.
pub fn instance() -> Option<Rc<dyn LinuxUiGetter>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// `LinuxUiGetter::set_instance(instance)`. `None` clears it.
pub fn set_instance(instance: Option<Weak<dyn LinuxUiGetter>>) {
    INSTANCE.with(|current| *current.borrow_mut() = instance);
}

/// The registration of a getter: its constructor sets the instance, and its
/// destructor clears the instance if it is still this getter.
pub struct LinuxUiGetterBase {
    this: Weak<dyn LinuxUiGetter>,
}

impl LinuxUiGetterBase {
    /// `LinuxUiGetter::LinuxUiGetter()`: makes `this` the instance. Tests reset
    /// the instance, so it is set again without a check.
    pub fn new(this: &Rc<dyn LinuxUiGetter>) -> Self {
        let this = Rc::downgrade(this);
        set_instance(Some(this.clone()));
        Self { this }
    }
}

impl Drop for LinuxUiGetterBase {
    /// `LinuxUiGetter::~LinuxUiGetter()`.
    fn drop(&mut self) {
        let removed = INSTANCE.with(|current| {
            let mut current = current.borrow_mut();
            let is_this = current
                .as_ref()
                .is_some_and(|instance| instance.ptr_eq(&self.this));
            if is_this {
                current.take()
            } else {
                None
            }
        });
        // Dropped after the borrow has ended.
        drop(removed);
    }
}

#[cfg(test)]
mod tests;
