// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_client_impl.h` and
//! `tachyon_client_impl.cc`.
//!
//! [`TachyonClientImpl`] sends a Tachyon request with a `SimpleURLLoader`, and
//! passes the result to the response handling of `tachyon_client`.

use std::rc::{Rc, Weak};

use chromeos_ash_s12::tachyon_response::TachyonResponse;
use chromeos_ash_s14::tachyon_client::{
    handle_response, maybe_record_uma, AuthFailureCallback, TachyonClient, UrlLoaderResponse,
};
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromeos_ash_s2::tachyon_constants::OAUTH_HEADER_TEMPLATE;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_http_s1::http_request_headers::POST_METHOD;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::gurl;

/// `kMaxResponseBodySize`: the largest body that the client reads, 1 MiB.
const MAX_RESPONSE_BODY_SIZE: usize = 1024 * 1024;

/// `TachyonClientImpl`: sends the requests of Tachyon.
pub struct TachyonClientImpl {
    queue: TaskQueue,
    url_loader_factory: Rc<dyn URLLoaderFactory>,
    histograms: Histograms,
    /// Dropped with the client. The response callbacks hold a `Weak` to it, as
    /// the C++ `WeakPtrFactory` does.
    alive: Rc<()>,
}

impl TachyonClientImpl {
    /// The constructor of the C++ class. `queue` is the sequence of the loaders,
    /// and `histograms` receives the UMA values of the responses.
    pub fn new(
        queue: TaskQueue,
        url_loader_factory: Rc<dyn URLLoaderFactory>,
        histograms: Histograms,
    ) -> Self {
        Self {
            queue,
            url_loader_factory,
            histograms,
            alive: Rc::new(()),
        }
    }
}

impl TachyonClient for TachyonClientImpl {
    /// `StartRequest`: sends the request with the OAuth token in the
    /// `Authorization` header.
    fn start_request(
        &self,
        request_data: Box<RequestDataWrapper<TachyonResponse>>,
        oauth_token: String,
        auth_failure_cb: AuthFailureCallback,
    ) {
        let mut resource_request = Box::new(ResourceRequest::default());
        resource_request.url = gurl(&request_data.url);
        resource_request.load_flags = LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE;
        resource_request.credentials_mode =
            chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode::kOmit;
        resource_request.method = POST_METHOD.to_vec();
        // `oauth_token.c_str()` is read up to its first NUL byte when it is
        // formatted with `%s`.
        let token = oauth_token.split('\0').next().unwrap_or("");
        let header = OAUTH_HEADER_TEMPLATE.replacen("%s", token, 1);
        resource_request
            .headers
            .add_header_from_string(header.as_bytes());

        let annotation = MutableNetworkTrafficAnnotationTag {
            // The hash code is copied bit for bit, as the C++ conversion does.
            unique_id_hash_code: request_data.annotation_tag.unique_id_hash_code as u32,
        };
        let loader = Rc::new(SimpleURLLoader::create(
            self.queue.clone(),
            resource_request,
            annotation,
        ));
        loader.attach_string_for_upload(
            request_data.content_data.clone(),
            Some(request_data.content_type.as_bytes()),
        );
        if request_data.max_retries > 0 {
            let retry_mode = SimpleURLLoader::RETRY_ON_5XX
                | SimpleURLLoader::RETRY_ON_NETWORK_CHANGE
                | SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED;
            loader.set_retry_options(request_data.max_retries, retry_mode);
        }

        let alive: Weak<()> = Rc::downgrade(&self.alive);
        let histograms = self.histograms.clone();
        let body_cb: Box<dyn FnOnce(Option<Vec<u8>>)> = {
            let loader = loader.clone();
            Box::new(move |response_body: Option<Vec<u8>>| {
                // The C++ weak pointer is invalid once the client is destroyed:
                // the response is dropped, with the loader and the request.
                if alive.upgrade().is_none() {
                    return;
                }
                on_response(
                    &histograms,
                    LoaderResponse(loader),
                    request_data,
                    auth_failure_cb,
                    response_body,
                );
            })
        };
        loader.download_to_string(
            Some(self.url_loader_factory.clone()),
            body_cb,
            MAX_RESPONSE_BODY_SIZE,
        );
    }
}

/// `TachyonClientImpl::OnResponse`: records the UMA value, then handles the
/// response.
fn on_response(
    histograms: &Histograms,
    url_loader: LoaderResponse,
    request_data: Box<RequestDataWrapper<TachyonResponse>>,
    auth_failure_cb: AuthFailureCallback,
    response_body: Option<Vec<u8>>,
) {
    maybe_record_uma(&url_loader, request_data.uma_name.as_deref(), histograms);
    handle_response(url_loader, request_data, auth_failure_cb, response_body);
}

/// The response of a loader as `HandleResponse` and `MaybeRecordUma` read it.
/// It owns the loader, as the C++ `unique_ptr` does.
struct LoaderResponse(Rc<SimpleURLLoader>);

impl UrlLoaderResponse for LoaderResponse {
    fn net_error(&self) -> i32 {
        self.0.net_error()
    }

    fn http_status_code(&self) -> Option<i32> {
        self.0.with_response_info(|head| {
            let raw = head?.headers.as_ref()?;
            Some(HttpResponseHeaders::new(&HeaderDeps, &raw.headers).response_code())
        })
    }
}

/// The parts of the response-header parser that the status line needs. The
/// dates and content types of the headers are not read here, so their
/// callbacks give no value.
struct HeaderDeps;

impl ResponseHeadersDeps for HeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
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
