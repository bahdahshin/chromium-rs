// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/request_sender.h` and
//! `request_sender.cc`.
//!
//! [`RequestSender`] sends one request to a list of URLs in order, until one
//! of them succeeds or all of them have failed. It can sign the request and
//! check the signature of the response with CUP.
//!
//! The C++ class posts its steps to the sequence it runs on with
//! `base::SequencedTaskRunner::GetCurrentDefault()`. Here the runner is given
//! in [`RequestSenderContext`]. The crypto, the clock and the metrics are
//! given the same way. See the crate documentation for the differences.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::Clock;
use components_affiliations_s1::cup::{Cup, MlDsa44Verifier};
use components_bookmarks_s2::update_client_metrics::{
    record_cup_validation_result, record_cup_validation_time,
};
use components_safe_browsing_s6::task_runner::SequencedTaskRunner;
use components_update_client_s1::network::{
    NetworkFetcher, NetworkFetcherFactory, PostRequestCompleteCallback, ProgressCallback,
    ResponseStartedCallback,
};
use components_update_client_s1::update_client_errors::{ProtocolError, ServiceError};
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::KeyLibrary;
use third_party_api::crypto::SecureRandom;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

use crate::cup_public_key::CUP_PUBLIC_KEY;

/// `kCupKeyVersion`.
const CUP_KEY_VERSION: i32 = 16;

/// `kContentType`: the content type for all protocol requests.
const CONTENT_TYPE: &str = "application/json";

/// `kMaxRetryAfterSec`: the largest `X-Retry-After` value that is honored, in
/// seconds (24 hours).
pub const MAX_RETRY_AFTER_SEC: i32 = 24 * 60 * 60;

/// `RequestSender::RequestSenderCallback`: `(error, response, retry_after_sec)`.
/// If `error` is 0, the response is in `response`. `retry_after_sec` is -1
/// when the header is missing, not trusted, or not valid.
pub type RequestSenderCallback = Box<dyn FnOnce(i32, &str, i32)>;

/// The crypto that CUP needs: the primitives for the hashes, the random bytes
/// for the nonces, and the signature check. The caller supplies them.
pub trait CupCrypto {
    /// The hashes and the HMAC.
    fn primitives(&self) -> &dyn Primitives;
    /// The random bytes for the nonces.
    fn random(&self) -> &dyn SecureRandom;
    /// The ML-DSA-44 signature check.
    fn verifier(&self) -> &dyn MlDsa44Verifier;
}

/// What the sender needs from its caller.
pub struct RequestSenderContext {
    /// `fetcher_factory`: creates the fetcher of each request.
    pub fetcher_factory: Rc<dyn NetworkFetcherFactory>,
    /// The sequence that the sender runs on: the C++ `GetCurrentDefault()`.
    pub task_runner: Rc<dyn SequencedTaskRunner>,
    /// The clock that times the CUP validation.
    pub clock: Rc<dyn Clock>,
    /// The histograms that the CUP validation records.
    pub histograms: Histograms,
    /// The crypto of CUP.
    pub crypto: Rc<dyn CupCrypto>,
}

/// `update_client::RequestSender`. Use it through an `Rc`, as the C++ class
/// is reference counted: the callbacks of the fetcher hold a reference.
pub struct RequestSender {
    task_runner: Rc<dyn SequencedTaskRunner>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    crypto: Rc<dyn CupCrypto>,
    fetcher_factory: RefCell<Option<Rc<dyn NetworkFetcherFactory>>>,
    urls: RefCell<Vec<GURL>>,
    request_extra_headers: RefCell<BTreeMap<String, String>>,
    request_body: RefCell<String>,
    use_signing: Cell<bool>,
    request_sender_callback: RefCell<Option<RequestSenderCallback>>,
    /// `cur_url_` as an index into `urls`.
    cur_url: Cell<usize>,
    network_fetcher: RefCell<Option<Rc<dyn NetworkFetcher>>>,
    signer: RefCell<Cup>,
    response_code: Cell<i32>,
}

/// The values that a finished request gives to `SendInternalComplete`.
struct FetchResult {
    error: i32,
    response_body: String,
    response_etag: String,
    response_cup_server_proof: String,
    retry_after_sec: i32,
}

impl RequestSender {
    /// `RequestSender(scoped_refptr<NetworkFetcherFactory>)`. The CUP key is
    /// the ML-DSA-44 key of `request_sender.cc`, which `lib` parses, as the
    /// C++ `BuildSigner` does.
    ///
    /// # Panics
    ///
    /// Panics if the CUP key cannot be parsed, as the C++ `CHECK`s do.
    pub fn new<L: KeyLibrary>(context: RequestSenderContext, lib: &L) -> Rc<RequestSender> {
        Rc::new(RequestSender {
            task_runner: context.task_runner,
            clock: context.clock,
            histograms: context.histograms,
            crypto: context.crypto,
            fetcher_factory: RefCell::new(Some(context.fetcher_factory)),
            urls: RefCell::new(Vec::new()),
            request_extra_headers: RefCell::new(BTreeMap::new()),
            request_body: RefCell::new(String::new()),
            use_signing: Cell::new(false),
            request_sender_callback: RefCell::new(None),
            cur_url: Cell::new(0),
            network_fetcher: RefCell::new(None),
            signer: RefCell::new(build_signer(lib)),
            response_code: Cell::new(-1),
        })
    }

