// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `RequestLoader` over a `SharedURLLoaderFactory`: the network side of the
//! `EndpointFetcher` of `components-endpoint-fetcher-s1`.
//!
//! Each [`OutgoingRequest`] is sent with a `SimpleURLLoader`, with the settings
//! that the C++ `EndpointFetcher::PerformHttpRequest` gives it. The loader is
//! kept in the in-flight list of this object until the response is complete,
//! so dropping the object cancels the requests, as dropping the
//! `simple_url_loader_` of the C++ fetcher does.
//!
//! Differences from the C++:
//! - The headers are read by name. `HeaderList` has no iterator, so only the
//!   names in [`KNOWN_REQUEST_HEADERS`] are sent. The `EndpointFetcher` sets no
//!   other header for the requests of this crate.
//! - The API key is a constructor argument, where C++ reads it from the build.
//!   The same key is sent for every channel.
//! - The response headers are parsed without the time and content-type helpers,
//!   and the histograms of the response code are not recorded.
//!
//! `set_site_for_cookies` uses an empty list of public suffixes.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use components_endpoint_fetcher_s1::endpoint_fetcher::{
    HeaderList, LoadResult, OutgoingRequest, RequestLoader, AUTHORIZATION_HEADER, CONTENT_TYPE_KEY,
    DEVELOPER_KEY,
};
use components_variations_s2::channel::Channel;
use net_base_s1::registry_controlled_domain::RuleList;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_extras_s1::redirect_info::RedirectInfo;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::{Url, GURL};

/// The header that carries the Chrome API key, `x-goog-api-key`.
pub const API_KEY_HEADER: &str = "x-goog-api-key";

/// The headers that [`SharedUrlRequestLoader`] reads from a request. See the
/// module documentation.
pub const KNOWN_REQUEST_HEADERS: [&str; 4] = [
    CONTENT_TYPE_KEY,
    DEVELOPER_KEY,
    AUTHORIZATION_HEADER,
    API_KEY_HEADER,
];

/// `net::HttpResponseHeaders` parsed without the helpers that the C++ takes
/// from the browser: no dates, and no content type.
pub(crate) struct ResponseHeaderDeps;

impl ResponseHeadersDeps for ResponseHeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// The loads that a loader has started and not finished. A load is removed
/// when it completes, before its callback runs.
#[derive(Default)]
struct InFlight {
    next_key: Cell<u64>,
    loaders: RefCell<BTreeMap<u64, Rc<SimpleURLLoader>>>,
}

/// `RequestLoader` that sends each request through a `SimpleURLLoader` on a
/// shared URL loader factory.
pub struct SharedUrlRequestLoader {
    queue: TaskQueue,
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    oauth2_chrome_client_id: String,
    api_key: String,
    in_flight: Rc<InFlight>,
}

impl SharedUrlRequestLoader {
    /// `queue` is the sequence of the loaders. `oauth2_chrome_client_id` is the
    /// value of `X-Developer-Key`, and `api_key` is sent as `x-goog-api-key`.
    pub fn new(
        queue: TaskQueue,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        oauth2_chrome_client_id: String,
        api_key: String,
    ) -> Self {
        Self {
            queue,
            url_loader_factory,
            oauth2_chrome_client_id,
            api_key,
            in_flight: Rc::new(InFlight::default()),
        }
    }

    /// The number of requests that have started and not completed.
    pub fn num_in_flight(&self) -> usize {
        self.in_flight.loaders.borrow().len()
    }

    /// Copies the known headers of `headers` into `target`.
    fn copy_headers(headers: &HeaderList, target: &mut ResourceRequest, cors_exempt: &HeaderList) {
        for name in KNOWN_REQUEST_HEADERS {
            if let Some(value) = headers.get_header(name) {
                target.headers.set_header(name.as_bytes(), value.as_bytes());
            }
        }
        for name in KNOWN_REQUEST_HEADERS {
            if let Some(value) = cors_exempt.get_header(name) {
                target
                    .cors_exempt_headers
                    .set_header(name.as_bytes(), value.as_bytes());
            }
        }
    }
}

