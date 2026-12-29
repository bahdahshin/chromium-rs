// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/identity_manager/account_state_fetcher.{h,cc}`.
//!
//! The fetcher waits until the extended account info of one account has a
//! known state, as decided by a callback, and then reports that state once. If
//! the state stays unknown for 3 seconds, the fetcher reports
//! [`Tribool::Unknown`].
//!
//! Differences from the C++:
//! - The C++ class is owned by value. Here [`AccountStateFetcher::new`] returns
//!   an `Rc`, because the fetcher registers itself as an identity manager
//!   observer, and the observer list holds it through a `Weak` pointer.
//! - The timer is a delayed task on a [`TaskQueue`]. The C++ `OneShotTimer` runs
//!   on the current sequence, and Rust has no such sequence. The caller runs the
//!   queue (see [`AccountStateFetcher::task_queue`]), or uses
//!   [`AccountStateFetcher::with_task_queue`] to share its own.
//! - The fetch delay is a constant. The C++ global `g_account_info_fetch_delay`
//!   only exists to be changed by tests, and those tests use
//!   [`AccountStateFetcher::enforce_timeout_reached_for_testing`] instead.
//! - The `raw_ptr` to the identity manager is a `Weak` pointer, which becomes
//!   empty on shutdown, as the C++ pointer becomes null.
//! - The C++ `OnIdentityManagerShutdown` checks that the manager it is given is
//!   the one it observes. The Rust observer method takes no manager argument,
//!   so that `CHECK` is not made.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use components_signin_s1::tribool::Tribool;
use components_signin_s5::account_info::{AccountInfo, CoreAccountInfo};
use components_signin_s6::identity_manager::{IdentityManager, IdentityManagerServices, Observer};

/// `base::RepeatingCallback<signin::Tribool(const AccountInfo&)>`.
pub type AccountStateCallback<C> = Box<dyn Fn(&AccountInfo<C>) -> Tribool>;

/// `base::OnceCallback<void(signin::Tribool)>`.
pub type AccountInfoFetchedCallback = Box<dyn FnOnce(Tribool)>;

/// `g_account_info_fetch_delay`: how long the fetcher waits for a known state.
fn account_info_fetch_delay() -> TimeDelta {
    TimeDelta::from_secs(3)
}

/// `AccountStateFetcher`: waits for the state of one account, then reports it.
pub struct AccountStateFetcher<S: IdentityManagerServices + 'static> {
    weak_self: Weak<Self>,
    /// `raw_ptr<signin::IdentityManager> identity_manager_`. Empty after shutdown.
    identity_manager: RefCell<Weak<IdentityManager<S>>>,
    core_account_info: CoreAccountInfo,
    get_account_state_callback: AccountStateCallback<S::Capabilities>,
    /// Taken when the result is reported, so that it is reported at most once.
    on_account_info_fetched_callback: RefCell<Option<AccountInfoFetchedCallback>>,
    /// `account_info_update_observation_`: whether this fetcher observes the
    /// identity manager.
    observing: Cell<bool>,
    task_queue: TaskQueue,
    /// `account_info_timeout_timer_`: the pending timeout, if running.
    timeout_task: Cell<Option<TaskId>>,
}

