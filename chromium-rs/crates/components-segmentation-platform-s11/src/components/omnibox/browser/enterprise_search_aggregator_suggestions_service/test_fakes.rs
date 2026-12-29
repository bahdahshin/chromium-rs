// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes of the calls that the enterprise search aggregator service makes: the
//! identity manager, the variations headers, the network factory of
//! `SimpleURLLoader` and its environment. The network fake records the request
//! that the loader sends, and it can answer with a redirect.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeTicks};
use chromium_mojom::bindings::{
    self, NativeValue, PendingReceiver, PendingRemote, Receiver, Remote,
};
use chromium_mojom::services::network::public::mojom::fetch_api::RedirectMode;
use chromium_mojom::services::network::public::mojom::http_request_headers::{
    HttpRequestHeaderKeyValuePair, HttpRequestHeaders, HttpRequestHeadersUpdateParams,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::{
    DataElement, DataElementBytes, URLRequest, URLRequestBody,
};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use components_safe_browsing_s4::variations_http_headers::{
    has_variations_header, InIncognito, SignedIn, CLIENT_DATA_HEADER,
};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::TokenCallback;
use components_signin_s6::primary_account_access_token_fetcher::{
    AccessTokenFetcherHandle, IdentityManagerForPrimaryFetcher,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_extras_s1::redirect_info::RedirectInfo;
use net_http_s1::http_request_headers::Iterator as HeaderIterator;
use services_network_s1::data_element::DataElement as NetworkDataElement;
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};
use url_s2::gurl::GURL;

use super::VariationsHeaderEnv;

/// Whether the fakes treat `url` as a Google URL. The real rule is the
/// `GoogleEnv` of `components_regional_capabilities_s1`, which the browser
/// supplies. The fakes use the two hosts that the tests need.
fn is_google_url(url: &GURL) -> bool {
    let spec = String::from_utf8_lossy(url.spec()).into_owned();
    spec.starts_with("https://discoveryengine.googleapis.com/")
}

/// The variations header of the fake. It is appended to Google URLs only, with
/// an unused value, and a redirect keeps it only for a Google URL.
pub(super) struct FakeVariations;

impl VariationsHeaderEnv for FakeVariations {
    fn append_variations_header(
        &self,
        url: &GURL,
        incognito: InIncognito,
        _signed_in: SignedIn,
        request: &mut ResourceRequest,
    ) -> bool {
        if incognito != InIncognito::No || !is_google_url(url) {
            return false;
        }
        request
            .cors_exempt_headers
            .set_header(CLIENT_DATA_HEADER.as_bytes(), b"fake-client-data");
        true
    }

    fn remove_variations_header_if_needed(
        &self,
        new_url: &GURL,
        incognito: InIncognito,
        to_be_removed_headers: &mut Vec<String>,
    ) {
        if incognito != InIncognito::No || !is_google_url(new_url) {
            to_be_removed_headers.push(CLIENT_DATA_HEADER.to_string());
        }
    }
}

/// The identity manager of the fake: one primary account with a refresh token,
/// which issues an access token on each request.
pub(super) struct FakeIdentity {
    pub(super) queue: TaskQueue,
    pub(super) primary_account: CoreAccountId,
}

/// The fetch handle of the fake. It has nothing to do.
struct FakeFetcherHandle;

impl AccessTokenFetcherHandle for FakeFetcherHandle {
    fn set_fetch_start_time(&mut self, _fetch_start_time: TimeTicks) {}
}

impl IdentityManagerForPrimaryFetcher for FakeIdentity {
    fn get_primary_account_id(
        &self,
        _consent_level: components_signin_s1::consent_level::ConsentLevel,
    ) -> CoreAccountId {
        self.primary_account.clone()
    }

    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        *account_id == self.primary_account
    }

    fn create_access_token_fetcher_for_account(
        &self,
        _account_id: &CoreAccountId,
        _oauth_consumer_id: OAuthConsumerId,
        callback: TokenCallback,
        _mode: components_signin_s5::access_token_fetcher::Mode,
    ) -> Box<dyn AccessTokenFetcherHandle> {
        // The token is issued later, as the real identity service does.
        self.queue.post(move || {
            callback(
                GoogleServiceAuthError::default(),
                AccessTokenInfo {
                    token: "access-token".to_string(),
                    expiration_time: Time::default(),
                    id_token: String::new(),
                },
            );
        });
        Box::new(FakeFetcherHandle)
    }
}

