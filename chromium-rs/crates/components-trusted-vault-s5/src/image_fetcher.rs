// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/image_fetcher.{h,cc}`.
//!
//! `ImageFetcher` downloads feed images, with at most one request per fetch
//! id. The C++ uses `network::SimpleURLLoader` over a
//! `SharedURLLoaderFactory`. Those are not in any crate of this port that this
//! one can use, so the loader is the trait [`ImageUrlLoader`] and the factory
//! is the trait [`ImageUrlLoaderFactory`]. Dropping a loader cancels its
//! request, as dropping a `SimpleURLLoader` does.
//!
//! The C++ `virtual` methods `Fetch` and `Cancel` are inherent methods here.
//! The tracing calls (`TRACE_EVENT_BEGIN` and `TRACE_EVENT_END`) are left out.
//! Their track id is `GetTrackId`, which is kept.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use components_signin_s6::types::{ImageFetchId, NetworkResponse};
use net_base_s2::net_error_list::ERR_ABORTED;
use url_s2::gurl::GURL;

/// `ImageFetcher::ImageCallback`.
pub type ImageCallback = Box<dyn FnOnce(NetworkResponse)>;

/// The request of one image fetch: `network::ResourceRequest` with the fields
/// that this port sets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRequest {
    /// `resource_request->url`.
    pub url: GURL,
    /// `resource_request->method`: `"GET"`.
    pub method: &'static str,
    /// `resource_request->credentials_mode`: `kOmit`, so no cookies are sent.
    pub credentials_mode_omit: bool,
    /// The network traffic annotation tag, `"interest_feedv2_image_send"`.
    pub traffic_annotation: &'static str,
}

/// `network::SimpleURLLoader`, for the calls that the image fetcher makes.
pub trait ImageUrlLoader {
    /// `DownloadToString`. `on_complete` gets the body, or `None` if the
    /// download failed. Its size is limited to `max_body_size`. The download
    /// completes later: `on_complete` does not run inside this call.
    fn download_to_string(
        &mut self,
        max_body_size: usize,
        on_complete: Box<dyn FnOnce(Option<Vec<u8>>)>,
    );

    /// `ResponseInfo()->headers->response_code()`, or `None` if there are no
    /// response headers.
    fn response_code(&self) -> Option<i32>;

    /// `NetError()`.
    fn net_error(&self) -> i32;
}

/// `network::SimpleURLLoader::Create` over a `SharedURLLoaderFactory`.
pub trait ImageUrlLoaderFactory {
    /// Creates a loader for `request`. Nothing is sent until the loader starts.
    fn create_loader(&self, request: ImageRequest) -> Box<dyn ImageUrlLoader>;
}

/// `network::SimpleURLLoader::kMaxBoundedStringDownloadSize`.
pub const MAX_BOUNDED_STRING_DOWNLOAD_SIZE: usize = 1024 * 1024;

/// `ImageFetcher::PendingRequest`.
struct PendingRequest {
    loader: Option<Box<dyn ImageUrlLoader>>,
    callback: ImageCallback,
}

/// The state of an `ImageFetcher`, which the completion callbacks reach
/// through a weak pointer.
struct ImageFetcherState {
    /// `id_generator_`, which starts at 1, the first id after the invalid 0.
    next_id: u32,
    pending_requests: BTreeMap<ImageFetchId, PendingRequest>,
    url_loader_factory: Rc<dyn ImageUrlLoaderFactory>,
}

/// `feed::ImageFetcher`.
pub struct ImageFetcher {
    state: Rc<RefCell<ImageFetcherState>>,
}

impl ImageFetcher {
    /// `ImageFetcher::ImageFetcher`.
    pub fn new(url_loader_factory: Rc<dyn ImageUrlLoaderFactory>) -> Self {
        Self {
            state: Rc::new(RefCell::new(ImageFetcherState {
                next_id: 1,
                pending_requests: BTreeMap::new(),
                url_loader_factory,
            })),
        }
    }

