// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/token_manager_impl.h` and
//! `.cc`.
//!
//! C++ `base::DefaultClock::GetInstance()` is the system clock. It is
//! [`DefaultClock`] here, which reads `std::time::SystemTime`.

use crate::token_data_wrapper::TokenDataWrapper;
use crate::token_fetcher::TokenFetcher;
use crate::token_manager::TokenManager;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

/// `base::DefaultClock`: the system time. Ticks are measured from the first
/// call.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let since_epoch = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(duration) => duration,
            Err(_) => return Time::UNIX_EPOCH,
        };
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        thread_local! {
            static START: std::time::Instant = std::time::Instant::now();
        }
        let elapsed = START.with(|start| start.elapsed());
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// A pending `ForceFetchToken` callback. It is `None` while it runs.
type PendingCallback = Option<Box<dyn FnOnce(bool)>>;

/// The state that the fetch callback and the manager share.
struct State {
    /// `fetched_version_`.
    fetched_version: i32,
    /// `token_data_`.
    token_data: Option<TokenDataWrapper>,
    /// `pending_requests_callbacks_`. A callback is taken out while it runs,
    /// and the entry is removed after it returns, as in C++.
    pending_requests_callbacks: VecDeque<PendingCallback>,
}

/// `ash::babelorca::TokenManagerImpl`.
pub struct TokenManagerImpl {
    /// `token_fetcher_`.
    token_fetcher: Box<dyn TokenFetcher>,
    /// `clock_`.
    clock: Rc<dyn Clock>,
    state: Rc<RefCell<State>>,
}

impl TokenManagerImpl {
    /// `TokenManagerImpl(std::unique_ptr<TokenFetcher>, base::Clock* clock)`.
    pub fn new(token_fetcher: Box<dyn TokenFetcher>, clock: Rc<dyn Clock>) -> Self {
        Self {
            token_fetcher,
            clock,
            state: Rc::new(RefCell::new(State {
                fetched_version: 0,
                token_data: None,
                pending_requests_callbacks: VecDeque::new(),
            })),
        }
    }

    /// The constructor with `base::DefaultClock::GetInstance()`.
    pub fn with_default_clock(token_fetcher: Box<dyn TokenFetcher>) -> Self {
        Self::new(token_fetcher, Rc::new(DefaultClock))
    }

    /// `OnTokenFetchCompleted`. Runs every pending callback, in order, with
    /// the result of the fetch.
    fn on_token_fetch_completed(state: &Rc<RefCell<State>>, token_data: Option<TokenDataWrapper>) {
        let success = {
            let mut st = state.borrow_mut();
            match token_data {
                Some(data) => {
                    st.token_data = Some(data);
                    st.fetched_version += 1;
                    true
                }
                None => false,
            }
        };
        loop {
            // Take the callback out, so that the borrow ends before it runs.
            // A callback may add a new request to the queue, as in C++.
            let callback = {
                let mut st = state.borrow_mut();
                match st.pending_requests_callbacks.front_mut() {
                    Some(slot) => slot.take(),
                    None => break,
                }
            };
            if let Some(callback) = callback {
                callback(success);
            }
            state.borrow_mut().pending_requests_callbacks.pop_front();
        }
    }
}

impl TokenManager for TokenManagerImpl {
    fn get_token_string(&mut self) -> Option<String> {
        let now = self.clock.now();
        let st = self.state.borrow();
        match &st.token_data {
            Some(data) if data.expiration_time > now => Some(data.token.clone()),
            _ => None,
        }
    }

    fn get_fetched_version(&mut self) -> i32 {
        self.state.borrow().fetched_version
    }

