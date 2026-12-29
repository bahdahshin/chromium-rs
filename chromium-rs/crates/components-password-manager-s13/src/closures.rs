// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::BarrierClosure` and `base::ConcurrentCallbacks`, which the C++ files
//! of this crate use to wait for several asynchronous replies.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use net_http_s4::external::OnceClosure;

/// `base::BarrierClosure(n, done)`: the `done` closure runs once the barrier
/// has been signalled `n` times. Further signals do nothing.
pub struct Barrier {
    remaining: Cell<usize>,
    done: RefCell<Option<OnceClosure>>,
}

impl Barrier {
    /// Creates a barrier that runs `done` after `count` signals.
    pub fn new(count: usize, done: OnceClosure) -> Rc<Self> {
        Rc::new(Self {
            remaining: Cell::new(count),
            done: RefCell::new(Some(done)),
        })
    }

    /// One of the closures of the barrier has run.
    pub fn signal(&self) {
        let remaining = self.remaining.get();
        if remaining == 0 {
            return;
        }
        self.remaining.set(remaining - 1);
        if remaining == 1 {
            let done = self.done.borrow_mut().take();
            if let Some(done) = done {
                done();
            }
        }
    }

    /// The closure that signals the barrier, for a reply that takes an
    /// `OnceClosure`.
    pub fn signal_closure(self: &Rc<Self>) -> OnceClosure {
        let barrier = Rc::clone(self);
        Box::new(move || barrier.signal())
    }
}

/// `base::ConcurrentCallbacks<bool>`: the `done` closure runs once every
/// callback that was created has run, and `done()` has been called.
pub struct ConcurrentCallbacks {
    /// The callbacks that have not run yet, plus one for the `done()` call.
    pending: Cell<usize>,
    done: RefCell<Option<OnceClosure>>,
}

impl ConcurrentCallbacks {
    /// Creates an empty set of callbacks.
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            pending: Cell::new(1),
            done: RefCell::new(None),
        })
    }

    /// `CreateCallback()`: a callback whose result is ignored.
    pub fn create_callback(self: &Rc<Self>) -> Box<dyn FnOnce(bool)> {
        self.pending.set(self.pending.get() + 1);
        let concurrent = Rc::clone(self);
        Box::new(move |_| concurrent.finish_one())
    }

    /// `Done(done)`: `done` runs once all the callbacks have run.
    pub fn done(self: &Rc<Self>, done: OnceClosure) {
        *self.done.borrow_mut() = Some(done);
        self.finish_one();
    }

    fn finish_one(&self) {
        let pending = self.pending.get();
        if pending == 0 {
            return;
        }
        self.pending.set(pending - 1);
        if pending == 1 {
            let done = self.done.borrow_mut().take();
            if let Some(done) = done {
                done();
            }
        }
    }
}