    /// `ImageFetcher::Fetch`. Starts the download of `url` and returns its id.
    /// `callback` runs once, with the result, unless the fetch is cancelled.
    pub fn fetch(&mut self, url: &GURL, callback: ImageCallback) -> ImageFetchId {
        let id = {
            let mut state = self.state.borrow_mut();
            let id = ImageFetchId::from_unsafe_value(state.next_id);
            state.next_id = state.next_id.wrapping_add(1);
            id
        };

        let request = ImageRequest {
            url: url.clone(),
            method: "GET",
            credentials_mode_omit: true,
            traffic_annotation: "interest_feedv2_image_send",
        };
        let factory = self.state.borrow().url_loader_factory.clone();
        let loader = factory.create_loader(request);

        let inserted = self
            .state
            .borrow_mut()
            .pending_requests
            .insert(
                id,
                PendingRequest {
                    loader: Some(loader),
                    callback,
                },
            )
            .is_none();
        debug_assert!(inserted);

        // Take the loader out to start it: the start must not run with the
        // state borrowed, because the completion may run synchronously.
        let loader = self
            .state
            .borrow_mut()
            .pending_requests
            .get_mut(&id)
            .and_then(|pending| pending.loader.take());
        if let Some(mut loader) = loader {
            let weak = Rc::downgrade(&self.state);
            loader.download_to_string(
                MAX_BOUNDED_STRING_DOWNLOAD_SIZE,
                Box::new(move |response_data| on_fetch_complete(&weak, id, response_data)),
            );
            if let Some(pending) = self.state.borrow_mut().pending_requests.get_mut(&id) {
                pending.loader = Some(loader);
            }
        }
        id
    }

    /// `ImageFetcher::Cancel`. The loader is dropped before the callback runs,
    /// and the callback gets an empty body with `ERR_ABORTED`.
    pub fn cancel(&mut self, id: ImageFetchId) {
        let Some(request) = remove_pending(&self.state, id) else {
            return;
        };
        let PendingRequest { loader, callback } = request;
        // Cancel the fetch before running the callback.
        drop(loader);
        callback(NetworkResponse::new(Vec::new(), ERR_ABORTED));
    }

    /// `ImageFetcher::GetTrackId`: the id of the trace track of a fetch.
    ///
    /// The C++ adds the id to the address of the `ImageFetcher` object. This
    /// port adds it to the address of the shared state of the fetcher, which
    /// the fetcher holds in one `Rc`. The values differ, and only the trace
    /// track uses them.
    pub fn get_track_id(&self, id: ImageFetchId) -> u64 {
        let address = Rc::as_ptr(&self.state) as usize as u64;
        address.wrapping_add(u64::from(id.get_unsafe_value()))
    }
}

/// `ImageFetcher::OnFetchComplete`. Runs the callback of the fetch, if the
/// fetch is still pending and the fetcher still exists.
fn on_fetch_complete(
    weak: &Weak<RefCell<ImageFetcherState>>,
    id: ImageFetchId,
    response_data: Option<Vec<u8>>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    let Some(request) = remove_pending(&state, id) else {
        return;
    };
    drop(state);
    let PendingRequest { loader, callback } = request;

    let mut response = NetworkResponse::new(Vec::new(), 0);
    // The loader is in the pending request again before any download can
    // complete, because `fetch` puts it back right after starting it. So it is
    // always present here.
    if let Some(loader) = loader.as_ref() {
        response.status_code = loader.response_code().unwrap_or_else(|| loader.net_error());
    }
    if let Some(response_data) = response_data {
        response.response_bytes = response_data;
    }
    callback(response);
    drop(loader);
}

