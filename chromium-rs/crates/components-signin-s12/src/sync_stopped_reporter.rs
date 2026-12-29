// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/sync_stopped_reporter.{h,cc}`.
//!
//! Informs the sync server that sync has been disabled on this device. The
//! request is sent with a `SimpleURLLoader` on a `SharedURLLoaderFactory`, and
//! a 10 second timer bounds it. Those two are taken as the traits of this
//! module. Dropping an in-flight loader handle cancels the request, and
//! dropping the timer handle stops the timer, as in the C++ destructors.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_proto::components::sync::protocol::sync::{EventRequest, SyncDisabledEvent};
use chromium_proto::wire::Message;
use google_apis_common_s1::credentials_mode::get_omit_credentials_mode_for_gaia_requests;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use url_s2::gurl::GURL;

/// `net::OK`.
const NET_OK: i32 = 0;

const EVENT_ENDPOINT: &str = "event";

/// The request is tiny, so even on poor connections 10 seconds should be
/// plenty of time. Since sync is off when this request is started, we don't
/// want anything sync-related hanging around for very long from a human
/// perspective either.
const REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_secs(10);

/// A request to send, as `network::ResourceRequest` and the
/// `SimpleURLLoader` settings of the C++ code describe it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncStoppedRequest {
    pub url: GURL,
    pub load_flags: i32,
    pub credentials_mode: CredentialsMode,
    pub method: &'static str,
    pub authorization: String,
    pub user_agent: String,
    pub body: Vec<u8>,
    pub body_content_type: &'static str,
    /// `SetAllowHttpErrorResults(true)`.
    pub allow_http_error_results: bool,
}

/// What a finished `SimpleURLLoader` reports: `DownloadHeadersOnly`'s headers
/// and `NetError()`.
#[derive(Clone, Debug)]
pub struct LoaderOutcome {
    pub headers: Option<Arc<HttpResponseHeaders>>,
    pub net_error: i32,
}

/// `network::SharedURLLoaderFactory` plus `SimpleURLLoader::DownloadHeadersOnly`.
pub trait SharedUrlLoaderFactory {
    /// Starts the request and calls `on_complete` once the headers are in or the
    /// request failed. The returned handle cancels the request when dropped.
    fn download_headers_only(
        &self,
        request: SyncStoppedRequest,
        on_complete: Box<dyn FnOnce(LoaderOutcome)>,
    ) -> Box<dyn Any>;
}

/// `base::OneShotTimer`: runs `task` once after `delay`. Dropping the returned
/// handle stops the timer.
pub trait OneShotTimerFactory {
    fn start(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) -> Box<dyn Any>;
}

/// The `Sync.SyncStoppedURLFetchTimedOut2` histogram.
const TIMED_OUT_HISTOGRAM: &str = "Sync.SyncStoppedURLFetchTimedOut2";
/// The `Sync.SyncStoppedURLFetchResponse2` histogram.
const RESPONSE_HISTOGRAM: &str = "Sync.SyncStoppedURLFetchResponse2";

fn log_sync_stopped_request_timeout(histograms: &Histograms, timed_out: bool) {
    histograms.record(TIMED_OUT_HISTOGRAM, i64::from(timed_out));
}

fn log_sync_stopped_request_result(
    histograms: &Histograms,
    headers: Option<&HttpResponseHeaders>,
    net_error_code: i32,
) {
    let http_status_code = headers.map_or(-1, |headers| headers.response_code());

    let request_succeeded = net_error_code == NET_OK && http_status_code != -1;
    if request_succeeded {
        log_sync_stopped_request_timeout(histograms, false);
    }
    let sample = if request_succeeded {
        http_status_code
    } else {
        net_error_code
    };
    histograms.record(RESPONSE_HISTOGRAM, i64::from(sample));
}

/// `GetSyncEventURL(sync_service_url)`: the path of the service with `event`
/// appended after a `/`. The rest of the URL is kept.
pub fn get_sync_event_url(sync_service_url: &GURL) -> GURL {
    let mut path = sync_service_url.path().to_vec();
    if path.last() != Some(&b'/') {
        path.push(b'/');
    }
    path.extend_from_slice(EVENT_ENDPOINT.as_bytes());

    let mut replacements = url_s1::url_canon::Replacements::<u8>::default();
    replacements.set_path_str(&path);
    sync_service_url.replace_components(&url_parse_s1::Url::default(), &replacements)
}