/// What the test checks about a request that the loader sent.
#[derive(Clone, Debug)]
pub(super) struct RequestRecord {
    pub(super) redirect_mode: RedirectMode,
    pub(super) site_for_cookies: SiteForCookies,
    pub(super) has_variations_header: bool,
    /// The number of elements of the upload body.
    pub(super) body_elements: usize,
}

/// A request that the fake has not answered yet.
pub(super) struct PendingLoad {
    pub(super) url: String,
    /// The bytes of the first upload element, when there is one.
    pub(super) body: Option<Vec<u8>>,
    pub(super) record: RequestRecord,
    /// The removed headers of each `FollowRedirect` call.
    pub(super) follows: Rc<RefCell<Vec<Vec<String>>>>,
    _loader: Receiver<dyn URLLoader>,
    client: Remote<dyn URLLoaderClient>,
}

/// The factory of the fake. Its clones share the pending requests and the
/// records, which the environment fills in order.
#[derive(Clone, Default)]
pub(super) struct FakeNetwork {
    pending: Rc<RefCell<Vec<PendingLoad>>>,
    records: Rc<RefCell<std::collections::VecDeque<RequestRecord>>>,
}

impl FakeNetwork {
    /// The number of requests that wait for an answer.
    pub(super) fn num_pending(&self) -> usize {
        self.pending.borrow().len()
    }

    /// The record of the pending request at `index`.
    pub(super) fn pending_record(&self, index: usize) -> Option<RequestRecord> {
        Some(self.pending.borrow().get(index)?.record.clone())
    }

    /// The upload body, the method, the URL and the headers of the pending
    /// request at `index`.
    pub(super) fn pending_body(&self, index: usize) -> Option<Vec<u8>> {
        self.pending.borrow().get(index)?.body.clone()
    }

    /// The removed headers of each `FollowRedirect` of the pending request at
    /// `index`.
    pub(super) fn pending_follows(&self, index: usize) -> Option<Vec<Vec<String>>> {
        Some(self.pending.borrow().get(index)?.follows.borrow().clone())
    }

    /// Answers the first pending request for `url` with `status` and `body`.
    /// Returns false when no request for `url` waits.
    pub(super) fn simulate_response(&self, url: &str, status: u16, body: &[u8]) -> bool {
        let load = {
            let mut pending = self.pending.borrow_mut();
            let Some(index) = pending.iter().position(|load| load.url == url) else {
                return false;
            };
            pending.remove(index)
        };
        let head = URLResponseHead {
            headers: Some(MojomResponseHeaders {
                headers: format!("HTTP/1.1 {status} Test\0\0").into_bytes(),
            }),
            ..URLResponseHead::default()
        };
        let (producer, consumer) = bindings::data_pipe(body.len().max(1));
        let written = producer.write(body);
        debug_assert_eq!(written.ok(), Some(body.len()));
        drop(producer);
        let mut completion: URLLoaderCompletionStatus = from_error_code(0, TimeTicks::default());
        completion.decoded_body_length.size = body.len() as u64;
        load.client
            .call(move |c| c.on_receive_response(head, Some(consumer), None));
        load.client.call(move |c| c.on_complete(completion));
        true
    }

    /// Answers the first pending request for `url` with a redirect to
    /// `new_url`. Returns false when no request for `url` waits.
    pub(super) fn simulate_redirect(&self, url: &str, new_url: &GURL) -> bool {
        let pending = self.pending.borrow();
        let Some(load) = pending.iter().find(|load| load.url == url) else {
            return false;
        };
        let redirect_info = RedirectInfo {
            new_url: new_url.clone(),
            status_code: 302,
            ..RedirectInfo::default()
        };
        let info = URLRequestRedirectInfo {
            native: NativeValue::new(redirect_info),
        };
        load.client
            .call(move |c| c.on_receive_redirect(info, URLResponseHead::default()));
        true
    }
}

