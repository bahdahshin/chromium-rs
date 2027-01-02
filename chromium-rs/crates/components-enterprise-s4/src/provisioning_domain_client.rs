// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/net/core/provisioning_domain_client.h` and
//! `.cc`: a client that fetches Provisioning Domain (PvD) JSON configurations
//! over HTTPS.
//!
//! The C++ class uses `network::SimpleURLLoader` and a `SharedURLLoaderFactory`.
//! Neither is in a crate of this workspace that this file can call, so the
//! loader is the trait [`PvdUrlLoader`]. Its implementation must do what
//! `SimpleURLLoader::DownloadToString` does with the options of
//! [`PvdLoadOptions`]: retry on HTTP 5xx up to `max_retries` times, deliver the
//! body and the status of HTTP error responses, and stop at `max_body_size`.
//! The total timeout is kept by this file, as in C++.
//!
//! Features are passed to the client as a [`FeatureList`] when it is made,
//! instead of being read from the process-wide feature state. The histograms
//! go to the [`Histograms`] given to the client.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeTicks};
use components_enterprise_s1::enterprise_net_features::{
    get_pvd_config_max_size_bytes, get_pvd_fetch_timeout,
};
use net_base_s2::load_flags::{LOAD_BYPASS_PROXY, LOAD_DISABLE_CERT_NETWORK_FETCHES};
use net_base_s2::net_error_list::{ERR_INVALID_URL, ERR_TIMED_OUT, OK};
use net_http_s1::http_request_headers::{HttpRequestHeaders, AUTHORIZATION};
use url_s2::gurl::GURL;

/// `enterprise_net::ProvisioningDomainClientFetchResult`. Its values are
/// histogram samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProvisioningDomainClientFetchResult {
    Success = 0,
    NetError = 1,
    HttpError = 2,
}

impl ProvisioningDomainClientFetchResult {
    /// `kMaxValue`, which is `kHttpError`.
    pub const MAX_VALUE: Self = Self::HttpError;
}

/// `enterprise_net::ProvisioningDomainClientError`. The default has
/// `net_error` 0 and `response_code` -1, as in the C++ struct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProvisioningDomainClientError {
    pub net_error: i32,
    pub response_code: i32,
}

impl Default for ProvisioningDomainClientError {
    fn default() -> Self {
        Self {
            net_error: 0,
            response_code: -1,
        }
    }
}

/// `base::expected<std::string, ProvisioningDomainClientError>`. The body is
/// bytes, as the C++ string is.
pub type ProvisioningDomainClientResult = Result<Vec<u8>, ProvisioningDomainClientError>;

/// `ProvisioningDomainClient::FetchCallback`.
pub type FetchCallback = Box<dyn FnOnce(ProvisioningDomainClientResult)>;

/// `ProvisioningDomainClient::Delegate`.
pub trait Delegate {
    /// Returns the extra HTTP request headers to attach to the fetch.
    fn get_extra_headers(&self) -> HttpRequestHeaders;
}

/// The request that the loader sends, as `network::ResourceRequest` has it
/// for this client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PvdRequest {
    pub url: GURL,
    pub method: &'static str,
    pub load_flags: i32,
    pub omit_credentials: bool,
    pub headers: HttpRequestHeaders,
}

/// The options that the C++ code sets on the `SimpleURLLoader`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PvdLoadOptions {
    /// `SetRetryOptions(max_retries, RETRY_ON_5XX)`.
    pub max_retries: u32,
    pub retry_on_5xx: bool,
    /// `SetAllowHttpErrorResults(true)`.
    pub allow_http_error_results: bool,
    /// The limit of `DownloadToString`.
    pub max_body_size: usize,
}

/// What the loader reports when the download is over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PvdLoadOutcome {
    /// `url_loader_->NetError()`.
    pub net_error: i32,
    /// The response code, or -1 when there are no response headers.
    pub response_code: i32,
    /// The body, as `DownloadToString` gives it: `None` on failure.
    pub body: Option<Vec<u8>>,
}

/// A download in progress. Dropping it cancels the download, and then the
/// completion callback never runs.
pub trait InFlightLoad {}

/// Stands in for `network::SimpleURLLoader` with a `SharedURLLoaderFactory`.
/// The completion callback is never run inside `start_download`.
pub trait PvdUrlLoader {
    fn start_download(
        &self,
        request: PvdRequest,
        options: PvdLoadOptions,
        on_complete: Box<dyn FnOnce(PvdLoadOutcome)>,
    ) -> Box<dyn InFlightLoad>;
}

