// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/account_capabilities_fetcher.{h,cc}`.
//!
//! The C++ class is an abstract base with a virtual `StartImpl`. Here the
//! shared state and helpers are [`AccountCapabilitiesFetcherBase`], and the
//! subclass supplies the fetch by implementing [`AccountCapabilitiesFetchImpl`].
//! [`AccountCapabilitiesFetcher`] pairs the two and has `start`, which calls
//! `start_impl` once, as the C++ `Start` does.
//!
//! The C++ callbacks are non-null by construction (`CHECK` in the constructor).
//! Here the callbacks are boxed closures, so they are never null. The
//! completion callback is an `Option` that is taken when it runs, as a C++
//! `OnceCallback` is moved out, so that a second completion is a failed
//! check, as in C++.
//!
//! In C++ a callback may destroy the fetcher. In Rust the fetcher is owned by
//! its caller and is borrowed mutably while a callback runs, so a callback
//! cannot drop it. The helpers that are `MaybeDestroySelf` in C++ always go on
//! to the completion step here.

use components_signin_s10::account_capabilities::AccountCapabilities;
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// `AccountCapabilitiesFetcher::FetchPriority`: a hint of the priority that the
/// fetch should be performed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchPriority {
    /// A user-visible foreground operation, which should complete as quickly as
    /// possible.
    Foreground,
    /// A non-user-visible background operation, which does not need to complete
    /// in a timely fashion.
    Background,
}

/// `AccountCapabilitiesFetcher::OnSomeCapabilitiesFetchedCallback`. Called each
/// time the fetcher fetches some capabilities: zero, one or several times. It is
/// not called after the completion callback.
pub type OnSomeCapabilitiesFetchedCallback = Box<dyn FnMut(&CoreAccountId, &AccountCapabilities)>;

/// `AccountCapabilitiesFetcher::OnAllFetchesCompleteCallback`. Called once all
/// fetches are complete, successfully or not.
pub type OnAllFetchesCompleteCallback = Box<dyn FnOnce(&CoreAccountId)>;

/// The part of an `AccountCapabilitiesFetcher` subclass that is not shared: the
/// C++ virtual `StartImpl`.
pub trait AccountCapabilitiesFetchImpl {
    /// `StartImpl()`. Called once, by [`AccountCapabilitiesFetcher::start`].
    /// The implementation completes the fetch through `base`, and may do so
    /// later than this call.
    fn start_impl(&mut self, base: &mut AccountCapabilitiesFetcherBase);
}

/// The state and helpers of `AccountCapabilitiesFetcher` that subclasses use.
pub struct AccountCapabilitiesFetcherBase {
    account_info: CoreAccountInfo,
    fetch_priority: FetchPriority,
    on_some_capabilities_fetched_callback: OnSomeCapabilitiesFetchedCallback,
    on_all_fetches_complete_callback: Option<OnAllFetchesCompleteCallback>,
}

impl AccountCapabilitiesFetcherBase {
    /// `account_info()`.
    pub fn account_info(&self) -> &CoreAccountInfo {
        &self.account_info
    }

    /// `account_id()`: the account ID of `account_info`.
    pub fn account_id(&self) -> &CoreAccountId {
        &self.account_info.account_id
    }

    /// `fetch_priority()`.
    pub fn fetch_priority(&self) -> FetchPriority {
        self.fetch_priority
    }

    /// `UpdateAndCompleteFetchAndMaybeDestroySelf`: for fetchers with a single
    /// phase. With capabilities, it calls the some-capabilities callback, then
    /// completes the fetch. Without, it only completes the fetch.
    pub fn update_and_complete_fetch_and_maybe_destroy_self(
        &mut self,
        capabilities: Option<&AccountCapabilities>,
    ) {
        if let Some(capabilities) = capabilities {
            self.update_fetched_capabilities(capabilities);
        }
        self.complete_fetch_and_maybe_destroy_self();
    }

    /// `UpdateFetchedCapabilities`: calls the some-capabilities callback with
    /// the account ID and `capabilities`.
    pub fn update_fetched_capabilities(&mut self, capabilities: &AccountCapabilities) {
        let account_id = self.account_info.account_id.clone();
        (self.on_some_capabilities_fetched_callback)(&account_id, capabilities);
    }

    /// `CompleteFetchAndMaybeDestroySelf`: calls the completion callback, which
    /// runs once. A second call is a failed check, as in C++.
    pub fn complete_fetch_and_maybe_destroy_self(&mut self) {
        assert!(
            self.on_all_fetches_complete_callback.is_some(),
            "CompleteFetchAndMaybeDestroySelf was called after the fetch completed"
        );
        let account_id = self.account_info.account_id.clone();
        if let Some(callback) = self.on_all_fetches_complete_callback.take() {
            callback(&account_id);
        }
    }
}

/// `AccountCapabilitiesFetcher`: the base with the implementation of one
/// subclass. It can be started once.
pub struct AccountCapabilitiesFetcher<I: AccountCapabilitiesFetchImpl> {
    /// `started_`: ensures that `start` is not called twice.
    started: bool,
    base: AccountCapabilitiesFetcherBase,
    imp: I,
}

impl<I: AccountCapabilitiesFetchImpl> AccountCapabilitiesFetcher<I> {
    /// The constructor of `AccountCapabilitiesFetcher`.
    pub fn new(
        account_info: &CoreAccountInfo,
        fetch_priority: FetchPriority,
        on_some_capabilities_fetched_callback: OnSomeCapabilitiesFetchedCallback,
        on_all_fetches_complete_callback: OnAllFetchesCompleteCallback,
        imp: I,
    ) -> Self {
        Self {
            started: false,
            base: AccountCapabilitiesFetcherBase {
                account_info: account_info.clone(),
                fetch_priority,
                on_some_capabilities_fetched_callback,
                on_all_fetches_complete_callback: Some(on_all_fetches_complete_callback),
            },
            imp,
        }
    }

