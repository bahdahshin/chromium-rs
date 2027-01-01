// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base/metrics/user_metrics` that these files use: recording a
//! computed user action with its time, and the action callbacks.
//!
//! The C++ callbacks are one list for the process, and actions recorded on
//! another thread are posted to the thread of the task runner. Here the list
//! is per thread, and the actions are delivered on the thread that records
//! them. Each thread therefore has its own callbacks, as the tests need.

use chromium_base::time::TimeTicks;
use std::cell::RefCell;
use std::rc::Rc;

/// An `ActionCallback`: receives the action name and the time of the action.
pub type ActionCallback = Rc<dyn Fn(&str, TimeTicks)>;

thread_local! {
    static CALLBACKS: RefCell<Vec<ActionCallback>> = const { RefCell::new(Vec::new()) };
}

/// `base::AddActionCallback`.
pub fn add_action_callback(callback: ActionCallback) {
    CALLBACKS.with(|callbacks| callbacks.borrow_mut().push(callback));
}

/// `base::RemoveActionCallback`: removes the first callback that is the same
/// `Rc` as `callback`, if there is one.
pub fn remove_action_callback(callback: &ActionCallback) {
    let removed = CALLBACKS.with(|callbacks| {
        let mut callbacks = callbacks.borrow_mut();
        let index = callbacks
            .iter()
            .position(|existing| Rc::ptr_eq(existing, callback))?;
        Some(callbacks.remove(index))
    });
    // The callback is dropped outside the borrow, as its drop can run code.
    drop(removed);
}

/// `base::RecordComputedActionAt`: calls every callback with the action and
/// its time, in the order in which the callbacks were added. The callbacks run
/// on a copy of the list, so a callback may add or remove callbacks.
pub fn record_computed_action_at(action: &str, action_time: TimeTicks) {
    let callbacks: Vec<ActionCallback> = CALLBACKS.with(|callbacks| callbacks.borrow().clone());
    for callback in &callbacks {
        (callback.as_ref())(action, action_time);
    }
}