const FETCH_RESULT_HISTOGRAM: &str = "Enterprise.ProvisioningDomainClient.FetchResult";
const NET_ERROR_HISTOGRAM: &str = "Enterprise.ProvisioningDomainClient.NetError";
const HTTP_RESPONSE_CODE_HISTOGRAM: &str = "Enterprise.ProvisioningDomainClient.HttpResponseCode";
const HTTP_LATENCY_HISTOGRAM: &str = "Enterprise.ProvisioningDomainClient.HttpLatency";

fn record_fetch_result_metrics(histograms: &Histograms, result: &ProvisioningDomainClientResult) {
    match result {
        Ok(_) => histograms.record(
            FETCH_RESULT_HISTOGRAM,
            ProvisioningDomainClientFetchResult::Success as i64,
        ),
        Err(error) if error.net_error != OK => {
            histograms.record(
                FETCH_RESULT_HISTOGRAM,
                ProvisioningDomainClientFetchResult::NetError as i64,
            );
            histograms.record(NET_ERROR_HISTOGRAM, -i64::from(error.net_error));
        }
        Err(error) => {
            histograms.record(
                FETCH_RESULT_HISTOGRAM,
                ProvisioningDomainClientFetchResult::HttpError as i64,
            );
            if error.response_code != -1 {
                histograms.record(HTTP_RESPONSE_CODE_HISTOGRAM, i64::from(error.response_code));
            }
        }
    }
}

struct Inner {
    url: GURL,
    delegate: Rc<dyn Delegate>,
    loader: Rc<dyn PvdUrlLoader>,
    queue: TaskQueue,
    histograms: Histograms,
    features: FeatureList,
    /// `url_loader_`: set while a request is in flight.
    url_loader: Option<Box<dyn InFlightLoad>>,
    /// `fetch_timeout_timer_`, as the id of the posted task.
    fetch_timeout: Option<TaskId>,
    fetch_start_time: Option<TimeTicks>,
    pending_callbacks: Vec<FetchCallback>,
}

/// Low-level HTTP client for Provisioning Domain configurations.
pub struct ProvisioningDomainClient {
    inner: Rc<RefCell<Inner>>,
}

impl ProvisioningDomainClient {
    /// `url`: the PvD endpoint to fetch. `delegate`: the source of extra
    /// headers. `loader`: the network loader. `queue`: the task queue for the
    /// timeout and the clock. `histograms`: where the metrics go. `features`:
    /// the feature state read for the timeout and the size limit.
    pub fn new(
        url: GURL,
        delegate: Rc<dyn Delegate>,
        loader: Rc<dyn PvdUrlLoader>,
        queue: TaskQueue,
        histograms: Histograms,
        features: FeatureList,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                url,
                delegate,
                loader,
                queue,
                histograms,
                features,
                url_loader: None,
                fetch_timeout: None,
                fetch_start_time: None,
                pending_callbacks: Vec::new(),
            })),
        }
    }

    /// Starts an HTTP GET with the headers of the delegate and the optional
    /// `access_token`. If a fetch is in flight, `callback` waits for its result.
    pub fn fetch(&self, access_token: Option<&str>, callback: FetchCallback) {
        let url_is_valid = self.inner.borrow().url.is_valid();
        if !url_is_valid {
            let result = Err(ProvisioningDomainClientError {
                net_error: ERR_INVALID_URL,
                response_code: -1,
            });
            record_fetch_result_metrics(&self.inner.borrow().histograms, &result);
            callback(result);
            return;
        }

        self.inner.borrow_mut().pending_callbacks.push(callback);

        // If a request is already in flight, the callback waits for it.
        if self.is_fetching() {
            return;
        }

        let (request, options, loader, queue, timeout) = {
            let inner = self.inner.borrow();
            let mut headers = HttpRequestHeaders::new();
            headers.merge_from(&inner.delegate.get_extra_headers());
            if let Some(token) = access_token.filter(|token| !token.is_empty()) {
                headers.set_header(AUTHORIZATION, format!("Bearer {token}").as_bytes());
            }
            let request = PvdRequest {
                url: inner.url.clone(),
                method: "GET",
                // Bypass the proxy and skip certificate fetches (AIA), so that
                // a PvD refresh does not wait on the paused NetworkContext.
                load_flags: LOAD_BYPASS_PROXY | LOAD_DISABLE_CERT_NETWORK_FETCHES,
                omit_credentials: true,
                headers,
            };
            let options = PvdLoadOptions {
                max_retries: 2,
                retry_on_5xx: true,
                allow_http_error_results: true,
                max_body_size: get_pvd_config_max_size_bytes(&inner.features),
            };
            let timeout = get_pvd_fetch_timeout(&inner.features);
            (
                request,
                options,
                Rc::clone(&inner.loader),
                inner.queue.clone(),
                timeout,
            )
        };

        // The timer bounds the whole fetch, including the loader's 5xx retries,
        // because the loader's own timeout starts again on every retry.
        let weak = Rc::downgrade(&self.inner);
        let timer_id = queue.post_delayed(timeout, move || {
            if let Some(inner) = weak.upgrade() {
                on_fetch_timeout(&inner);
            }
        });
        let start = queue.now_ticks();
        self.inner.borrow_mut().fetch_timeout = Some(timer_id);
        self.inner.borrow_mut().fetch_start_time = Some(start);

        let weak = Rc::downgrade(&self.inner);
        let handle = loader.start_download(
            request,
            options,
            Box::new(move |outcome| {
                if let Some(inner) = weak.upgrade() {
                    on_url_loader_complete(&inner, outcome);
                }
            }),
        );
        self.inner.borrow_mut().url_loader = Some(handle);
    }

    /// Cancels the request in flight, and drops the pending callbacks without
    /// running them.
    pub fn cancel(&self) {
        let (loader, callbacks) = stop_fetch(&self.inner);
        drop(loader);
        drop(callbacks);
    }

    /// Returns true while an HTTP request is in flight.
    pub fn is_fetching(&self) -> bool {
        self.inner.borrow().url_loader.is_some()
    }
}