    /// `Send`: starts the request. `use_signing` enables CUP signing of the
    /// request and its response. Returns a closure that cancels the request.
    pub fn send(
        self: &Rc<Self>,
        urls: Vec<GURL>,
        request_extra_headers: BTreeMap<String, String>,
        request_body: String,
        use_signing: bool,
        request_sender_callback: RequestSenderCallback,
    ) -> Box<dyn FnOnce()> {
        *self.urls.borrow_mut() = urls;
        *self.request_extra_headers.borrow_mut() = request_extra_headers;
        *self.request_body.borrow_mut() = request_body;
        self.use_signing.set(use_signing);
        *self.request_sender_callback.borrow_mut() = Some(request_sender_callback);

        if self.urls.borrow().is_empty() {
            self.handle_send_error(ProtocolError::MissingUrls as i32, 0);
            return Box::new(|| {});
        }

        self.cur_url.set(0);
        self.send_internal();
        let this = self.clone();
        Box::new(move || this.cancel())
    }

    /// `SendInternal`: starts the request to the current URL.
    fn send_internal(self: &Rc<Self>) {
        let cur = self.cur_url.get();
        let mut url = match self.urls.borrow().get(cur) {
            Some(url) => url.clone(),
            None => panic!("CHECK(cur_url_ != urls_.end()) failed"),
        };
        assert!(url.is_valid(), "CHECK(cur_url_->is_valid()) failed");

        if self.use_signing.get() {
            let body = self.request_body.borrow().clone();
            let crypto = self.crypto.as_ref();
            let query = self.signer.borrow_mut().prepare_request_parameters(
                crypto.primitives(),
                crypto.random(),
                &body,
            );
            url = build_update_url(&url, &query);
        }

        let factory = self.fetcher_factory.borrow().clone();
        let Some(factory) = factory else {
            // The request was cancelled.
            return;
        };

        match factory.create() {
            None => {
                *self.network_fetcher.borrow_mut() = None;
                self.post_send_internal_complete(FetchResult {
                    error: ProtocolError::UrlFetcherFailed as i32,
                    response_body: String::new(),
                    response_etag: String::new(),
                    response_cup_server_proof: String::new(),
                    retry_after_sec: 0,
                });
            }
            Some(boxed) => {
                let fetcher: Rc<dyn NetworkFetcher> = Rc::from(boxed);
                *self.network_fetcher.borrow_mut() = Some(fetcher.clone());

                let headers = self.request_extra_headers.borrow().clone();
                let body = self.request_body.borrow().clone();

                let started_self = self.clone();
                let response_started: ResponseStartedCallback =
                    Rc::new(move |response_code: i32, content_length: i64| {
                        started_self.on_response_started(response_code, content_length);
                    });
                let progress: ProgressCallback = Rc::new(|_: i64| {});
                let complete_self = self.clone();
                let original_url = url.clone();
                let complete: PostRequestCompleteCallback = Box::new(
                    move |response_body: Option<String>,
                          net_error: i32,
                          header_etag: &str,
                          xheader_cup_server_proof: &str,
                          header_set_cookie: &str,
                          xheader_retry_after_sec: i64| {
                        complete_self.on_network_fetcher_complete(
                            &original_url,
                            response_body,
                            net_error,
                            header_etag,
                            xheader_cup_server_proof,
                            header_set_cookie,
                            xheader_retry_after_sec,
                        );
                    },
                );
                fetcher.post_request(
                    &url,
                    &body,
                    CONTENT_TYPE,
                    &headers,
                    response_started,
                    progress,
                    complete,
                );
            }
        }
    }

    /// `SendInternalComplete`: checks the result of one request, and either
    /// reports it, or goes on to the next URL.
    fn send_internal_complete(self: &Rc<Self>, result: FetchResult) {
        let FetchResult {
            mut error,
            response_body,
            response_etag,
            response_cup_server_proof,
            retry_after_sec,
        } = result;

        if error == 0 {
            if !self.use_signing.get() {
                self.post_callback(0, response_body, retry_after_sec);
                return;
            }

            let start_time = self.clock.now_ticks();
            let valid = {
                let crypto = self.crypto.as_ref();
                self.signer.borrow().validate_response(
                    crypto.primitives(),
                    crypto.verifier(),
                    response_body.as_bytes(),
                    select_cup_server_proof(&response_cup_server_proof, &response_etag),
                )
            };
            let elapsed = self.clock.now_ticks() - start_time;
            record_cup_validation_result(&self.histograms, valid);
            record_cup_validation_time(&self.histograms, elapsed);
            if valid {
                self.post_callback(0, response_body, retry_after_sec);
                return;
            }

            error = ProtocolError::ResponseNotTrusted as i32;
        }

        assert!(error != 0, "CHECK(error) failed");

        // A positive `retry_after_sec` is a hint from the server that the
        // client should not send further requests until the cooldown has
        // expired. Otherwise the next URL is tried.
        if retry_after_sec <= 0 {
            let next = self.cur_url.get() + 1;
            self.cur_url.set(next);
            if next != self.urls.borrow().len() {
                let this = self.clone();
                self.task_runner
                    .post_task(Box::new(move || this.send_internal()));
                return;
            }
        }

        self.handle_send_error(error, retry_after_sec);
    }

