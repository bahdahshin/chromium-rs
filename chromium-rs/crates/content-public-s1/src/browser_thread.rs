// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browser_thread.h`.
//!
//! The C++ `BrowserThread` is global state. Here the thread state is supplied
//! by the caller through [`BrowserThreadRuntime`]. The thread-safety annotations
//! (`GUARDED_BY_BROWSER_THREAD`, `VALID_BROWSER_THREAD_REQUIRED`) have no
//! meaning in Rust and are not ported.

/// `BrowserThread::ID`: the well-known threads. `UI` is the main thread of the
/// browser, and `IO` the thread for non-blocking I/O such as IPC and network.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BrowserThreadId {
    Ui,
    Io,
}

/// `BrowserThread::ID_COUNT`: the number of well-known threads.
pub const ID_COUNT: usize = 2;

/// The state of the browser threads, which the caller provides.
pub trait BrowserThreadRuntime {
    /// `BrowserThread::IsThreadInitialized`.
    fn is_thread_initialized(&self, identifier: BrowserThreadId) -> bool;

    /// `BrowserThread::CurrentlyOn`: whether the current thread is `identifier`.
    fn currently_on(&self, identifier: BrowserThreadId) -> bool;

    /// `BrowserThread::GetCurrentThreadIdentifier`: `None` when the current
    /// thread is not one of the well-known threads.
    fn get_current_thread_identifier(&self) -> Option<BrowserThreadId>;

    /// Posts `task` to run later on `identifier`, as `DeleteSoon` does. Returns
    /// false when the task could not be posted.
    fn delete_soon(&self, identifier: BrowserThreadId, task: Box<dyn FnOnce()>) -> bool;

    /// `BrowserThread::RunAllPendingTasksOnThreadForTesting`. Only for the UI
    /// thread, as in C++.
    fn run_all_pending_tasks_on_thread_for_testing(&self, identifier: BrowserThreadId);
}

/// `BrowserThread::DeleteOnThread<thread>::Destruct`, which is also the deleter of the `DeleteOnThread::operator()`: drops `value` now when
/// the current thread is `thread`, and otherwise drops it on `thread` later.
///
/// When `delete_soon` fails, C++ leaks the object (logging it only in unit
/// tests). In this port the value is then dropped with the task.
pub fn destruct_on_thread<T: 'static>(
    runtime: &dyn BrowserThreadRuntime,
    thread: BrowserThreadId,
    value: T,
) {
    if runtime.currently_on(thread) {
        drop(value);
    } else {
        // The value is moved into the task, so it is dropped when the task is
        // dropped or run.
        let _posted = runtime.delete_soon(thread, Box::new(move || drop(value)));
    }
}

/// `CHECK_CURRENTLY_ON`: panics unless the current thread is `identifier`.
///
/// # Panics
///
/// When the current thread is not `identifier`.
pub fn check_currently_on(runtime: &dyn BrowserThreadRuntime, identifier: BrowserThreadId) {
    assert!(
        runtime.currently_on(identifier),
        "CHECK_CURRENTLY_ON failed: expected {identifier:?}"
    );
}

/// `DCHECK_CURRENTLY_ON`: checked in debug builds only.
pub fn dcheck_currently_on(runtime: &dyn BrowserThreadRuntime, identifier: BrowserThreadId) {
    debug_assert!(
        runtime.currently_on(identifier),
        "DCHECK_CURRENTLY_ON failed: expected {identifier:?}"
    );
}

/// `internal::ScopedValidateBrowserThreadChecker`: the check made when the
/// scope is entered. The C++ destructor only unlocks the thread annotation,
/// which has no effect here, so dropping the value does nothing.
pub struct ScopedValidateBrowserThreadChecker(());

impl ScopedValidateBrowserThreadChecker {
    /// Checks the thread (as `CHECK_CURRENTLY_ON` does) and returns the scope.
    ///
    /// # Panics
    ///
    /// When the current thread is not `identifier`.
    pub fn new(runtime: &dyn BrowserThreadRuntime, identifier: BrowserThreadId) -> Self {
        check_currently_on(runtime, identifier);
        ScopedValidateBrowserThreadChecker(())
    }
}

/// `internal::ScopedValidateBrowserThreadDebugChecker`: as
/// [`ScopedValidateBrowserThreadChecker`], checked in debug builds only.
pub struct ScopedValidateBrowserThreadDebugChecker(());

impl ScopedValidateBrowserThreadDebugChecker {
    /// Checks the thread in debug builds, and returns the scope.
    pub fn new(runtime: &dyn BrowserThreadRuntime, identifier: BrowserThreadId) -> Self {
        dcheck_currently_on(runtime, identifier);
        ScopedValidateBrowserThreadDebugChecker(())
    }
}

impl Drop for ScopedValidateBrowserThreadDebugChecker {
    /// The C++ destructor only unlocks the thread annotation, which has no
    /// effect here.
    fn drop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct FakeRuntime {
        on_ui: bool,
        posted: RefCell<Vec<Box<dyn FnOnce()>>>,
        pending_ran: Cell<bool>,
    }

    impl BrowserThreadRuntime for FakeRuntime {
        fn is_thread_initialized(&self, _: BrowserThreadId) -> bool {
            true
        }
        fn currently_on(&self, identifier: BrowserThreadId) -> bool {
            identifier == BrowserThreadId::Ui && self.on_ui
        }
        fn get_current_thread_identifier(&self) -> Option<BrowserThreadId> {
            self.on_ui.then_some(BrowserThreadId::Ui)
        }
        fn delete_soon(&self, _: BrowserThreadId, task: Box<dyn FnOnce()>) -> bool {
            self.posted.borrow_mut().push(task);
            true
        }
        fn run_all_pending_tasks_on_thread_for_testing(&self, _: BrowserThreadId) {
            self.pending_ran.set(true);
        }
    }

    struct Probe(std::rc::Rc<Cell<u32>>);

    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn destruct_on_the_thread_drops_now() {
        let runtime = FakeRuntime {
            on_ui: true,
            posted: RefCell::new(Vec::new()),
            pending_ran: Cell::new(false),
        };
        let drops = std::rc::Rc::new(Cell::new(0));
        destruct_on_thread(&runtime, BrowserThreadId::Ui, Probe(drops.clone()));
        assert_eq!(drops.get(), 1);
        assert!(runtime.posted.borrow().is_empty());
    }

    #[test]
    fn destruct_elsewhere_posts_the_deletion() {
        let runtime = FakeRuntime {
            on_ui: false,
            posted: RefCell::new(Vec::new()),
            pending_ran: Cell::new(false),
        };
        let drops = std::rc::Rc::new(Cell::new(0));
        destruct_on_thread(&runtime, BrowserThreadId::Ui, Probe(drops.clone()));
        assert_eq!(drops.get(), 0);
        let tasks: Vec<_> = runtime.posted.borrow_mut().drain(..).collect();
        for task in tasks {
            task();
        }
        assert_eq!(drops.get(), 1);
    }

    #[test]
    fn identifiers_and_count() {
        assert_eq!(ID_COUNT, 2);
        let runtime = FakeRuntime {
            on_ui: true,
            posted: RefCell::new(Vec::new()),
            pending_ran: Cell::new(false),
        };
        assert_eq!(
            runtime.get_current_thread_identifier(),
            Some(BrowserThreadId::Ui)
        );
        assert!(runtime.is_thread_initialized(BrowserThreadId::Io));
        runtime.run_all_pending_tasks_on_thread_for_testing(BrowserThreadId::Ui);
        assert!(runtime.pending_ran.get());
    }
}
