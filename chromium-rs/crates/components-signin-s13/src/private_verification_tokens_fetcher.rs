// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/private_verification_tokens/common/private_verification_tokens_fetcher.{h,cc}`.
//!
//! `PrivateVerificationTokensFetcher` posts a token request to an issuer (or to
//! the proxy of the issuer) and returns the response body, without parsing it.
//!
//! The C++ class takes the current sequence implicitly, through the
//! `SimpleURLLoader` it creates. Here the queue is given to [`PrivateVerificationTokensFetcher::create`]
//! and [`PrivateVerificationTokensFetcher::create_for_proxy`] as the last
//! argument. The C++ `WeakPtr` of the callback is an `Rc` token here: when the
//! fetcher is dropped, the response is still read, but the callback is dropped
//! without running, as in C++.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MojomMutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_base_s2::net_error_list::{Error, OK};
use net_http_s1::http_request_headers::{ACCEPT, POST_METHOD};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::{
    PendingSharedURLLoaderFactory, SharedURLLoaderFactory,
};
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_s2::gurl::GURL;

/// `TryGetTokensError`: the error states of `TryGetTokens()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TryGetTokensError {
    /// `url_loader->NetError()` is not `net::OK` after the download.
    NetNotOk = 1,
    /// `url_loader->NetError()` is `net::OK`, but there is no response body.
    NullResponse = 2,
}

impl TryGetTokensError {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NullResponse;
}

/// `TryGetTokensResult`: the error state, with the `NetError()` of the loader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TryGetTokensResult {
    pub error: TryGetTokensError,
    /// The `NetError()` after the download. It is not `net::OK` when `error`
    /// is `NetNotOk`, and `net::OK` otherwise.
    pub network_error_code: Error,
}

/// The callback of [`PrivateVerificationTokensFetcher::try_get_tokens`].
pub type TryGetTokensCallback = Box<dyn FnOnce(Result<Vec<u8>, TryGetTokensResult>)>;

/// `kTrafficAnnotation`: the annotation of a request to the issuer.
fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("private_verification_tokens_service_get_tokens"),
        "",
    )
}

/// `kProxyTrafficAnnotation`: the annotation of a request to the proxy.
fn proxy_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("private_verification_tokens_service_get_proxied_tokens"),
        "",
    )
}