impl RequestLoader for SharedUrlRequestLoader {
    fn load(&self, request: OutgoingRequest, callback: Box<dyn FnOnce(LoadResult)>) {
        let mut resource_request = ResourceRequest {
            method: request.method.as_bytes().to_vec(),
            url: request.url.clone(),
            credentials_mode: request.credentials_mode,
            ..ResourceRequest::default()
        };
        if let Some(redirect_mode) = request.redirect_mode {
            resource_request.redirect_mode = redirect_mode;
        }
        if request.set_site_for_cookies {
            resource_request.site_for_cookies =
                SiteForCookies::from_url(&Url::default(), &RuleList::new(&[], &[]), &request.url);
        }
        Self::copy_headers(
            &request.headers,
            &mut resource_request,
            &request.cors_exempt_headers,
        );

        let loader = Rc::new(SimpleURLLoader::create(
            self.queue.clone(),
            Box::new(resource_request),
            MutableNetworkTrafficAnnotationTag {
                unique_id_hash_code: request.annotation_tag.unique_id_hash_code as u32,
            },
        ));
        if let Some(body) = request.body {
            loader.attach_string_for_upload(body.0.into_bytes(), Some(body.1.as_bytes()));
        }
        if let Some(upload_progress) = request.upload_progress_callback {
            loader.set_on_upload_progress_callback(upload_progress);
        }
        // The loader accepts retries on 5xx only with at least one retry, so
        // zero retries is the same as no retry.
        let retry_mode = if request.max_retries > 0 {
            SimpleURLLoader::RETRY_ON_5XX
        } else {
            SimpleURLLoader::RETRY_NEVER
        };
        loader.set_retry_options(request.max_retries, retry_mode);
        loader.set_timeout_duration(request.timeout);
        loader.set_allow_http_error_results(true);
        let on_redirect = request.on_redirect;
        loader.set_redirect_callback(Rc::new(
            move |url_before_redirect: &GURL,
                  redirect_info: &RedirectInfo,
                  _head: &URLResponseHead,
                  removed_headers: &mut Vec<String>| {
                removed_headers.extend((*on_redirect)(url_before_redirect, &redirect_info.new_url));
            },
        ));

        let key = self.in_flight.next_key.get();
        self.in_flight.next_key.set(key.wrapping_add(1));
        self.in_flight
            .loaders
            .borrow_mut()
            .insert(key, Rc::clone(&loader));

        let state: Weak<InFlight> = Rc::downgrade(&self.in_flight);
        let factory = self.url_loader_factory.clone() as Rc<dyn URLLoaderFactory>;
        loader.download_to_string(
            Some(factory),
            Box::new(move |body| {
                let Some(in_flight) = state.upgrade() else {
                    return;
                };
                // The borrow ends with the statement, before the callback runs.
                let finished = in_flight.loaders.borrow_mut().remove(&key);
                let Some(finished) = finished else {
                    return;
                };
                let headers = finished.with_response_info(|head| {
                    head.and_then(|head| head.headers.as_ref()).map(|raw| {
                        Rc::new(HttpResponseHeaders::new(&ResponseHeaderDeps, &raw.headers))
                    })
                });
                let net_error_code = finished.net_error();
                drop(finished);
                callback(LoadResult {
                    headers,
                    net_error_code,
                    body,
                });
            }),
            request.max_body_size,
        );
    }

    fn oauth2_chrome_client_id(&self) -> String {
        self.oauth2_chrome_client_id.clone()
    }

