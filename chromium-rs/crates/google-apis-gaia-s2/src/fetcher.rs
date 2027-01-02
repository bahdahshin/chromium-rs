// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/oauth2_access_token_fetcher.h` and its `.cc`.
//!
//! `OAuth2AccessTokenFetcher` is a trait: the C++ class has only pure virtual
//! methods apart from its constructor, its destructor and the two `Fire`
//! functions. The two `Fire` functions are [`FetcherBase`], which holds the
//! consumer. The C++ keeps a raw pointer to the consumer, which must outlive
//! the fetcher. Here the fetcher holds a `Weak` reference, so a consumer that
//! has been dropped is skipped.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_base::time::TimeDelta;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use google_apis_youtube_music_s1::oauth2_access_token_consumer::{
    OAuth2AccessTokenConsumer, TokenResponse,
};

/// A reference to the consumer of a fetcher. The consumer is owned by the
/// caller.
pub type ConsumerRef = Weak<RefCell<dyn OAuth2AccessTokenConsumer>>;

/// `OAuth2AccessTokenFetcher::Latencies`: the sub-stage latencies of one fetch
/// attempt. Each field is `None` when its stage did not complete.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Latencies {
    /// Latency of the network request to mint an access token.
    pub network: Option<TimeDelta>,
    /// Latency of loading the binding key and signing a token binding
    /// challenge.
    pub challenge_signing: Option<TimeDelta>,
}

/// `OAuth2AccessTokenFetcher`: the interface of a OAuth2 access token fetcher.
///
/// Usage: create it with a consumer, call `start`, and the consumer receives
/// the result on the thread where `start` was called. One request at a time.
pub trait OAuth2AccessTokenFetcher {
    /// Starts the flow. `scopes` can be empty: then the access token has the
    /// scopes of the refresh token. Otherwise the token is only generated when
    /// the refresh token has login scope for a super-set of `scopes`.
    fn start(&mut self, client_id: &str, client_secret: &str, scopes: &[String]);

    /// Cancels the current request and informs the consumer.
    fn cancel_request(&mut self);

    /// Returns the sub-stage latencies measured during this fetch attempt.
    fn get_latencies(&self) -> Latencies;
}

/// The consumer of an `OAuth2AccessTokenFetcher`, and the two functions that
/// fire its callbacks: `FireOnGetTokenSuccess` and `FireOnGetTokenFailure`.
///
/// The consumer must not be borrowed when these run.
#[derive(Clone, Debug)]
pub struct FetcherBase {
    consumer: ConsumerRef,
}

impl FetcherBase {
    /// `OAuth2AccessTokenFetcher(OAuth2AccessTokenConsumer* consumer)`.
    pub fn new(consumer: ConsumerRef) -> Self {
        Self { consumer }
    }

    /// `FireOnGetTokenSuccess`: calls `OnGetTokenSuccess` on the consumer.
    /// Does nothing when the consumer has been dropped.
    pub fn fire_on_get_token_success(&self, token_response: &TokenResponse) {
        if let Some(consumer) = self.consumer.upgrade() {
            consumer.borrow_mut().on_get_token_success(token_response);
        }
    }

    /// `FireOnGetTokenFailure`: calls `OnGetTokenFailure` on the consumer.
    /// Does nothing when the consumer has been dropped.
    pub fn fire_on_get_token_failure(&self, error: &GoogleServiceAuthError) {
        if let Some(consumer) = self.consumer.upgrade() {
            consumer.borrow_mut().on_get_token_failure(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[derive(Default)]
    struct RecordingConsumer {
        successes: Vec<TokenResponse>,
        failures: Vec<GoogleServiceAuthError>,
    }

    impl OAuth2AccessTokenConsumer for RecordingConsumer {
        fn on_get_token_success(&mut self, token_response: &TokenResponse) {
            self.successes.push(token_response.clone());
        }

        fn on_get_token_failure(&mut self, error: &GoogleServiceAuthError) {
            self.failures.push(error.clone());
        }

        fn get_consumer_name(&self) -> String {
            "recording".to_owned()
        }
    }

    #[test]
    fn fire_functions_call_the_consumer() {
        let consumer = Rc::new(RefCell::new(RecordingConsumer::default()));
        let weak: ConsumerRef = Rc::downgrade(&consumer) as ConsumerRef;
        let base = FetcherBase::new(weak);

        let response = TokenResponse {
            access_token: "token".to_owned(),
            ..TokenResponse::default()
        };
        base.fire_on_get_token_success(&response);
        let error = GoogleServiceAuthError::from_service_error("oops");
        base.fire_on_get_token_failure(&error);

        let consumer = consumer.borrow();
        assert_eq!(1, consumer.successes.len());
        assert_eq!("token", consumer.successes[0].access_token);
        assert_eq!(1, consumer.failures.len());
        assert_eq!(error, consumer.failures[0]);
    }

    #[test]
    fn fire_functions_skip_a_dropped_consumer() {
        let consumer = Rc::new(RefCell::new(RecordingConsumer::default()));
        let base = FetcherBase::new(Rc::downgrade(&consumer) as ConsumerRef);
        drop(consumer);
        base.fire_on_get_token_success(&TokenResponse::default());
        base.fire_on_get_token_failure(&GoogleServiceAuthError::default());
    }

    #[test]
    fn latencies_default_to_none() {
        assert_eq!(
            Latencies::default(),
            Latencies {
                network: None,
                challenge_signing: None
            }
        );
    }
}
