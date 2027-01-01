// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/utility/utility_thread.h` and `.cc`.
//!
//! `ChildThread` is the base class of `UtilityThread`. No crate has it yet, and
//! the code of this file does not call any of its methods, so it is a marker
//! trait here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `content::ChildThread`: the base of [`UtilityThread`]. Nothing of it is used by
/// the code of this file.
pub trait ChildThread {}

/// `content::UtilityThread`: the one utility thread of the process. Its methods
/// are the pure virtual ones of the C++ class.
pub trait UtilityThread: ChildThread {
    /// Releases the process.
    fn release_process(&self);
    /// Initializes blink if it has not been initialized yet.
    fn ensure_blink_initialized(&self);
    /// Initializes blink with web sandbox support.
    fn ensure_blink_initialized_with_sandbox_support(&self);
}

thread_local! {
    /// `utility_thread`: the utility thread of this thread. A thread-local, as in
    /// the C++ (`constinit thread_local`).
    static UTILITY_THREAD: RefCell<Option<Weak<dyn UtilityThread>>> = const { RefCell::new(None) };
}

/// `UtilityThread::Get()`: the utility thread of this thread, while it is alive.
/// Only valid on the utility thread itself.
pub fn get() -> Option<Rc<dyn UtilityThread>> {
    UTILITY_THREAD.with(|current| current.borrow().as_ref().and_then(Weak::upgrade))
}

/// The registration of an implementation of [`UtilityThread`] as this thread's
/// utility thread. It is the `UtilityThread()` constructor of the C++ class: it
/// sets the pointer, and restores the previous one when it is dropped
/// (`base::AutoReset`).
pub struct UtilityThreadRegistration {
    previous: Option<Weak<dyn UtilityThread>>,
}

impl UtilityThreadRegistration {
    /// Makes `this` the utility thread of this thread until the registration is
    /// dropped.
    pub fn new(this: &Rc<dyn UtilityThread>) -> Self {
        let previous = UTILITY_THREAD.with(|current| current.replace(Some(Rc::downgrade(this))));
        Self { previous }
    }
}

impl Drop for UtilityThreadRegistration {
    fn drop(&mut self) {
        // The value is replaced after the borrow of the cell ends, so the old value
        // is dropped outside of it.
        let previous = self.previous.take();
        let old = UTILITY_THREAD.with(|current| current.replace(previous));
        drop(old);
    }
}
