// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/oauth2_access_token_fetcher_immediate_error.h`
//! and its `.cc`.
//!
//! An OAuth2 fetcher that fails at once with a given error. It replaces a real
//! fetcher when an immediate error has been seen before.
//!
//! The C++ posts its failure to `SingleThreadTaskRunner::GetCurrentDefault()`
//! and binds a `WeakPtr` to the task. Here the task queue is passed in, and the
//! task holds a `Weak` reference to the shared state: a fetcher that has been
//! dropped makes the task do nothing, as the invalidated `WeakPtr` does in C++.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

use crate::fetcher::{ConsumerRef, FetcherBase, Latencies, OAuth2AccessTokenFetcher};

/// The state that the posted failure task needs.
struct Shared {
    base: FetcherBase,
    task_queue: Rc<TaskQueue>,
    immediate_error: GoogleServiceAuthError,
}

/// `OAuth2AccessTokenFetcherImmediateError`.
///
/// Usage: create it with a consumer, call `start`. Once `start` is called the
/// instance should not be reused. It handles one request at a time.
pub struct OAuth2AccessTokenFetcherImmediateError {
    shared: Rc<Shared>,
}

impl OAuth2AccessTokenFetcherImmediateError {
    /// `OAuth2AccessTokenFetcherImmediateError(consumer, error)`.
    ///
    /// # Panics
    ///
    /// Panics when `error` is `AuthErrorNone`, as the C++ `CHECK_NE` does.
    pub fn new(
        consumer: ConsumerRef,
        error: GoogleServiceAuthError,
        task_queue: Rc<TaskQueue>,
    ) -> Self {
        assert_ne!(error, GoogleServiceAuthError::auth_error_none());
        Self {
            shared: Rc::new(Shared {
                base: FetcherBase::new(consumer),
                task_queue,
                immediate_error: error,
            }),
        }
    }

    /// `Fail()`: fires the failure on the consumer. The copy of the error is
    /// fired, so the consumer may destroy this fetcher.
    fn fail(shared: &Shared) {
        let error_copy = shared.immediate_error.clone();
        shared.base.fire_on_get_token_failure(&error_copy);
    }
}

impl Drop for OAuth2AccessTokenFetcherImmediateError {
    /// The C++ destructor calls `CancelRequest()`, which does nothing here.
    fn drop(&mut self) {
        self.cancel_request();
    }
}

impl OAuth2AccessTokenFetcher for OAuth2AccessTokenFetcherImmediateError {
    /// `Start`: posts `Fail`. The client id, the secret and the scopes are
    /// not used.
    fn start(&mut self, _client_id: &str, _client_secret: &str, _scopes: &[String]) {
        let weak: Weak<Shared> = Rc::downgrade(&self.shared);
        self.shared.task_queue.post(move || {
            if let Some(shared) = weak.upgrade() {
                Self::fail(&shared);
            }
        });
    }

    /// `CancelRequest()`: does nothing. The consumer is not informed.
    fn cancel_request(&mut self) {}

    /// `GetLatencies()`: no stage completes, so both are `None`.
    fn get_latencies(&self) -> Latencies {
        Latencies::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use google_apis_youtube_music_s1::oauth2_access_token_consumer::{
        OAuth2AccessTokenConsumer, TokenResponse,
    };
    use std::cell::RefCell;

    #[derive(Default)]
    struct RecordingConsumer {
        failures: RefCell<Vec<GoogleServiceAuthError>>,
        successes: RefCell<usize>,
    }

    impl OAuth2AccessTokenConsumer for RecordingConsumer {
        fn on_get_token_success(&mut self, _token_response: &TokenResponse) {
            *self.successes.borrow_mut() += 1;
        }

        fn on_get_token_failure(&mut self, error: &GoogleServiceAuthError) {
            self.failures.borrow_mut().push(error.clone());
        }

        fn get_consumer_name(&self) -> String {
            "recording".to_owned()
        }
    }

    fn make(
        error: GoogleServiceAuthError,
    ) -> (
        Rc<TaskQueue>,
        Rc<RefCell<RecordingConsumer>>,
        OAuth2AccessTokenFetcherImmediateError,
    ) {
        let queue = Rc::new(TaskQueue::default());
        let consumer = Rc::new(RefCell::new(RecordingConsumer::default()));
        let weak: ConsumerRef = Rc::downgrade(&consumer) as ConsumerRef;
        let fetcher = OAuth2AccessTokenFetcherImmediateError::new(weak, error, Rc::clone(&queue));
        (queue, consumer, fetcher)
    }

    #[test]
    fn start_fails_the_consumer_on_the_next_task() {
        let error = GoogleServiceAuthError::from_service_error("denied");
        let (queue, consumer, mut fetcher) = make(error.clone());
        fetcher.start("client", "secret", &[]);
        assert!(consumer.borrow().failures.borrow().is_empty());
        queue.run_until_idle();
        assert_eq!(vec![error], *consumer.borrow().failures.borrow());
        assert_eq!(0, *consumer.borrow().successes.borrow());
    }

    #[test]
    fn latencies_are_empty_and_cancel_does_nothing() {
        let (queue, consumer, mut fetcher) =
            make(GoogleServiceAuthError::create_account_not_found());
        assert_eq!(Latencies::default(), fetcher.get_latencies());
        fetcher.cancel_request();
        queue.run_until_idle();
        // Without start, nothing is posted, and cancelling informs no one.
        assert!(consumer.borrow().failures.borrow().is_empty());
        assert_eq!(None::<TimeDelta>, fetcher.get_latencies().network);
    }

    #[test]
    fn dropped_fetcher_does_not_inform_the_consumer() {
        let (queue, consumer, mut fetcher) =
            make(GoogleServiceAuthError::create_account_not_found());
        fetcher.start("client", "secret", &[]);
        drop(fetcher);
        queue.run_until_idle();
        assert!(consumer.borrow().failures.borrow().is_empty());
    }

    #[test]
    #[should_panic]
    fn none_error_is_refused() {
        let _ = make(GoogleServiceAuthError::auth_error_none());
    }
}