impl URLLoaderFactory for FakeNetwork {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let record = self
            .records
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| RequestRecord {
                redirect_mode: RedirectMode::default(),
                site_for_cookies: SiteForCookies::default(),
                has_variations_header: false,
                body_elements: 0,
            });
        let body = match request
            .request_body
            .as_ref()
            .and_then(|body| body.elements.first())
        {
            Some(DataElement::Bytes(bytes)) => Some(bytes.data.clone()),
            _ => None,
        };
        let follows = Rc::new(RefCell::new(Vec::new()));
        let load = PendingLoad {
            url: request.url.url.clone(),
            body,
            record,
            follows: Rc::clone(&follows),
            _loader: loader.bind(Rc::new(FakeLoader { follows })),
            client: client.bind(),
        };
        self.pending.borrow_mut().push(load);
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        // The tests use one factory, so a clone's receiver is dropped.
        drop(factory);
    }
}

/// The loader of a request. It records each `FollowRedirect`.
struct FakeLoader {
    follows: Rc<RefCell<Vec<Vec<String>>>>,
}

impl URLLoader for FakeLoader {
    fn follow_redirect(
        &self,
        headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<chromium_mojom::url::mojom::url::Url>,
    ) {
        self.follows
            .borrow_mut()
            .push(headers_update_params.removed_headers);
    }

    fn set_priority(
        &self,
        _priority: chromium_mojom::services::network::public::mojom::request_priority::RequestPriority,
        _intra_priority_value: i32,
    ) {
    }
}

/// The watcher of the fake: it wakes its reader on the queue.
struct FakeWatcher {
    queue: TaskQueue,
    on_ready: Rc<dyn Fn()>,
}

impl SimpleWatcher for FakeWatcher {
    fn arm_or_notify(&self) {
        let on_ready = self.on_ready.clone();
        self.queue.post(move || on_ready());
    }
}

/// The environment of `SimpleURLLoader` in the tests. It converts each request
/// to the mojom request, and it records what the test checks.
struct FakeEnvironment {
    queue: TaskQueue,
    network: FakeNetwork,
}

impl SimpleWatcherFactory for FakeEnvironment {
    fn watch_consumer(
        &self,
        _pipe: &bindings::DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(FakeWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }

    fn watch_producer(
        &self,
        _pipe: &bindings::DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(FakeWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }
}

impl SimpleUrlLoaderEnvironment for FakeEnvironment {
    fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
        Rc::new(FakeEnvironment {
            queue: self.queue.clone(),
            network: Clone::clone(&self.network),
        })
    }

    fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
        self.network.records.borrow_mut().push_back(RequestRecord {
            redirect_mode: request.redirect_mode,
            site_for_cookies: request.site_for_cookies.clone(),
            has_variations_header: has_variations_header(request),
            body_elements: request
                .request_body
                .as_ref()
                .map_or(0, |body| body.elements().len()),
        });
        let mut mojom = URLRequest {
            method: String::from_utf8(request.method.clone()).ok()?,
            url: chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            },
            ..URLRequest::default()
        };
        let mut headers = HttpRequestHeaders::default();
        let mut it = HeaderIterator::new(&request.headers);
        while it.get_next() {
            headers.headers.push(HttpRequestHeaderKeyValuePair {
                key: String::from_utf8(it.name().to_vec()).ok()?,
                value: it.value().to_vec(),
            });
        }
        mojom.headers = headers;
        mojom.request_body = request.request_body.as_ref().map(|body| URLRequestBody {
            elements: body
                .elements()
                .iter()
                .filter_map(|element| match element {
                    NetworkDataElement::Bytes(bytes) => {
                        Some(DataElement::Bytes(DataElementBytes {
                            data: bytes.bytes().to_vec(),
                        }))
                    }
                    _ => None,
                })
                .collect(),
            ..URLRequestBody::default()
        });
        Some(mojom)
    }
}

/// Sets the environment of the loaders of this test thread. It runs on `queue`
/// and sends the requests to `network`.
pub(super) fn install_environment(queue: &TaskQueue, network: &FakeNetwork) {
    SimpleURLLoader::set_environment(Rc::new(FakeEnvironment {
        queue: queue.clone(),
        network: Clone::clone(network),
    }));
}
