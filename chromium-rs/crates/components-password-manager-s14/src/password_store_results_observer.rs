// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_store_results_observer.{h,cc}`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{RunLoop, TaskQueue};
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s4::browser::password_store::password_store_consumer::PasswordStoreConsumer;
use components_password_manager_s4::browser::password_store::password_store_interface::PasswordStoreInterface;
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;

/// `PasswordStoreResultsObserver`: a consumer that waits for the results of one
/// store request. The consumer is held in an `Rc`, which gives out the `Weak`
/// that the store keeps (`GetWeakPtr()`).
#[derive(Default)]
pub struct PasswordStoreResultsObserver {
    run_loop: RunLoop,
    results: RefCell<Vec<StoredCredential>>,
}

impl PasswordStoreResultsObserver {
    /// `PasswordStoreResultsObserver()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `WaitForResults()`. Runs the run loop of `queue` until
    /// `OnGetPasswordStoreResultsOrErrorFrom()` has quit it, then returns the
    /// results. The C++ waits forever if no task is left to run. Here the run
    /// loop returns once the queue is empty, and the results that are there are
    /// returned, which are empty if the request has not answered.
    pub fn wait_for_results(&self, queue: &TaskQueue) -> Vec<StoredCredential> {
        self.run_loop.run(queue);
        std::mem::take(&mut *self.results.borrow_mut())
    }

    /// `GetWeakPtr()`. The weak pointer is invalid once `this` is dropped.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<dyn PasswordStoreConsumer> {
        let weak: Weak<Self> = Rc::downgrade(self);
        weak
    }
}

impl PasswordStoreConsumer for PasswordStoreResultsObserver {
    fn on_get_password_store_results_or_error_from(
        &self,
        _store: &dyn PasswordStoreInterface,
        results_or_error: Result<Vec<StoredCredential>, PasswordStoreBackendError>,
    ) {
        // `value_or({})`: an error gives no results.
        *self.results.borrow_mut() = results_or_error.unwrap_or_default();
        (self.run_loop.quit_closure())();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_weak_ptr_is_invalid_after_drop() {
        let observer = Rc::new(PasswordStoreResultsObserver::new());
        let weak = observer.get_weak_ptr();
        assert!(weak.upgrade().is_some());
        drop(observer);
        assert!(weak.upgrade().is_none());
    }
}