    fn force_fetch_token(&mut self, success_callback: Box<dyn FnOnce(bool)>) {
        let queue_len = {
            let mut st = self.state.borrow_mut();
            st.pending_requests_callbacks
                .push_back(Some(success_callback));
            st.pending_requests_callbacks.len()
        };
        if queue_len > 1 {
            // Fetch request already in progress.
            return;
        }
        let state = Rc::clone(&self.state);
        self.token_fetcher.fetch_token(Box::new(move |token_data| {
            TokenManagerImpl::on_token_fetch_completed(&state, token_data);
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token_fetcher::TokenFetchCallback;
    use chromium_base::time::TestClock;
    use std::cell::Cell;

    const OAUTH_TOKEN: &str = "test-token";

    /// A fetcher that keeps the callback until the test responds. The test
    /// keeps a handle to the callback slot, since the manager owns the fetcher.
    #[derive(Default)]
    struct FakeTokenFetcher {
        pending: Rc<RefCell<Option<TokenFetchCallback>>>,
    }

    impl TokenFetcher for FakeTokenFetcher {
        fn fetch_token(&mut self, callback: TokenFetchCallback) {
            *self.pending.borrow_mut() = Some(callback);
        }
    }

    /// The `TestFuture<bool>` of the tests: the value once it is set.
    #[derive(Clone, Default)]
    struct BoolFuture(Rc<Cell<Option<bool>>>);

    impl BoolFuture {
        fn callback(&self) -> Box<dyn FnOnce(bool)> {
            let slot = self.0.clone();
            Box::new(move |value| slot.set(Some(value)))
        }

        fn get(&self) -> Option<bool> {
            self.0.get()
        }
    }

    fn manager_with_clock(
        clock: &TestClock,
    ) -> (TokenManagerImpl, Rc<RefCell<Option<TokenFetchCallback>>>) {
        let fetcher = FakeTokenFetcher::default();
        let pending = Rc::clone(&fetcher.pending);
        let manager = TokenManagerImpl::new(Box::new(fetcher), Rc::new(clock.clone()));
        (manager, pending)
    }

    fn respond(pending: &Rc<RefCell<Option<TokenFetchCallback>>>, data: Option<TokenDataWrapper>) {
        let callback = pending.borrow_mut().take();
        match callback {
            Some(callback) => callback(data),
            None => panic!("no fetch request is pending"),
        }
    }

    fn token(clock: &TestClock, seconds: i64) -> TokenDataWrapper {
        TokenDataWrapper::new(
            OAUTH_TOKEN.to_string(),
            clock.now() + TimeDelta::from_secs(seconds),
        )
    }

    #[test]
    fn token_initially_empty() {
        let clock = TestClock::default();
        let (mut manager, _pending) = manager_with_clock(&clock);
        assert_eq!(manager.get_token_string(), None);
        assert_eq!(manager.get_fetched_version(), 0);
    }

    #[test]
    fn respond_on_fetch_and_store_token() {
        let clock = TestClock::default();
        let (mut manager, pending) = manager_with_clock(&clock);
        let future = BoolFuture::default();
        manager.force_fetch_token(future.callback());
        respond(&pending, Some(token(&clock, 10)));
        clock.advance(TimeDelta::from_secs(4));
        assert_eq!(future.get(), Some(true));
        assert_eq!(manager.get_token_string().as_deref(), Some(OAUTH_TOKEN));
        assert_eq!(manager.get_fetched_version(), 1);
    }

    #[test]
    fn return_null_if_token_expired() {
        let clock = TestClock::default();
        let (mut manager, pending) = manager_with_clock(&clock);
        let future = BoolFuture::default();
        manager.force_fetch_token(future.callback());
        respond(&pending, Some(token(&clock, 10)));
        clock.advance(TimeDelta::from_secs(10));
        assert_eq!(future.get(), Some(true));
        assert_eq!(manager.get_token_string(), None);
        assert_eq!(manager.get_fetched_version(), 1);
    }

    #[test]
    fn queue_requests_until_fetch_is_complete() {
        let clock = TestClock::default();
        let (mut manager, pending) = manager_with_clock(&clock);
        let future1 = BoolFuture::default();
        let future2 = BoolFuture::default();
        manager.force_fetch_token(future1.callback());
        manager.force_fetch_token(future2.callback());
        respond(&pending, Some(token(&clock, 10)));
        assert_eq!(future1.get(), Some(true));
        assert_eq!(future2.get(), Some(true));
        assert_eq!(manager.get_token_string().as_deref(), Some(OAUTH_TOKEN));
        assert_eq!(manager.get_fetched_version(), 1);
    }

    #[test]
    fn respond_with_false_on_fetch_failure() {
        let clock = TestClock::default();
        let (mut manager, pending) = manager_with_clock(&clock);
        let future = BoolFuture::default();
        manager.force_fetch_token(future.callback());
        respond(&pending, None);
        assert_eq!(future.get(), Some(false));
    }

    #[test]
    fn increment_version_on_new_token_fetch() {
        let clock = TestClock::default();
        let (mut manager, pending) = manager_with_clock(&clock);
        let future1 = BoolFuture::default();
        let future2 = BoolFuture::default();
        manager.force_fetch_token(future1.callback());
        respond(&pending, Some(token(&clock, 10)));
        manager.force_fetch_token(future2.callback());
        respond(&pending, Some(token(&clock, 10)));
        assert_eq!(future1.get(), Some(true));
        assert_eq!(future2.get(), Some(true));
        assert_eq!(manager.get_token_string().as_deref(), Some(OAUTH_TOKEN));
        assert_eq!(manager.get_fetched_version(), 2);
    }

    #[test]
    fn does_not_overwrite_token_on_failure() {
        let clock = TestClock::default();
        let (mut manager, pending) = manager_with_clock(&clock);
        let success_future = BoolFuture::default();
        let fail_future = BoolFuture::default();
        manager.force_fetch_token(success_future.callback());
        respond(&pending, Some(token(&clock, 10)));
        manager.force_fetch_token(fail_future.callback());
        respond(&pending, None);
        assert_eq!(success_future.get(), Some(true));
        assert_eq!(fail_future.get(), Some(false));
        assert_eq!(manager.get_token_string().as_deref(), Some(OAUTH_TOKEN));
        assert_eq!(manager.get_fetched_version(), 1);
    }
}