    /// `Start()`: starts the fetch. Must be called no more than once per object.
    pub fn start(&mut self) {
        debug_assert!(!self.started, "Start() was called twice");
        self.started = true;
        self.imp.start_impl(&mut self.base);
    }

    /// The shared state, for the accessors and for the helpers of the subclass.
    pub fn base(&self) -> &AccountCapabilitiesFetcherBase {
        &self.base
    }

    /// The shared state, mutably.
    pub fn base_mut(&mut self) -> &mut AccountCapabilitiesFetcherBase {
        &mut self.base
    }

    /// The subclass implementation.
    pub fn imp(&self) -> &I {
        &self.imp
    }

    /// The subclass implementation, mutably.
    pub fn imp_mut(&mut self) -> &mut I {
        &mut self.imp
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use super::*;

    fn account_info(id: &str) -> CoreAccountInfo {
        CoreAccountInfo {
            account_id: CoreAccountId::from_string(id),
            email: format!("{id}@example.com"),
            ..Default::default()
        }
    }

    fn capabilities(name: &str, value: bool) -> AccountCapabilities {
        AccountCapabilities::from(BTreeMap::from([(name.to_string(), value)]))
    }

    /// Records its start, and completes the fetch with the capabilities it is
    /// given. `None` completes it without any capabilities.
    struct TestImpl {
        starts: usize,
        to_fetch: Option<AccountCapabilities>,
        single_phase: bool,
    }

    impl AccountCapabilitiesFetchImpl for TestImpl {
        fn start_impl(&mut self, base: &mut AccountCapabilitiesFetcherBase) {
            self.starts += 1;
            if self.single_phase {
                base.update_and_complete_fetch_and_maybe_destroy_self(self.to_fetch.as_ref());
            } else if let Some(caps) = self.to_fetch.clone() {
                base.update_fetched_capabilities(&caps);
            }
        }
    }

    type Log = Rc<RefCell<Vec<String>>>;

    fn new_fetcher(
        info: &CoreAccountInfo,
        log: &Log,
        imp: TestImpl,
    ) -> AccountCapabilitiesFetcher<TestImpl> {
        let some_log = Rc::clone(log);
        let all_log = Rc::clone(log);
        AccountCapabilitiesFetcher::new(
            info,
            FetchPriority::Background,
            Box::new(move |id: &CoreAccountId, _caps: &AccountCapabilities| {
                some_log.borrow_mut().push(format!("some {id}"));
            }),
            Box::new(move |id: &CoreAccountId| {
                all_log.borrow_mut().push(format!("all {id}"));
            }),
            imp,
        )
    }

    #[test]
    fn accessors_return_the_constructor_arguments() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let info = account_info("account-1");
        let fetcher = new_fetcher(
            &info,
            &log,
            TestImpl {
                starts: 0,
                to_fetch: None,
                single_phase: true,
            },
        );
        assert_eq!(fetcher.base().account_id().as_str(), "account-1");
        assert_eq!(fetcher.base().account_info().email, "account-1@example.com");
        assert_eq!(fetcher.base().fetch_priority(), FetchPriority::Background);
        assert_eq!(fetcher.imp().starts, 0);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn start_calls_start_impl_once_and_single_phase_calls_back_in_order() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let info = account_info("account-2");
        let mut fetcher = new_fetcher(
            &info,
            &log,
            TestImpl {
                starts: 0,
                to_fetch: Some(capabilities("Name", true)),
                single_phase: true,
            },
        );
        fetcher.start();
        assert_eq!(fetcher.imp().starts, 1);
        assert_eq!(
            *log.borrow(),
            vec!["some account-2".to_string(), "all account-2".to_string()]
        );
    }

    #[test]
    fn single_phase_without_capabilities_only_completes() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let info = account_info("account-3");
        let mut fetcher = new_fetcher(
            &info,
            &log,
            TestImpl {
                starts: 0,
                to_fetch: None,
                single_phase: true,
            },
        );
        fetcher.start();
        assert_eq!(*log.borrow(), vec!["all account-3".to_string()]);
    }

    #[test]
    fn multi_phase_update_does_not_complete() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let info = account_info("account-4");
        let mut fetcher = new_fetcher(
            &info,
            &log,
            TestImpl {
                starts: 0,
                to_fetch: Some(capabilities("Name", false)),
                single_phase: false,
            },
        );
        fetcher.start();
        assert_eq!(*log.borrow(), vec!["some account-4".to_string()]);
        fetcher.base_mut().complete_fetch_and_maybe_destroy_self();
        assert_eq!(
            *log.borrow(),
            vec!["some account-4".to_string(), "all account-4".to_string()]
        );
    }

    #[test]
    #[should_panic(expected = "after the fetch completed")]
    fn completing_twice_fails() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let info = account_info("account-5");
        let mut fetcher = new_fetcher(
            &info,
            &log,
            TestImpl {
                starts: 0,
                to_fetch: None,
                single_phase: false,
            },
        );
        fetcher.base_mut().complete_fetch_and_maybe_destroy_self();
        fetcher.base_mut().complete_fetch_and_maybe_destroy_self();
    }

    #[test]
    #[should_panic(expected = "Start() was called twice")]
    fn starting_twice_fails() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let info = account_info("account-6");
        let mut fetcher = new_fetcher(
            &info,
            &log,
            TestImpl {
                starts: 0,
                to_fetch: None,
                single_phase: true,
            },
        );
        fetcher.start();
        fetcher.start();
    }
}
