// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/proto_stream/oauth_stream_connection_delegate.{h,cc}`.
//!
//! The delegate decorates an inner [`StreamConnectionDelegate`]. Before each
//! connection attempt it attaches a bearer token of the primary account, and
//! it evicts a token that the server rejected with HTTP 401. It gives up
//! after a second 401 in a row, and a connection that is established starts
//! the count over.
//!
//! The token callback and the inner delegate are shared with the fetch through
//! `Rc`, and the callback holds a `Weak` reference: destroying the delegate
//! cancels the fetch, and the callback never runs.
//!
//! Differences from the C++: the histograms and the clock are passed in, in
//! place of the process globals. The inner delegate is kept in a `RefCell`,
//! so that the token callback can reach it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::TokenCallback;
use components_signin_s6::primary_account_access_token_fetcher::{
    Mode as AccessTokenFetchMode, PrimaryAccountAccessTokenFetcher,
};
use components_stream_transport_s1::stream_connection_delegate::{
    PrepareRequestCallback, StreamConnectionDelegate, StreamUploadBody,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s6::resource_request::ResourceRequest;

use crate::identity::IdentityManagerForStream;

/// The histogram of the token fetch latency, when the caller does not give one.
pub const DEFAULT_TOKEN_FETCH_LATENCY_HISTOGRAM: &str = "StreamTransport.OAuth.TokenFetchLatency";

/// After this many 401 responses in a row, the delegate stops retrying.
const MAX_CONSECUTIVE_AUTH_FAILURES: i32 = 2;

/// The state that the token callback also reaches.
struct Shared<I: IdentityManagerForStream> {
    inner: RefCell<Box<dyn StreamConnectionDelegate>>,
    identity_manager: Rc<I>,
    oauth_consumer_id: OAuthConsumerId,
    token_fetch_latency_histogram: String,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    // Live while a token fetch is in flight; dropping it cancels the fetch.
    token_fetcher: RefCell<Option<PrimaryAccountAccessTokenFetcher<I>>>,
    // The account and token of the current or last attempt, kept for cache
    // invalidation on 401 even if the primary account changes before then.
    last_token_account_id: RefCell<CoreAccountId>,
    last_access_token: RefCell<String>,
    // 401 rejections since the last established connection.
    consecutive_auth_failures: RefCell<i32>,
}

/// `OAuthStreamConnectionDelegate`.
pub struct OAuthStreamConnectionDelegate<I: IdentityManagerForStream> {
    shared: Rc<Shared<I>>,
}

impl<I: IdentityManagerForStream> OAuthStreamConnectionDelegate<I> {
    /// The constructor. An empty `token_fetch_latency_histogram` records nothing.
    ///
    /// # Panics
    ///
    /// Panics if the inner delegate is not given, as the C++ `CHECK` does. The
    /// identity manager is given by type.
    pub fn new(
        inner: Box<dyn StreamConnectionDelegate>,
        identity_manager: Rc<I>,
        oauth_consumer_id: OAuthConsumerId,
        token_fetch_latency_histogram: String,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                inner: RefCell::new(inner),
                identity_manager,
                oauth_consumer_id,
                token_fetch_latency_histogram,
                histograms,
                clock,
                token_fetcher: RefCell::new(None),
                last_token_account_id: RefCell::new(CoreAccountId::default()),
                last_access_token: RefCell::new(String::new()),
                consecutive_auth_failures: RefCell::new(0),
            }),
        }
    }
}

impl<I: IdentityManagerForStream> StreamConnectionDelegate for OAuthStreamConnectionDelegate<I> {
    fn on_message_dispatched(&mut self, message: &[u8]) {
        self.shared
            .inner
            .borrow_mut()
            .on_message_dispatched(message);
    }

    fn on_connection_established(&mut self) {
        *self.shared.consecutive_auth_failures.borrow_mut() = 0;
        self.shared.inner.borrow_mut().on_connection_established();
    }

    fn get_connection_request_body(&self) -> Option<StreamUploadBody> {
        // Auth adds no body of its own; the inner delegate's body passes through.
        self.shared.inner.borrow().get_connection_request_body()
    }

