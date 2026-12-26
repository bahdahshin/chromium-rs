// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Calls on a child authenticator that is kept in a `RefCell`.
//!
//! A C++ authenticator calls its child and the child may call back
//! synchronously, for example when it runs the resume callback at the end of
//! `ProcessMessage`. In Rust the callback cannot reach the parent while the
//! parent's `RefCell` is borrowed, so the child is taken out of the cell for the
//! call. The resume callback runs after the child is back in the cell, so it
//! can use the parent. A resume callback that runs later, after the call has
//! returned, runs at once.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_host_s9::protocol::authenticator::Authenticator;

/// The resume callback of one child call, and whether the call is running.
struct ChildCall {
    resume: RefCell<Option<Box<dyn FnOnce()>>>,
    in_call: Cell<bool>,
    resumed_in_call: Cell<bool>,
}

impl ChildCall {
    /// Runs the resume callback, once. The borrow ends before it runs.
    fn run_resume(&self) {
        let resume = self.resume.borrow_mut().take();
        if let Some(resume) = resume {
            resume();
        }
    }
}

/// Calls `process_message` on the child in `slot`, then runs `resume`. If the
/// slot is empty, `resume` runs at once.
pub(crate) fn process_message_in_slot(
    slot: &RefCell<Option<Box<dyn Authenticator>>>,
    message: &JingleAuthentication,
    resume: Box<dyn FnOnce()>,
) {
    let taken = slot.borrow_mut().take();
    let Some(mut child) = taken else {
        resume();
        return;
    };
    let call = Rc::new(ChildCall {
        resume: RefCell::new(Some(resume)),
        in_call: Cell::new(true),
        resumed_in_call: Cell::new(false),
    });
    let for_child = call.clone();
    child.process_message(
        message,
        Box::new(move || {
            if for_child.in_call.get() {
                for_child.resumed_in_call.set(true);
            } else {
                for_child.run_resume();
            }
        }),
    );
    call.in_call.set(false);
    debug_assert!(slot.borrow().is_none());
    *slot.borrow_mut() = Some(child);
    if call.resumed_in_call.get() {
        call.run_resume();
    }
}
