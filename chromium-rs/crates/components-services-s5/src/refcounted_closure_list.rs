// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/refcounted_closure_list.{h,cc}`.
//!
//! The C++ class is a `RefCountedDeleteOnSequence`, which posts its deletion to
//! a sequence. Here it is an `Rc`: the callbacks run when the last `Rc` is
//! dropped, on the thread that drops it. The sequence is not checked.

use std::cell::RefCell;
use std::rc::Rc;

/// `reporting::RefCountedClosureList`. Its completion callbacks run, in the order
/// of registration, when the last reference is dropped.
pub struct RefCountedClosureList {
    /// The registered callbacks. They are taken out before they run.
    callbacks: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl RefCountedClosureList {
    /// Creates a list that no callback is registered in yet.
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            callbacks: RefCell::new(Vec::new()),
        })
    }

    /// `RegisterCompletionCallback`. The callback must be set (`CHECK(callback)`).
    pub fn register_completion_callback(&self, callback: Option<Box<dyn FnOnce()>>) {
        let Some(callback) = callback else {
            panic!("CHECK failed: callback");
        };
        self.callbacks.borrow_mut().push(callback);
    }
}

impl Drop for RefCountedClosureList {
    /// `~RefCountedClosureList`: sends the notification to all registered
    /// callbacks. The borrow is released before each callback runs.
    fn drop(&mut self) {
        let callbacks = std::mem::take(self.callbacks.get_mut());
        for callback in callbacks {
            callback();
        }
    }
}