    fn add_default_api_key(&self, headers: &mut HeaderList, _channel: Channel) {
        if !self.api_key.is_empty() {
            headers.set_header(API_KEY_HEADER, &self.api_key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_network::{install_environment, FakeNetwork};
    use chromium_base::time::TimeDelta;
    use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
    use components_endpoint_fetcher_s1::endpoint_fetcher::OutgoingRequest;
    use net_base_s2::net_error_list::{ERR_FAILED, OK};
    use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, StringLiteralToHash,
    };
    use url_parse_s1::gurl;

    const URL: &str = "https://example.test/upload";
    const BODY: &str = "{}";
    const RESPONSE: &str = "{\"ok\":true}";

    fn annotation() -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(
            StringLiteralToHash::new("shared_url_request_loader_test"),
            "",
        )
    }

    /// A POST with a JSON body, with the headers that the `EndpointFetcher`
    /// sets for a request that uses the API key.
    fn request(loader: &SharedUrlRequestLoader) -> OutgoingRequest {
        let mut headers = HeaderList::default();
        headers.set_header("Content-Type", "application/json");
        loader.add_default_api_key(&mut headers, Channel::Unknown);
        OutgoingRequest {
            method: "POST".to_owned(),
            url: gurl(URL),
            credentials_mode: CredentialsMode::kOmit,
            redirect_mode: None,
            set_site_for_cookies: false,
            headers,
            cors_exempt_headers: HeaderList::default(),
            body: Some((BODY.to_owned(), "application/json".to_owned())),
            max_retries: 3,
            timeout: TimeDelta::from_millis(10_000),
            max_body_size: 1024,
            upload_progress_callback: None,
            on_redirect: Rc::new(|_: &GURL, _: &GURL| Vec::new()),
            annotation_tag: annotation(),
        }
    }

    /// A loader on a fake network, and the slot where its result goes.
    fn setup() -> (
        TaskQueue,
        Rc<FakeNetwork>,
        SharedUrlRequestLoader,
        Rc<RefCell<Option<LoadResult>>>,
    ) {
        let queue = TaskQueue::default();
        install_environment(&queue);
        let network = Rc::new(FakeNetwork::default());
        let factory: Rc<dyn SharedURLLoaderFactory> = network.clone();
        let loader = SharedUrlRequestLoader::new(
            queue.clone(),
            factory,
            "client-id".to_owned(),
            "test-key".to_owned(),
        );
        (queue, network, loader, Rc::new(RefCell::new(None)))
    }

    #[test]
    fn request_is_sent_with_its_headers_and_body() {
        let (queue, network, loader, result) = setup();
        let writer = Rc::clone(&result);
        loader.load(
            request(&loader),
            Box::new(move |load| *writer.borrow_mut() = Some(load)),
        );
        assert_eq!(1, network.num_pending());
        let Some((method, url, headers, body)) = network.pending_request(0) else {
            panic!("the request is pending");
        };
        assert_eq!("POST", method);
        assert_eq!(URL, url);
        assert_eq!(Some(BODY.as_bytes().to_vec()), body);
        assert!(headers
            .iter()
            .any(|h| h.key.eq_ignore_ascii_case("x-goog-api-key") && h.value == b"test-key"));
        assert!(headers
            .iter()
            .any(|h| h.key.eq_ignore_ascii_case("content-type") && h.value == b"application/json"));

        assert!(network.simulate_response(URL, OK, 200, RESPONSE.as_bytes()));
        queue.run_until_idle();

        let Some(load) = result.borrow_mut().take() else {
            panic!("the request completed");
        };
        assert_eq!(OK, load.net_error_code);
        let Some(headers) = load.headers else {
            panic!("the response has headers");
        };
        assert_eq!(200, headers.response_code());
        assert_eq!(Some(RESPONSE.as_bytes().to_vec()), load.body);
        assert_eq!(0, loader.num_in_flight());
    }

    #[test]
    fn network_error_is_reported_with_the_status() {
        let (queue, network, loader, result) = setup();
        let writer = Rc::clone(&result);
        loader.load(
            request(&loader),
            Box::new(move |load| *writer.borrow_mut() = Some(load)),
        );
        assert!(network.simulate_response(URL, ERR_FAILED, 404, b""));
        queue.run_until_idle();

        let Some(load) = result.borrow_mut().take() else {
            panic!("the request completed");
        };
        assert_eq!(ERR_FAILED, load.net_error_code);
        let Some(headers) = load.headers else {
            panic!("the response has headers");
        };
        assert_eq!(404, headers.response_code());
        assert_eq!(0, loader.num_in_flight());
    }
}
