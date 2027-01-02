// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/bluetooth/arc_bluetooth_task_queue.{h,cc}`.

use std::collections::VecDeque;

/// `ArcBluetoothTaskQueue`: runs tasks one at a time, in the order they were
/// pushed. A task runs when it is at the front of the queue, and stays in the
/// queue until it is popped. A task that has run is kept as `None`, so that it
/// cannot run twice.
#[derive(Default)]
pub struct ArcBluetoothTaskQueue {
    queue: VecDeque<Option<Box<dyn FnOnce()>>>,
}

impl ArcBluetoothTaskQueue {
    /// `ArcBluetoothTaskQueue()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Push()`: adds `task`. It runs at once if it is the only task.
    pub fn push(&mut self, task: impl FnOnce() + 'static) {
        self.queue.push_back(Some(Box::new(task)));
        if self.queue.len() == 1 {
            self.run_front();
        }
    }

    /// `Pop()`: removes the current task, which is complete. The next task, if
    /// any, then runs.
    ///
    /// # Panics
    ///
    /// Panics if the queue is empty, as the C++ `std::queue::pop` is undefined
    /// then.
    pub fn pop(&mut self) {
        assert!(!self.queue.is_empty(), "Pop() on an empty queue");
        self.queue.pop_front();
        if !self.queue.is_empty() {
            self.run_front();
        }
    }

    /// Runs the task at the front, if it has not run yet.
    fn run_front(&mut self) {
        let task = self.queue.front_mut().and_then(Option::take);
        if let Some(task) = task {
            task();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn serial() {
        let done = Rc::new(RefCell::new(false));
        let mut task_queue = ArcBluetoothTaskQueue::new();
        task_queue.push(|| {});
        let flag = Rc::clone(&done);
        task_queue.push(move || *flag.borrow_mut() = true);
        assert!(!*done.borrow());
        task_queue.pop();
        assert!(*done.borrow());
        task_queue.pop();
    }

    #[test]
    fn order() {
        let log = Rc::new(RefCell::new(String::new()));
        let mut task_queue = ArcBluetoothTaskQueue::new();
        for digit in ['1', '2', '3'] {
            let log = Rc::clone(&log);
            task_queue.push(move || log.borrow_mut().push(digit));
        }
        task_queue.pop();
        task_queue.pop();
        task_queue.pop();
        assert_eq!(*log.borrow(), "123");
    }
}
