// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `refcounted_closure_list`. The C++ test runs the workers on a thread
//! pool with a mock clock; here the workers run in order on this thread, and the
//! completion callback must wait until the last worker has dropped its reference.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::refcounted_closure_list::RefCountedClosureList;

const NUM_ITERATIONS: usize = 50;
const NUM_TASKS_FACTOR: usize = 3;

/// The C++ `Worker`: it holds a reference to the list and decrements the count.
struct Worker {
    count: Rc<Cell<usize>>,
    _callback: Rc<RefCountedClosureList>,
}

impl Worker {
    fn run(self) {
        self.count.set(self.count.get() - 1);
        // Dropping `self` drops the reference to the closure list.
    }
}

#[test]
fn basic_usage() {
    for i in 0..NUM_ITERATIONS {
        let num_tasks = i * NUM_TASKS_FACTOR + 1;
        let count = Rc::new(Cell::new(num_tasks));
        let signaled = Rc::new(Cell::new(false));
        let mut workers: Vec<Worker> = Vec::new();
        {
            let closure_list = RefCountedClosureList::new();
            let signaled_in_callback = Rc::clone(&signaled);
            closure_list.register_completion_callback(Some(Box::new(move || {
                signaled_in_callback.set(true);
            })));
            for _ in 0..num_tasks {
                workers.push(Worker {
                    count: Rc::clone(&count),
                    _callback: Rc::clone(&closure_list),
                });
            }
            assert_eq!(count.get(), num_tasks);
            // Drop the original reference to `closure_list`. After that only the
            // workers hold it.
        }
        assert!(!signaled.get());
        for worker in workers.drain(..) {
            worker.run();
        }
        assert!(signaled.get());
        assert_eq!(count.get(), 0);
    }
}

#[test]
fn callbacks_run_in_registration_order() {
    let order = Rc::new(RefCell::new(Vec::new()));
    {
        let closure_list = RefCountedClosureList::new();
        for index in 0..3 {
            let order = Rc::clone(&order);
            closure_list.register_completion_callback(Some(Box::new(move || {
                order.borrow_mut().push(index);
            })));
        }
    }
    assert_eq!(*order.borrow(), vec![0, 1, 2]);
}

#[test]
#[should_panic(expected = "CHECK failed")]
fn null_callback_is_rejected() {
    let closure_list = RefCountedClosureList::new();
    closure_list.register_completion_callback(None);
}