impl Drop for ProvisioningDomainClient {
    fn drop(&mut self) {
        // Members are released after the destructor body: the loader, the
        // timer and the callbacks, none of which runs a callback.
        let (loader, callbacks) = stop_fetch(&self.inner);
        drop(loader);
        drop(callbacks);
    }
}

/// Stops the timer, ends the request, and clears the start time. Returns what
/// must be dropped after the borrow is released.
fn stop_fetch(inner: &Rc<RefCell<Inner>>) -> (Option<Box<dyn InFlightLoad>>, Vec<FetchCallback>) {
    let mut state = inner.borrow_mut();
    if let Some(id) = state.fetch_timeout.take() {
        state.queue.cancel(id);
    }
    let loader = state.url_loader.take();
    state.fetch_start_time = None;
    let callbacks = std::mem::take(&mut state.pending_callbacks);
    (loader, callbacks)
}

fn on_url_loader_complete(inner: &Rc<RefCell<Inner>>, outcome: PvdLoadOutcome) {
    let is_success = outcome.net_error == OK
        && outcome.body.is_some()
        && (200..=299).contains(&outcome.response_code);

    let result = match outcome.body {
        Some(body) if is_success => Ok(body),
        _ => Err(ProvisioningDomainClientError {
            net_error: outcome.net_error,
            response_code: outcome.response_code,
        }),
    };
    finish_fetch(inner, result);
}

/// `OnFetchTimeout`: the fetch took longer than the timeout.
fn on_fetch_timeout(inner: &Rc<RefCell<Inner>>) {
    finish_fetch(
        inner,
        Err(ProvisioningDomainClientError {
            net_error: ERR_TIMED_OUT,
            response_code: -1,
        }),
    );
}

/// `FinishFetch`: stops the timer, records the metrics, ends the request, and
/// runs the callbacks in the order they were added.
fn finish_fetch(inner: &Rc<RefCell<Inner>>, result: ProvisioningDomainClientResult) {
    let (loader, callbacks, start, histograms) = {
        let mut state = inner.borrow_mut();
        if let Some(id) = state.fetch_timeout.take() {
            state.queue.cancel(id);
        }
        record_fetch_result_metrics(&state.histograms, &result);
        let start = state.fetch_start_time.take();
        assert!(start.is_some(), "CHECK(fetch_start_time_.has_value())");
        let callbacks = std::mem::take(&mut state.pending_callbacks);
        let loader = state.url_loader.take();
        let now = state.queue.now_ticks();
        let start = start.unwrap_or(now);
        (loader, callbacks, now - start, state.histograms.clone())
    };
    histograms.record(HTTP_LATENCY_HISTOGRAM, start.in_millis());

    // The loader is released before the callbacks run, as in C++. A callback
    // may call `fetch`, so no borrow is held while they run.
    drop(loader);
    for callback in callbacks {
        callback(result.clone());
    }
}