/// Manages informing the sync server that sync has been disabled.
pub struct SyncStoppedReporter {
    weak_self: Weak<Self>,
    sync_event_url: GURL,
    user_agent: String,
    url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
    timer_factory: Rc<dyn OneShotTimerFactory>,
    histograms: Histograms,
    simple_url_loader: RefCell<Option<Box<dyn Any>>>,
    timer: RefCell<Option<Box<dyn Any>>>,
}

impl SyncStoppedReporter {
    /// `sync_service_url` and `user_agent` must not be empty, as the C++ DCHECKs
    /// say.
    pub fn new(
        sync_service_url: &GURL,
        user_agent: &str,
        url_loader_factory: Rc<dyn SharedUrlLoaderFactory>,
        timer_factory: Rc<dyn OneShotTimerFactory>,
        histograms: Histograms,
    ) -> Rc<Self> {
        debug_assert!(!sync_service_url.is_empty());
        debug_assert!(!user_agent.is_empty());
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            sync_event_url: get_sync_event_url(sync_service_url),
            user_agent: user_agent.to_owned(),
            url_loader_factory,
            timer_factory,
            histograms,
            simple_url_loader: RefCell::new(None),
            timer: RefCell::new(None),
        })
    }

    /// Informs the sync server that sync was stopped on this device.
    pub fn report_sync_stopped(&self, access_token: &str, cache_guid: &str, birthday: &str) {
        debug_assert!(!access_token.is_empty());
        debug_assert!(!cache_guid.is_empty());
        debug_assert!(!birthday.is_empty());

        // Make the request proto with the GUID identifying this client.
        let event_request = EventRequest {
            sync_disabled: Some(SyncDisabledEvent {
                cache_guid: Some(cache_guid.to_owned()),
                store_birthday: Some(birthday.to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let msg = event_request.encode();

        let request = SyncStoppedRequest {
            url: self.sync_event_url.clone(),
            load_flags: LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE,
            credentials_mode: get_omit_credentials_mode_for_gaia_requests(),
            method: "POST",
            authorization: format!("Bearer {access_token}"),
            user_agent: self.user_agent.clone(),
            body: msg,
            body_content_type: "application/octet-stream",
            allow_http_error_results: true,
        };

        let weak = self.weak_self.clone();
        let loader = self.url_loader_factory.download_headers_only(
            request,
            Box::new(move |outcome| {
                if let Some(reporter) = weak.upgrade() {
                    reporter.on_simple_loader_complete(outcome);
                }
            }),
        );
        // Replacing the old handle cancels an earlier request, as in C++.
        let previous = self.simple_url_loader.replace(Some(loader));
        drop(previous);

        let weak = self.weak_self.clone();
        let timer = self.timer_factory.start(
            REQUEST_TIMEOUT,
            Box::new(move || {
                if let Some(reporter) = weak.upgrade() {
                    reporter.on_timeout();
                }
            }),
        );
        let previous = self.timer.replace(Some(timer));
        drop(previous);
    }

    fn on_simple_loader_complete(&self, outcome: LoaderOutcome) {
        debug_assert!(self.simple_url_loader.borrow().is_some());
        log_sync_stopped_request_result(
            &self.histograms,
            outcome.headers.as_deref(),
            outcome.net_error,
        );
        // Take the handles out and end the borrows before they are dropped.
        let loader = self.simple_url_loader.borrow_mut().take();
        drop(loader);
        let timer = self.timer.borrow_mut().take();
        drop(timer);
    }

    fn on_timeout(&self) {
        log_sync_stopped_request_timeout(&self.histograms, true);
        let loader = self.simple_url_loader.borrow_mut().take();
        drop(loader);
    }

    /// The URL that the request is sent to.
    pub fn sync_event_url(&self) -> &GURL {
        &self.sync_event_url
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::Cell;
    use std::collections::VecDeque;

    use net_http_s1::http_response_headers::Builder;
    use net_http_s1::http_version::HttpVersion;

    const TEST_URL: &str = "http://chromium.org/test";
    const TEST_URL_TRAILING_SLASH: &str = "http://chromium.org/test/";
    const EVENT_URL: &str = "http://chromium.org/test/event";
    const TEST_USER_AGENT: &str = "the_fifth_element";
    const AUTH_TOKEN: &str = "multipass";
    const CACHE_GUID: &str = "leeloo";
    const BIRTHDAY: &str = "2263";

    struct PendingRequest {
        id: u64,
        on_complete: Box<dyn FnOnce(LoaderOutcome)>,
    }

    type PendingList = Rc<RefCell<VecDeque<PendingRequest>>>;

    /// Cancels its request when dropped, as the `SimpleURLLoader` does.
    struct CancelOnDrop {
        id: u64,
        pending: PendingList,
    }

    impl Drop for CancelOnDrop {
        fn drop(&mut self) {
            let removed: Vec<PendingRequest> = {
                let mut pending = self.pending.borrow_mut();
                let (cancelled, kept): (Vec<_>, Vec<_>) =
                    pending.drain(..).partition(|request| request.id == self.id);
                pending.extend(kept);
                cancelled
            };
            drop(removed);
        }
    }

    /// Stands in for `network::TestURLLoaderFactory`. A request stays pending
    /// until `run_until_idle` delivers the response added with `add_response`.
    #[derive(Default)]
    struct FakeLoaderFactory {
        pending: PendingList,
        next_id: Cell<u64>,
        response_code: Cell<Option<i32>>,
        requests: RefCell<Vec<SyncStoppedRequest>>,
    }

    impl FakeLoaderFactory {
        fn add_response(&self, code: i32) {
            self.response_code.set(Some(code));
        }

        fn run_until_idle(&self) {
            let Some(code) = self.response_code.get() else {
                return;
            };
            loop {
                let next = self.pending.borrow_mut().pop_front();
                let Some(request) = next else {
                    break;
                };
                let headers =
                    Builder::new(HttpVersion::new(1, 1), code.to_string().as_bytes()).build();
                (request.on_complete)(LoaderOutcome {
                    headers: Some(headers),
                    net_error: NET_OK,
                });
            }
        }
    }

    impl SharedUrlLoaderFactory for FakeLoaderFactory {
        fn download_headers_only(
            &self,
            request: SyncStoppedRequest,
            on_complete: Box<dyn FnOnce(LoaderOutcome)>,
        ) -> Box<dyn Any> {
            self.requests.borrow_mut().push(request);
            let id = self.next_id.get();
            self.next_id.set(id + 1);
            self.pending
                .borrow_mut()
                .push_back(PendingRequest { id, on_complete });
            Box::new(CancelOnDrop {
                id,
                pending: self.pending.clone(),
            })
        }
    }

    struct PendingTimer {
        id: u64,
        remaining: TimeDelta,
        task: Box<dyn FnOnce()>,
    }

    /// Stands in for a `base::OneShotTimer` on a mock clock.
    #[derive(Default)]
    struct FakeTimers {
        next_id: Cell<u64>,
        pending: Rc<RefCell<Vec<PendingTimer>>>,
    }

    struct CancelTimerOnDrop {
        id: u64,
        pending: Rc<RefCell<Vec<PendingTimer>>>,
    }

    impl Drop for CancelTimerOnDrop {
        fn drop(&mut self) {
            let removed: Vec<PendingTimer> = {
                let mut pending = self.pending.borrow_mut();
                let (cancelled, kept): (Vec<_>, Vec<_>) =
                    pending.drain(..).partition(|timer| timer.id == self.id);
                pending.extend(kept);
                cancelled
            };
            drop(removed);
        }
    }

    impl FakeTimers {
        fn fast_forward_by(&self, delta: TimeDelta) {
            let mut elapsed = TimeDelta::ZERO;
            while elapsed < delta {
                let step = {
                    let pending = self.pending.borrow();
                    pending
                        .iter()
                        .map(|timer| timer.remaining)
                        .min()
                        .map(|next| next.min(delta - elapsed))
                };
                let Some(step) = step else {
                    break;
                };
                elapsed += step;
                let due: Vec<PendingTimer> = {
                    let mut pending = self.pending.borrow_mut();
                    let mut due = Vec::new();
                    let mut kept = Vec::new();
                    for mut timer in pending.drain(..) {
                        timer.remaining -= step;
                        if timer.remaining <= TimeDelta::ZERO {
                            due.push(timer);
                        } else {
                            kept.push(timer);
                        }
                    }
                    pending.extend(kept);
                    due
                };
                for timer in due {
                    (timer.task)();
                }
            }
        }
    }

    impl OneShotTimerFactory for FakeTimers {
        fn start(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) -> Box<dyn Any> {
            let id = self.next_id.get();
            self.next_id.set(id + 1);
            self.pending.borrow_mut().push(PendingTimer {
                id,
                remaining: delay,
                task,
            });
            Box::new(CancelTimerOnDrop {
                id,
                pending: self.pending.clone(),
            })
        }
    }

    struct Fixture {
        factory: Rc<FakeLoaderFactory>,
        timers: Rc<FakeTimers>,
        histograms: Histograms,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                factory: Rc::new(FakeLoaderFactory::default()),
                timers: Rc::new(FakeTimers::default()),
                histograms: Histograms::default(),
            }
        }

        fn reporter(&self, url: &str) -> Rc<SyncStoppedReporter> {
            SyncStoppedReporter::new(
                &url_parse_s1::gurl(url),
                TEST_USER_AGENT,
                self.factory.clone(),
                self.timers.clone(),
                self.histograms.clone(),
            )
        }
    }

    #[test]
    fn event_url() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(TEST_URL);
        reporter.report_sync_stopped(AUTH_TOKEN, CACHE_GUID, BIRTHDAY);
        let requests = fixture.factory.requests.borrow();
        assert_eq!(requests[0].url.spec(), EVENT_URL.as_bytes());
    }

    #[test]
    fn event_url_with_slash() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(TEST_URL_TRAILING_SLASH);
        reporter.report_sync_stopped(AUTH_TOKEN, CACHE_GUID, BIRTHDAY);
        let requests = fixture.factory.requests.borrow();
        assert_eq!(requests[0].url.spec(), EVENT_URL.as_bytes());
    }

    #[test]
    fn fetcher_configuration() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(TEST_URL);
        reporter.report_sync_stopped(AUTH_TOKEN, CACHE_GUID, BIRTHDAY);
        let requests = fixture.factory.requests.borrow();
        let request = &requests[0];
        assert_eq!(request.authorization, format!("Bearer {AUTH_TOKEN}"));
        assert_eq!(request.user_agent, TEST_USER_AGENT);
        assert_eq!(request.url.spec(), EVENT_URL.as_bytes());

        let event_request = EventRequest::decode(&request.body).unwrap_or_default();
        let disabled = event_request.sync_disabled.unwrap_or_default();
        assert_eq!(disabled.cache_guid.as_deref(), Some(CACHE_GUID));
        assert_eq!(disabled.store_birthday.as_deref(), Some(BIRTHDAY));
    }

    #[test]
    fn happy_case() {
        let fixture = Fixture::new();
        fixture.factory.add_response(200);
        let reporter = fixture.reporter(TEST_URL);
        reporter.report_sync_stopped(AUTH_TOKEN, CACHE_GUID, BIRTHDAY);
        fixture.factory.run_until_idle();
        assert_eq!(
            fixture
                .histograms
                .samples("Sync.SyncStoppedURLFetchResponse2"),
            vec![200]
        );
        assert_eq!(
            fixture
                .histograms
                .samples("Sync.SyncStoppedURLFetchTimedOut2"),
            vec![0]
        );
    }

    #[test]
    fn server_not_found() {
        let fixture = Fixture::new();
        fixture.factory.add_response(404);
        let reporter = fixture.reporter(TEST_URL);
        reporter.report_sync_stopped(AUTH_TOKEN, CACHE_GUID, BIRTHDAY);
        fixture.factory.run_until_idle();
        assert_eq!(
            fixture
                .histograms
                .samples("Sync.SyncStoppedURLFetchResponse2"),
            vec![404]
        );
        assert_eq!(
            fixture
                .histograms
                .samples("Sync.SyncStoppedURLFetchTimedOut2"),
            vec![0]
        );
    }

    #[test]
    fn timeout() {
        let fixture = Fixture::new();
        // No response is added, so the request stays pending.
        let reporter = fixture.reporter(TEST_URL);
        reporter.report_sync_stopped(AUTH_TOKEN, CACHE_GUID, BIRTHDAY);
        // Trigger the timeout, 30 seconds should be more than enough.
        fixture.timers.fast_forward_by(TimeDelta::from_secs(30));
        assert_eq!(
            fixture
                .histograms
                .samples("Sync.SyncStoppedURLFetchTimedOut2"),
            vec![1]
        );
    }
}
