// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluetooth_socket_thread.h` and `.cc`.
//!
//! The C++ class owns a `base::Thread` with an IO message pump. This port does
//! not start an OS thread: [`BluetoothSocketThread::task_runner`] is a
//! [`TaskQueue`] that the caller runs. Dropping the instance runs the queued
//! tasks that are due, as the C++ destructor's `Stop()` does. The singleton of
//! the C++ code is a `thread_local`, so each thread has its own instance, and
//! the thread checks of the C++ code hold trivially.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;

thread_local! {
    /// `g_instance`, one per thread.
    static INSTANCE: RefCell<Option<Rc<BluetoothSocketThread>>> = const { RefCell::new(None) };
}

/// `BluetoothSocketThread`: the task queue that the socket work runs on. It is
/// started by the first socket that is activated.
pub struct BluetoothSocketThread {
    /// `active_socket_count_`.
    active_socket_count: Cell<i32>,
    /// `thread_` and `task_runner_`: `Some` once the queue is started.
    task_runner: RefCell<Option<TaskQueue>>,
}

impl BluetoothSocketThread {
    /// `BluetoothSocketThread::Get()`: the instance of this thread, made on the
    /// first call.
    pub fn get() -> Rc<Self> {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            if let Some(existing) = instance.as_ref() {
                return existing.clone();
            }
            let created = Rc::new(Self::new());
            *instance = Some(created.clone());
            created
        })
    }

    /// `BluetoothSocketThread::CleanupForTesting()`. The C++ DCHECK that an
    /// instance exists is a `debug_assert`.
    pub fn cleanup_for_testing() {
        let taken = INSTANCE.with(|instance| instance.borrow_mut().take());
        debug_assert!(taken.is_some(), "no BluetoothSocketThread to clean up");
        drop(taken);
    }

    fn new() -> Self {
        Self {
            active_socket_count: Cell::new(0),
            task_runner: RefCell::new(None),
        }
    }
    /// `OnSocketActivate()`: counts a socket and starts the queue.
    pub fn on_socket_activate(&self) {
        self.active_socket_count
            .set(self.active_socket_count.get().saturating_add(1));
        self.ensure_started();
    }

    /// `OnSocketDeactivate()`: a socket is no longer active.
    pub fn on_socket_deactivate(&self) {
        self.active_socket_count
            .set(self.active_socket_count.get().saturating_sub(1));
    }

    /// `EnsureStarted()`: starts the queue if it is not started yet.
    fn ensure_started(&self) {
        let mut task_runner = self.task_runner.borrow_mut();
        if task_runner.is_none() {
            *task_runner = Some(TaskQueue::default());
        }
    }

    /// `task_runner()`. The C++ DCHECKs that a socket is active and the thread
    /// is started. Here a missing queue gives `None`, as the C++ would give a
    /// null pointer.
    pub fn task_runner(&self) -> Option<TaskQueue> {
        debug_assert!(self.active_socket_count.get() > 0);
        let task_runner = self.task_runner.borrow().clone();
        debug_assert!(task_runner.is_some());
        task_runner
    }
}

impl Drop for BluetoothSocketThread {
    /// `~BluetoothSocketThread`: `base::Thread::Stop()` runs the tasks that
    /// are queued before the thread exits. Here the queued tasks that are due
    /// run before the queue is dropped.
    fn drop(&mut self) {
        if let Some(task_runner) = self.task_runner.get_mut().take() {
            task_runner.run_until_idle();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_tasks_run_when_the_thread_is_destroyed() {
        let thread = BluetoothSocketThread::get();
        thread.on_socket_activate();
        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        if let Some(task_runner) = thread.task_runner() {
            task_runner.post(move || flag.set(true));
        }
        drop(thread);
        assert!(!ran.get());
        BluetoothSocketThread::cleanup_for_testing();
        assert!(ran.get());
    }

    #[test]
    fn get_returns_the_same_instance_until_cleanup() {
        let first = BluetoothSocketThread::get();
        let second = BluetoothSocketThread::get();
        assert!(Rc::ptr_eq(&first, &second));
        drop(first);
        drop(second);
        BluetoothSocketThread::cleanup_for_testing();
        let third = BluetoothSocketThread::get();
        assert_eq!(third.active_socket_count.get(), 0);
        BluetoothSocketThread::cleanup_for_testing();
    }

    #[test]
    fn activating_a_socket_starts_the_queue() {
        let thread = BluetoothSocketThread::get();
        assert!(thread.task_runner.borrow().is_none());
        thread.on_socket_activate();
        assert!(thread.task_runner().is_some());
        thread.on_socket_deactivate();
        assert_eq!(thread.active_socket_count.get(), 0);
        drop(thread);
        BluetoothSocketThread::cleanup_for_testing();
    }
}