    /// `PrepareRequest()`. The token is requested in `kImmediate` mode: if the
    /// primary account or its refresh token is not available now, the attempt
    /// fails at once, and the backoff of the client owns the retry cadence.
    fn prepare_request(&mut self, request: Box<ResourceRequest>, callback: PrepareRequestCallback) {
        let account_id = self
            .shared
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin);
        let start_time = self.shared.clock.now_ticks();
        let weak: Weak<Shared<I>> = Rc::downgrade(&self.shared);
        let token_callback: TokenCallback = Box::new(move |error, access_token_info| {
            if let Some(shared) = weak.upgrade() {
                on_token_fetched(
                    &shared,
                    start_time,
                    account_id,
                    request,
                    callback,
                    error,
                    access_token_info,
                );
            }
        });
        let fetcher = PrimaryAccountAccessTokenFetcher::new_with_callback(
            self.shared.oauth_consumer_id,
            Rc::clone(&self.shared.identity_manager),
            token_callback,
            AccessTokenFetchMode::Immediate,
            ConsentLevel::Signin,
            Rc::clone(&self.shared.clock),
        );
        let previous = self.shared.token_fetcher.replace(Some(fetcher));
        drop(previous);
    }

    /// `ShouldRetryOnHttpFailure()`. A 401 is decided here; other codes are
    /// the inner delegate's decision.
    fn should_retry_on_http_failure(&self, response_code: i32) -> bool {
        if response_code != HttpStatusCode::HTTP_UNAUTHORIZED.0 {
            return self
                .shared
                .inner
                .borrow()
                .should_retry_on_http_failure(response_code);
        }

        // The server rejected the token of this attempt, so it is removed from
        // the cache unconditionally. Access tokens live for about an hour, and a
        // cached rejected token would be served again until then.
        let evicted = {
            let mut token = self.shared.last_access_token.borrow_mut();
            if token.is_empty() {
                None
            } else {
                let account_id =
                    std::mem::take(&mut *self.shared.last_token_account_id.borrow_mut());
                Some((account_id, std::mem::take(&mut *token)))
            }
        };
        if let Some((account_id, token)) = evicted {
            self.shared.identity_manager.remove_access_token_from_cache(
                &account_id,
                self.shared.oauth_consumer_id,
                &token,
            );
        }

        let mut failures = self.shared.consecutive_auth_failures.borrow_mut();
        *failures += 1;
        if *failures >= MAX_CONSECUTIVE_AUTH_FAILURES {
            // A permanent failure stops the client. The next 401 can only belong
            // to a later session, which starts over with the full retry budget.
            *failures = 0;
            return false;
        }
        true
    }
}

/// `OnTokenFetched()`: attaches the token and hands the request to the inner
/// delegate. An error ends the attempt with no request.
fn on_token_fetched<I: IdentityManagerForStream>(
    shared: &Rc<Shared<I>>,
    start_time: TimeTicks,
    account_id: CoreAccountId,
    mut request: Box<ResourceRequest>,
    callback: PrepareRequestCallback,
    error: GoogleServiceAuthError,
    access_token_info: AccessTokenInfo,
) {
    // The fetcher has finished, and is dropped here.
    let finished = shared.token_fetcher.borrow_mut().take();
    drop(finished);

    if error.state() != State::None {
        callback(None);
        return;
    }

    // Only successful fetches are recorded: an immediate failure, such as a
    // missing primary account, completes at once and would skew the latency.
    if !shared.token_fetch_latency_histogram.is_empty() {
        let latency = shared.clock.now_ticks() - start_time;
        shared
            .histograms
            .record(&shared.token_fetch_latency_histogram, latency.in_millis());
    }

    *shared.last_token_account_id.borrow_mut() = account_id;
    *shared.last_access_token.borrow_mut() = access_token_info.token.clone();
    let authorization = format!("Bearer {}", access_token_info.token);
    request
        .headers
        .set_header(b"Authorization", authorization.as_bytes());
    shared.inner.borrow_mut().prepare_request(request, callback);
}