/// `ImageFetcher::RemovePending`: takes the pending request out of the map.
fn remove_pending(
    state: &Rc<RefCell<ImageFetcherState>>,
    id: ImageFetchId,
) -> Option<PendingRequest> {
    state.borrow_mut().pending_requests.remove(&id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::ERR_ACCESS_DENIED;
    use std::cell::Cell;

    type OnComplete = Box<dyn FnOnce(Option<Vec<u8>>)>;

    /// One request that the fake loader was asked to make.
    struct FakeRequest {
        request: ImageRequest,
        on_complete: RefCell<Option<OnComplete>>,
        response_code: Cell<Option<i32>>,
        net_error: Cell<i32>,
    }

    /// Records the requests, and lets a test answer them.
    #[derive(Default)]
    struct FakeFactory {
        requests: RefCell<Vec<Rc<FakeRequest>>>,
    }

    struct FakeLoader {
        record: Rc<FakeRequest>,
    }

    impl ImageUrlLoader for FakeLoader {
        fn download_to_string(
            &mut self,
            _max_body_size: usize,
            on_complete: Box<dyn FnOnce(Option<Vec<u8>>)>,
        ) {
            *self.record.on_complete.borrow_mut() = Some(on_complete);
        }

        fn response_code(&self) -> Option<i32> {
            self.record.response_code.get()
        }

        fn net_error(&self) -> i32 {
            self.record.net_error.get()
        }
    }

    impl ImageUrlLoaderFactory for FakeFactory {
        fn create_loader(&self, request: ImageRequest) -> Box<dyn ImageUrlLoader> {
            let record = Rc::new(FakeRequest {
                request,
                on_complete: RefCell::new(None),
                response_code: Cell::new(None),
                net_error: Cell::new(0),
            });
            self.requests.borrow_mut().push(record.clone());
            Box::new(FakeLoader { record })
        }
    }

    /// Answers the request `index`. A `code` of 0 or more is an HTTP status
    /// code; a negative one is a network error, with no body.
    fn respond(factory: &FakeFactory, index: usize, body: &str, code: i32) {
        let record = factory.requests.borrow()[index].clone();
        let on_complete = record.on_complete.borrow_mut().take();
        let Some(on_complete) = on_complete else {
            panic!("request {index} was not started");
        };
        if code >= 0 {
            record.response_code.set(Some(code));
            on_complete(Some(body.as_bytes().to_vec()));
        } else {
            record.net_error.set(code);
            on_complete(None);
        }
    }

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    type Received = Rc<RefCell<Option<NetworkResponse>>>;

    fn receiver() -> (Received, ImageCallback) {
        let received: Received = Rc::new(RefCell::new(None));
        let sink = received.clone();
        (
            received,
            Box::new(move |response| {
                *sink.borrow_mut() = Some(response);
            }),
        )
    }

    #[test]
    fn send_request_sends_valid_request() {
        let factory = Rc::new(FakeFactory::default());
        let mut fetcher = ImageFetcher::new(factory.clone());
        let (_received, callback) = receiver();
        fetcher.fetch(&url("https://example.com"), callback);
        respond(&factory, 0, "", 200);
        let request = factory.requests.borrow()[0].request.clone();
        assert_eq!(request.url, url("https://example.com"));
        assert_eq!(request.method, "GET");
        assert!(request.credentials_mode_omit);
        assert_eq!(request.traffic_annotation, "interest_feedv2_image_send");
    }

    #[test]
    fn send_request_receives_net_error() {
        let factory = Rc::new(FakeFactory::default());
        let mut fetcher = ImageFetcher::new(factory.clone());
        let (received, callback) = receiver();
        fetcher.fetch(&url("https://example.com"), callback);
        respond(&factory, 0, "", ERR_ACCESS_DENIED);
        let response = received.borrow_mut().take();
        let Some(response) = response else {
            panic!("no response");
        };
        assert_eq!(response.status_code, ERR_ACCESS_DENIED);
    }

    #[test]
    fn send_request_valid_response() {
        let factory = Rc::new(FakeFactory::default());
        let mut fetcher = ImageFetcher::new(factory.clone());
        let (received, callback) = receiver();
        fetcher.fetch(&url("https://example.com"), callback);
        respond(&factory, 0, "example_response", 200);
        let response = received.borrow_mut().take();
        let Some(response) = response else {
            panic!("no response");
        };
        assert!(String::from_utf8_lossy(&response.response_bytes).contains("example_response"));
        assert_eq!(response.status_code, 200);
    }

    #[test]
    fn send_sequential_requests_valid_responses() {
        let factory = Rc::new(FakeFactory::default());
        let mut fetcher = ImageFetcher::new(factory.clone());
        let (received1, callback1) = receiver();
        fetcher.fetch(&url("https://example1.com"), callback1);
        respond(&factory, 0, "example1_response", 200);
        let (received2, callback2) = receiver();
        fetcher.fetch(&url("https://example2.com"), callback2);
        respond(&factory, 1, "example2_response", 200);

        let first = received1.borrow_mut().take();
        let second = received2.borrow_mut().take();
        let (Some(first), Some(second)) = (first, second) else {
            panic!("missing response");
        };
        assert_eq!(first.response_bytes, b"example1_response".to_vec());
        assert_eq!(second.response_bytes, b"example2_response".to_vec());
    }

    #[test]
    fn send_parallel_requests_valid_responses() {
        let factory = Rc::new(FakeFactory::default());
        let mut fetcher = ImageFetcher::new(factory.clone());
        let (received1, callback1) = receiver();
        fetcher.fetch(&url("https://example1.com"), callback1);
        let (received2, callback2) = receiver();
        fetcher.fetch(&url("https://example2.com"), callback2);
        respond(&factory, 0, "example1_response", 200);
        respond(&factory, 1, "example2_response", 200);

        let first = received1.borrow_mut().take();
        let second = received2.borrow_mut().take();
        let (Some(first), Some(second)) = (first, second) else {
            panic!("missing response");
        };
        assert_eq!(first.response_bytes, b"example1_response".to_vec());
        assert_eq!(second.response_bytes, b"example2_response".to_vec());
    }

    #[test]
    fn cancel_runs_callback() {
        let factory = Rc::new(FakeFactory::default());
        let mut fetcher = ImageFetcher::new(factory.clone());
        let (received, callback) = receiver();
        let id = fetcher.fetch(&url("https://example.com"), callback);
        fetcher.cancel(id);
        let response = received.borrow_mut().take();
        let Some(response) = response else {
            panic!("no response");
        };
        assert!(response.response_bytes.is_empty());
        assert_eq!(response.status_code, ERR_ABORTED);
    }

    #[test]
    fn cancel_then_respond() {
        let factory = Rc::new(FakeFactory::default());
        let mut fetcher = ImageFetcher::new(factory.clone());
        let (received, callback) = receiver();
        let id = fetcher.fetch(&url("https://example.com"), callback);
        fetcher.cancel(id);
        respond(&factory, 0, "example1_response", 200);
        let response = received.borrow_mut().take();
        let Some(response) = response else {
            panic!("no response");
        };
        assert!(response.response_bytes.is_empty());
        assert_eq!(response.status_code, ERR_ABORTED);
    }

    #[test]
    fn callback_calls_cancel() {
        // Cancel from the callback must not break anything. The callback
        // reaches the same state through a second handle, as the C++ captures
        // the fetcher, and cancels the id of this fetch, which is the first
        // one (id 1).
        let factory = Rc::new(FakeFactory::default());
        let mut fetcher = ImageFetcher::new(factory.clone());
        let shared_state = fetcher.state.clone();
        let ran = Rc::new(Cell::new(false));
        let ran_in_callback = ran.clone();
        let id = fetcher.fetch(
            &url("https://example.com"),
            Box::new(move |_response| {
                ran_in_callback.set(true);
                let mut from_callback = ImageFetcher {
                    state: shared_state,
                };
                from_callback.cancel(ImageFetchId::from_unsafe_value(1));
            }),
        );
        fetcher.cancel(id);
        assert!(ran.get());
    }
}