    /// `OnResponseStarted`: remembers the response code.
    fn on_response_started(&self, response_code: i32, _content_length: i64) {
        self.response_code.set(response_code);
    }

    /// `OnNetworkFetcherComplete`: turns the result of the fetcher into an
    /// error code, and the `X-Retry-After` value into a delay.
    #[allow(clippy::too_many_arguments)]
    fn on_network_fetcher_complete(
        self: &Rc<Self>,
        original_url: &GURL,
        response_body: Option<String>,
        net_error: i32,
        header_etag: &str,
        xheader_cup_server_proof: &str,
        _header_set_cookie: &str,
        xheader_retry_after_sec: i64,
    ) {
        let response_code = self.response_code.get();
        let error = if net_error == 0 && response_code == 200 {
            0
        } else if response_code != -1 {
            response_code
        } else {
            net_error
        };

        // The header is honored only over a secure connection.
        let retry_after_sec = if original_url.scheme_is_cryptographic() && error >= 0 {
            saturated_cast_i32(xheader_retry_after_sec).min(MAX_RETRY_AFTER_SEC)
        } else {
            -1
        };

        self.post_send_internal_complete(FetchResult {
            error,
            response_body: response_body.unwrap_or_default(),
            response_etag: header_etag.to_owned(),
            response_cup_server_proof: xheader_cup_server_proof.to_owned(),
            retry_after_sec,
        });
    }

    /// `PostTask(SendInternalComplete)`.
    fn post_send_internal_complete(self: &Rc<Self>, result: FetchResult) {
        let this = self.clone();
        self.task_runner
            .post_task(Box::new(move || this.send_internal_complete(result)));
    }

    /// `HandleSendError`: reports an error, with no response.
    fn handle_send_error(&self, error: i32, retry_after_sec: i32) {
        self.post_callback(error, String::new(), retry_after_sec);
    }

    /// Posts the callback that `TakeRequestSenderCallback` takes, with the
    /// result. The callback is taken now, as the C++ `BindOnce` does.
    fn post_callback(&self, error: i32, response: String, retry_after_sec: i32) {
        let callback = self.take_request_sender_callback();
        self.task_runner.post_task(Box::new(move || {
            callback(error, &response, retry_after_sec);
        }));
    }

    /// `Cancel`: reports the cancellation, and drops the fetcher and the
    /// factory.
    fn cancel(&self) {
        self.handle_send_error(ServiceError::Cancelled as i32, 0);
        *self.network_fetcher.borrow_mut() = None;
        *self.fetcher_factory.borrow_mut() = None;
    }

    /// `TakeRequestSenderCallback`: returns the callback and leaves a no-op in
    /// its place, so that a second call does nothing.
    fn take_request_sender_callback(&self) -> RequestSenderCallback {
        let taken = self.request_sender_callback.borrow_mut().take();
        taken.unwrap_or_else(|| Box::new(|_: i32, _: &str, _: i32| {}))
    }
}

/// `SelectCupServerProof`: the CUP proof, or the ETag if the proof is empty.
fn select_cup_server_proof<'a>(
    response_cup_server_proof: &'a str,
    response_etag: &'a str,
) -> &'a str {
    if response_cup_server_proof.is_empty() {
        response_etag
    } else {
        response_cup_server_proof
    }
}

/// `BuildSigner()`: the CUP signer for the built-in key.
fn build_signer<L: KeyLibrary>(lib: &L) -> Cup {
    Cup::new(CUP_KEY_VERSION, &CUP_PUBLIC_KEY, lib)
}

/// `base::saturated_cast<int>` for an `int64_t`.
fn saturated_cast_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

/// `RequestSender::BuildUpdateUrl`: appends `query_params` to the query of
/// `url`, after a `&` if the URL already has a query.
fn build_update_url(url: &GURL, query_params: &str) -> GURL {
    let query_string: Vec<u8> = if url.has_query() {
        let mut query = url.get_query();
        query.push(b'&');
        query.extend_from_slice(query_params.as_bytes());
        query
    } else {
        query_params.as_bytes().to_vec()
    };
    let mut replacements = Replacements::<u8>::default();
    replacements.set_query_str(&query_string);
    url.replace_components(&url_parse_s1::Url::default(), &replacements)
}

#[cfg(test)]
mod tests;
