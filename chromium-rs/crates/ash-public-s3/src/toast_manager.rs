// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/system/toast_manager.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::stand_ins::{ScopedToastPause, ToastData};

/// The public interface to show toasts.
///
/// `pause` and `resume` are called only by `ScopedToastPause`, which is
/// a friend in C++. Rust cannot restrict them, so the callers must be careful.
pub trait ToastManager {
    /// Shows a toast. Toasts that come after it are queued, and are shown one
    /// by one.
    fn show(&self, data: Box<dyn ToastData>);

    /// Cancels the toast with the id `id`.
    fn cancel(&self, id: &str);

    /// Requests focus on the button of the active toast. Returns false if
    /// the button did not take focus.
    fn request_focus_on_active_toast_button(&self, id: &str) -> bool;

    /// Whether the toast with the id `id` is shown.
    fn is_toast_shown(&self, id: &str) -> bool;

    /// Whether the toast `id` has a button that is focused. It is false when
    /// the toast is not shown, or has no button, or the button is not focused.
    fn is_toast_button_focused(&self, id: &str) -> bool;

    /// Creates a `ScopedToastPause`.
    fn create_scoped_pause(&self) -> Box<dyn ScopedToastPause>;

    /// Stops all toasts from showing until `resume` is called.
    fn pause(&self);

    /// Lets toasts show again after `pause`.
    fn resume(&self);
}

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn ToastManager>>> = const { RefCell::new(None) };
}

/// `ToastManager::Get()`: the registered instance, if any.
pub fn get() -> Option<Rc<dyn ToastManager>> {
    INSTANCE.with(|slot| slot.borrow().as_ref().and_then(Weak::upgrade))
}

/// The C++ constructor: makes `instance` the one that `get()` returns.
pub fn register(instance: &Rc<dyn ToastManager>) {
    INSTANCE.with(|slot| {
        let mut slot = slot.borrow_mut();
        debug_assert!(!slot.as_ref().is_some_and(|w| w.strong_count() > 0));
        *slot = Some(Rc::downgrade(instance));
    });
}

/// The C++ destructor: clears `get()`, which must return `instance`.
pub fn unregister(instance: &Rc<dyn ToastManager>) {
    INSTANCE.with(|slot| {
        let mut slot = slot.borrow_mut();
        debug_assert!(slot
            .as_ref()
            .is_some_and(|w| std::ptr::addr_eq(w.as_ptr(), Rc::as_ptr(instance))));
        *slot = None;
    });
}