impl<S: IdentityManagerServices + 'static> AccountStateFetcher<S> {
    /// The C++ constructor, with its own task queue for the timeout. The caller
    /// must run that queue for the timeout to fire (see
    /// [`AccountStateFetcher::task_queue`]).
    ///
    /// # Panics
    ///
    /// Never, the callbacks are required by their types.
    pub fn new(
        identity_manager: &Rc<IdentityManager<S>>,
        core_account_info: CoreAccountInfo,
        get_account_state_callback: AccountStateCallback<S::Capabilities>,
        on_account_info_fetched_callback: AccountInfoFetchedCallback,
    ) -> Rc<Self> {
        Self::with_task_queue(
            identity_manager,
            core_account_info,
            get_account_state_callback,
            on_account_info_fetched_callback,
            TaskQueue::default(),
        )
    }

    /// As [`AccountStateFetcher::new`], with the timeout posted to `task_queue`.
    pub fn with_task_queue(
        identity_manager: &Rc<IdentityManager<S>>,
        core_account_info: CoreAccountInfo,
        get_account_state_callback: AccountStateCallback<S::Capabilities>,
        on_account_info_fetched_callback: AccountInfoFetchedCallback,
        task_queue: TaskQueue,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            identity_manager: RefCell::new(IdentityManager::get_weak_ptr(identity_manager)),
            core_account_info,
            get_account_state_callback,
            on_account_info_fetched_callback: RefCell::new(Some(on_account_info_fetched_callback)),
            observing: Cell::new(false),
            task_queue,
            timeout_task: Cell::new(None),
        })
    }

    /// The queue that runs the timeout.
    pub fn task_queue(&self) -> &TaskQueue {
        &self.task_queue
    }

    /// Starts the fetch, which reports the result through the callback. The
    /// callback may run right away, if the state is already known. Should be
    /// called once.
    pub fn fetch_account_info(&self) {
        // Start a timeout for the account info fetching. A running timer is
        // restarted, as `OneShotTimer::Start` does.
        self.stop_timeout();
        let weak = self.weak_self.clone();
        let id = self
            .task_queue
            .post_delayed(account_info_fetch_delay(), move || {
                if let Some(fetcher) = weak.upgrade() {
                    fetcher.timeout_task.set(None);
                    fetcher.on_account_info_fetch_timeout();
                }
            });
        self.timeout_task.set(Some(id));

        // Wait for the account info to arrive.
        self.get_or_wait_for_account_info(&self.core_account_info.clone());
    }

    /// `EnforceTimeoutReachedForTesting`: fires the timeout now, if it runs.
    pub fn enforce_timeout_reached_for_testing(&self) {
        if self.timeout_task.get().is_some() {
            self.stop_timeout();
            self.on_account_info_fetch_timeout();
        }
    }

    /// Stops the timeout, if it runs.
    fn stop_timeout(&self) {
        if let Some(id) = self.timeout_task.take() {
            self.task_queue.cancel(id);
        }
    }

    /// `GetOrWaitForAccountInfo`: reports the state if it is known, and
    /// otherwise observes the identity manager until it is.
    fn get_or_wait_for_account_info(&self, core_account_info: &CoreAccountInfo) {
        assert!(
            core_account_info.account_id == self.core_account_info.account_id,
            "the account info is for another account"
        );
        let Some(identity_manager) = self.identity_manager.borrow().upgrade() else {
            // The identity manager has shut down. Nothing can be known now, and
            // the timeout reports the result.
            return;
        };
        let extended_account_info = identity_manager.find_extended_account_info(core_account_info);
        let account_info_value = (self.get_account_state_callback)(&extended_account_info);

        if account_info_value == Tribool::Unknown {
            if !self.observing.get() {
                if let Some(observer) = self.as_observer() {
                    identity_manager.add_observer(&observer);
                    self.observing.set(true);
                }
            }
            return;
        }

        self.stop_observing(&identity_manager);
        self.on_account_info_fetched(account_info_value);
    }

    /// Stops observing the identity manager, if observing.
    fn stop_observing(&self, identity_manager: &IdentityManager<S>) {
        if self.observing.replace(false) {
            if let Some(observer) = self.as_observer() {
                identity_manager.remove_observer(&observer);
            }
        }
    }

    /// `OnAccountInfoFetched`: cancels the timeout, and reports the value once.
    fn on_account_info_fetched(&self, account_info_value: Tribool) {
        // Cancel the timeout callback.
        self.stop_timeout();
        // Taken before the call, so that a callback that re-enters the fetcher
        // does not hold a borrow.
        let callback = self.on_account_info_fetched_callback.borrow_mut().take();
        // The C++ checks this with a `CHECK`, which is an `assert!` here.
        assert!(callback.is_some(), "the result is reported once");
        if let Some(callback) = callback {
            callback(account_info_value);
        }
    }

    /// `OnAccountInfoFetchTimeout`: reports `Unknown`.
    fn on_account_info_fetch_timeout(&self) {
        if let Some(identity_manager) = self.identity_manager.borrow().upgrade() {
            self.stop_observing(&identity_manager);
        } else {
            self.observing.set(false);
        }
        self.on_account_info_fetched(Tribool::Unknown);
    }

    /// The fetcher as an identity manager observer.
    fn as_observer(&self) -> Option<Rc<dyn Observer<S::Capabilities>>> {
        let this: Rc<Self> = self.weak_self.upgrade()?;
        Some(this)
    }
}

impl<S: IdentityManagerServices + 'static> Drop for AccountStateFetcher<S> {
    fn drop(&mut self) {
        // The timer is destroyed with the fetcher, so its task is cancelled. The
        // observer list holds the observer through a `Weak` pointer, so the
        // observation ends with the fetcher.
        if let Some(id) = self.timeout_task.take() {
            self.task_queue.cancel(id);
        }
    }
}

impl<S: IdentityManagerServices + 'static> Observer<S::Capabilities> for AccountStateFetcher<S> {
    /// `OnExtendedAccountInfoUpdated`: checks the state of the account again.
    fn on_extended_account_info_updated(&self, account_info: &AccountInfo<S::Capabilities>) {
        if *account_info.get_account_id() != self.core_account_info.account_id {
            return;
        }
        self.get_or_wait_for_account_info(account_info.get_core_account_info());
    }

    /// `OnIdentityManagerShutdown`: stops observing, and forgets the identity
    /// manager.
    fn on_identity_manager_shutdown(&self) {
        if let Some(identity_manager) = self.identity_manager.borrow().upgrade() {
            self.stop_observing(&identity_manager);
        } else {
            self.observing.set(false);
        }
        *self.identity_manager.borrow_mut() = Weak::new();
    }
}

#[cfg(test)]
mod tests;