/// The mojom form of the annotation, which keeps the hash as an unsigned number
/// of the same bits.
fn mojom_annotation_tag(
    tag: NetworkTrafficAnnotationTag,
) -> MojomMutableNetworkTrafficAnnotationTag {
    MojomMutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// `kAccept` and `kContentType`, from RFC 9578 section 5.1.
const ACCEPT_VALUE: &[u8] = b"application/private-token-response";
const CONTENT_TYPE_VALUE: &[u8] = b"application/private-token-request";
/// `kIssuerHostHeader` and `kIssuerPathHeader`.
const ISSUER_HOST_HEADER: &[u8] = b"X-Goog-PVT-Issuer-Host";
const ISSUER_PATH_HEADER: &[u8] = b"X-Goog-PVT-Issuer-Path";
/// `kFetchTimeout`.
const FETCH_TIMEOUT: TimeDelta = TimeDelta::from_minutes(1);

/// `CreateFetchRequest`.
fn create_fetch_request(issuer_request_url: GURL) -> ResourceRequest {
    let mut resource_request = ResourceRequest {
        method: POST_METHOD.to_vec(),
        url: issuer_request_url,
        credentials_mode: CredentialsMode::kInclude,
        ..ResourceRequest::default()
    };
    resource_request.headers.set_header(ACCEPT, ACCEPT_VALUE);
    resource_request
}

/// `CreateProxyFetchRequest`.
fn create_proxy_fetch_request(issuer_request_url: &GURL, proxy_url: GURL) -> ResourceRequest {
    let mut resource_request = ResourceRequest {
        method: POST_METHOD.to_vec(),
        url: proxy_url,
        credentials_mode: CredentialsMode::kOmit,
        ..ResourceRequest::default()
    };
    resource_request.headers.set_header(ACCEPT, ACCEPT_VALUE);
    resource_request
        .headers
        .set_header(ISSUER_HOST_HEADER, issuer_request_url.host());
    resource_request
        .headers
        .set_header(ISSUER_PATH_HEADER, issuer_request_url.path());
    resource_request
}

/// What a fetcher sends. The request is built again for each call, since the
/// C++ copies the stored request for each call.
#[derive(Clone, Debug)]
enum RequestKind {
    Issuer {
        issuer_request_url: GURL,
    },
    Proxy {
        issuer_request_url: GURL,
        proxy_url: GURL,
    },
}

/// `PrivateVerificationTokensFetcher`.
pub struct PrivateVerificationTokensFetcher {
    kind: RequestKind,
    traffic_annotation: NetworkTrafficAnnotationTag,
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    max_response_body_size: usize,
    queue: TaskQueue,
    /// The callbacks check that this is still alive, as the C++ `WeakPtr` does.
    alive: Rc<()>,
}

impl PrivateVerificationTokensFetcher {
    /// `Create`. Returns `None` if the factory is missing or the URL is not valid.
    pub fn create(
        issuer_request_url: GURL,
        pending_url_loader_factory: Option<Box<dyn PendingSharedURLLoaderFactory>>,
        max_response_body_size: usize,
        queue: TaskQueue,
    ) -> Option<Box<Self>> {
        let pending = pending_url_loader_factory?;
        if !issuer_request_url.is_valid() {
            return None;
        }
        Some(Box::new(Self::new(
            RequestKind::Issuer { issuer_request_url },
            traffic_annotation(),
            pending,
            max_response_body_size,
            queue,
        )))
    }

    /// `CreateForProxy`. Returns `None` if the factory is missing, a URL is not
    /// valid, or the issuer URL has no host or path, or has a query or a ref.
    pub fn create_for_proxy(
        issuer_request_url: GURL,
        proxy_url: GURL,
        pending_url_loader_factory: Option<Box<dyn PendingSharedURLLoaderFactory>>,
        max_response_body_size: usize,
        queue: TaskQueue,
    ) -> Option<Box<Self>> {
        let pending = pending_url_loader_factory?;
        if !issuer_request_url.is_valid()
            || !proxy_url.is_valid()
            || !issuer_request_url.has_host()
            || !issuer_request_url.has_path()
            || issuer_request_url.has_query()
            || issuer_request_url.has_ref()
        {
            return None;
        }
        Some(Box::new(Self::new(
            RequestKind::Proxy {
                issuer_request_url,
                proxy_url,
            },
            proxy_traffic_annotation(),
            pending,
            max_response_body_size,
            queue,
        )))
    }

    /// The private constructor. The C++ `CHECK`s that the factory and the URL
    /// are valid, and `create` checks both before it calls this.
    fn new(
        kind: RequestKind,
        traffic_annotation: NetworkTrafficAnnotationTag,
        pending_url_loader_factory: Box<dyn PendingSharedURLLoaderFactory>,
        max_response_body_size: usize,
        queue: TaskQueue,
    ) -> Self {
        let url_loader_factory = <dyn SharedURLLoaderFactory>::create(pending_url_loader_factory);
        let fetcher = Self {
            kind,
            traffic_annotation,
            url_loader_factory,
            max_response_body_size,
            queue,
            alive: Rc::new(()),
        };
        assert!(fetcher.build_request().url.is_valid());
        fetcher
    }

    /// The request of this fetcher, as `request_` holds it.
    fn build_request(&self) -> ResourceRequest {
        match &self.kind {
            RequestKind::Issuer { issuer_request_url } => {
                create_fetch_request(issuer_request_url.clone())
            }
            RequestKind::Proxy {
                issuer_request_url,
                proxy_url,
            } => create_proxy_fetch_request(issuer_request_url, proxy_url.clone()),
        }
    }

    /// `TryGetTokens`: posts `request_body` with the content type of the
    /// protocol, and calls `callback` with the body or the error. The loader
    /// retries twice on a network change or a name that is not resolved.
    pub fn try_get_tokens(&self, request_body: &[u8], callback: TryGetTokensCallback) {
        let loader = Rc::new(SimpleURLLoader::create(
            self.queue.clone(),
            Box::new(self.build_request()),
            mojom_annotation_tag(self.traffic_annotation),
        ));
        // Retry on network changes, as sometimes this occurs during browser
        // startup. A network change during DNS resolution results in a DNS
        // error rather than a network change error, so retry in those cases as
        // well.
        loader.set_retry_options(
            2,
            SimpleURLLoader::RETRY_ON_NETWORK_CHANGE | SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED,
        );
        loader.attach_string_for_upload(request_body.to_vec(), Some(CONTENT_TYPE_VALUE));
        loader.set_timeout_duration(FETCH_TIMEOUT);

        // The callback keeps the loader alive until the download is complete,
        // as the C++ bound callback does. It is not run after the fetcher is gone.
        let alive = Rc::downgrade(&self.alive);
        let url_loader_factory: Rc<dyn URLLoaderFactory> = self.url_loader_factory.clone();
        let loader_for_callback = loader.clone();
        loader.download_to_string(
            Some(url_loader_factory),
            Box::new(move |response: Option<Vec<u8>>| {
                if alive.upgrade().is_none() {
                    return;
                }
                on_get_tokens_completed(&loader_for_callback, callback, response);
            }),
            self.max_response_body_size,
        );
    }
}

/// `OnGetTokensCompleted`. The loader reports its network error first.
fn on_get_tokens_completed(
    url_loader: &SimpleURLLoader,
    callback: TryGetTokensCallback,
    response: Option<Vec<u8>>,
) {
    let net_error = url_loader.net_error();
    if net_error != OK {
        callback(Err(TryGetTokensResult {
            error: TryGetTokensError::NetNotOk,
            network_error_code: net_error,
        }));
        return;
    }
    match response {
        // `url_loader->NetError()` is `net::OK`, but the download gave no body.
        None => callback(Err(TryGetTokensResult {
            error: TryGetTokensError::NullResponse,
            network_error_code: OK,
        })),
        Some(body) => callback(Ok(body)),
    }
}

#[cfg(test)]
mod tests;
