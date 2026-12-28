// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `SyncServerConnectionManager`, from
//! `components/sync/engine/net/sync_server_connection_manager.h` and `.cc`.
//!
//! The C++ class derives from `ServerConnectionManager` and overrides
//! `PostBuffer`. Here [`SyncServerConnectionManager`] holds a
//! [`ServerConnectionManager`] whose transport is the `PostBuffer` of this
//! module, and it keeps the cached access token that the base class holds in
//! C++, so that the transport can clear it, as `ClearCachedAccessToken()` does.
//!
//! The C++ `HttpPostProviderFactory::Create()` returns a `scoped_refptr`, which
//! the cancelation signal aborts from another thread. Here the factory returns
//! the provider with an [`AbortHandle`] that is `Send + Sync`, so the handle is
//! what the cancelation observer holds, and the provider stays on the thread that
//! posts with it.
//!
//! The C++ `base::UmaHistogramBoolean` and the clock of `base::Time::Now()` are
//! passed in, through [`SyncServerConnectionManager::new_with_environment`].

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Clock;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_sync_s1::base::features::SYNC_USE_PROPAGATED_ACCESS_TOKEN;
use components_sync_s1::engine::cancelation_signal::{
    CancelationSignal, CancelationSignalObserver,
};
use components_sync_s4::clock::SystemClock;
use components_sync_s4::engine::net::http_post_provider::HttpPostProvider;
use components_sync_s7::engine::net::server_connection_manager::{
    HttpResponse, PostBufferTransport, ServerConnectionCode, ServerConnectionManager,
};
use net_base_s2::net_error_list::OK;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_s2::gurl::GURL;

/// `net::HTTP_UNAUTHORIZED`.
const HTTP_UNAUTHORIZED: i32 = 401;

/// The content type of a sync request. It must be octet-stream, or the payload
/// may be parsed for a cookie.
const SYNC_CONTENT_TYPE: &str = "application/octet-stream";

/// Aborts one request from any thread. The C++ `HttpPostProvider::Abort()` is
/// thread safe, so an implementation can be signalled by the cancelation
/// signal.
pub trait AbortHandle: Send + Sync {
    /// `HttpPostProvider::Abort()`: abandons the pending POST, and unblocks the
    /// caller of `make_synchronous_post`.
    fn abort(&self);
}

/// Makes the HTTP post providers of the sync engine. Each provider comes with
/// the [`AbortHandle`] that aborts it from another thread.
///
/// The C++ `HttpPostProviderFactory` returns only the provider. The handle is
/// added here, because the cancelation signal calls the abort from another
/// thread, and the provider is not `Send`.
pub trait PostProviderFactory {
    /// The provider, `HttpPostProvider` in C++.
    type Provider: HttpPostProvider;

    /// `Create()`: a new provider, and the handle that aborts it.
    fn create(&self) -> (Self::Provider, Arc<dyn AbortHandle>);
}

/// `Connection`: the cancelation observer of one request. It holds only the
/// abort handle, which is `Send + Sync`, so the observer is too.
struct Connection {
    abort_handle: Arc<dyn AbortHandle>,
}

impl CancelationSignalObserver for Connection {
    /// `Connection::OnCancelationSignalReceived()`: aborts the provider.
    fn on_cancelation_signal_received(&self) {
        self.abort_handle.abort();
    }
}

/// Unregisters the observer when the request ends, as `absl::Cleanup` does.
struct UnregisterOnDrop<'a> {
    cancelation_signal: &'a CancelationSignal,
    observer: Arc<dyn CancelationSignalObserver>,
}

impl Drop for UnregisterOnDrop<'_> {
    fn drop(&mut self) {
        self.cancelation_signal.unregister_handler(&self.observer);
    }
}

/// The access token that the connection manager uses in its requests. It is
/// shared between the manager and its transport, since the transport clears it.
type SharedAccessToken = Rc<RefCell<AccessTokenInfo>>;

/// `SyncServerConnectionManager::PostBuffer` and `Connection`: posts one request
/// with a provider from the factory.
pub struct SyncPostBufferTransport<'a, F: PostProviderFactory> {
    sync_request_url: GURL,
    post_provider_factory: F,
    cancelation_signal: &'a CancelationSignal,
    cached_access_token_info: SharedAccessToken,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
}

impl<F: PostProviderFactory> SyncPostBufferTransport<'_, F> {
    /// `Connection::PostRequestAndDownloadResponse`.
    fn post_request_and_download_response(
        &self,
        access_token: &str,
        payload: &[u8],
        buffer_out: &mut Vec<u8>,
    ) -> HttpResponse {
        let (mut post_provider, abort_handle) = self.post_provider_factory.create();
        post_provider.set_url(&self.sync_request_url);
        if !access_token.is_empty() {
            let mut headers = HttpRequestHeaders::new();
            headers.set_header(
                b"Authorization",
                format!("Bearer {access_token}").as_bytes(),
            );
            post_provider.set_extra_request_headers(&headers);
        }
        post_provider.set_post_payload(SYNC_CONTENT_TYPE, payload);

        // Issue the POST, blocking until it finishes.
        let observer: Arc<dyn CancelationSignalObserver> = Arc::new(Connection { abort_handle });
        if !self.cancelation_signal.try_register_handler(&observer) {
            // Return early because cancelation signal was signaled.
            return HttpResponse::for_unspecified_error();
        }
        let _unregister = UnregisterOnDrop {
            cancelation_signal: self.cancelation_signal,
            observer,
        };

        let mut net_error_code = OK;
        let mut http_status_code = 0;
        if !post_provider.make_synchronous_post(&mut net_error_code, &mut http_status_code) {
            debug_assert_ne!(net_error_code, OK);
            return HttpResponse::for_net_error(net_error_code);
        }

        // We got a server response, copy over response codes and content.
        let mut response = HttpResponse::for_http_status_code(http_status_code);
        response.content_length =
            i64::try_from(post_provider.get_response_content_length()).unwrap_or(i64::MAX);
        // Write the content into the buffer.
        buffer_out.clear();
        buffer_out.extend_from_slice(post_provider.get_response_content());
        response
    }

    /// `ClearCachedAccessToken()`, which the base class has in C++.
    fn clear_cached_access_token(&self) {
        *self.cached_access_token_info.borrow_mut() = AccessTokenInfo::default();
    }
}

impl<F: PostProviderFactory> PostBufferTransport for SyncPostBufferTransport<'_, F> {
    /// `SyncServerConnectionManager::PostBuffer`.
    fn post_buffer(
        &mut self,
        buffer_in: &[u8],
        buffer_out: &mut Vec<u8>,
        access_token_info: &AccessTokenInfo,
    ) -> HttpResponse {
        let is_access_token_valid = ServerConnectionManager::<Self>::is_access_token_info_valid(
            access_token_info,
            self.clock.now(),
        );
        self.histograms
            .record("Sync.URLFetchAccessToken", i64::from(is_access_token_valid));
        if !is_access_token_valid {
            self.clear_cached_access_token();
            return HttpResponse::for_http_status_code(HTTP_UNAUTHORIZED);
        }

        if self.cancelation_signal.is_signalled() {
            return HttpResponse::for_unspecified_error();
        }

        // Note that the post may be aborted by now, which will just cause the
        // request to fail with CONNECTION_UNAVAILABLE.
        let http_response = self.post_request_and_download_response(
            &access_token_info.token,
            buffer_in,
            buffer_out,
        );
        if http_response.server_status == ServerConnectionCode::SyncAuthError {
            self.clear_cached_access_token();
        }
        http_response
    }
}

/// `SyncServerConnectionManager`: a [`ServerConnectionManager`] whose requests
/// are posted through the provider factory.
///
/// The methods that the C++ class inherits and that read the cached access
/// token are implemented here, since the cache is kept with the transport. The
/// other methods of the base class are reached through [`Deref`].
pub struct SyncServerConnectionManager<'a, F: PostProviderFactory> {
    base: ServerConnectionManager<SyncPostBufferTransport<'a, F>>,
    features: FeatureList,
    cached_access_token_info: SharedAccessToken,
}

impl<'a, F: PostProviderFactory> SyncServerConnectionManager<'a, F> {
    /// `SyncServerConnectionManager(sync_request_url, factory,
    /// cancelation_signal)`, with the system clock, the default features and a
    /// histogram sink of its own.
    pub fn new(
        sync_request_url: GURL,
        post_provider_factory: F,
        cancelation_signal: &'a CancelationSignal,
    ) -> Self {
        Self::new_with_environment(
            sync_request_url,
            post_provider_factory,
            cancelation_signal,
            FeatureList::default(),
            Rc::new(SystemClock),
            Histograms::default(),
        )
    }

    /// The constructor with the feature flags, the clock and the histograms that
    /// the C++ reads from the process.
    pub fn new_with_environment(
        sync_request_url: GURL,
        post_provider_factory: F,
        cancelation_signal: &'a CancelationSignal,
        features: FeatureList,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        let cached_access_token_info: SharedAccessToken =
            Rc::new(RefCell::new(AccessTokenInfo::default()));
        let transport = SyncPostBufferTransport {
            sync_request_url,
            post_provider_factory,
            cancelation_signal,
            cached_access_token_info: Rc::clone(&cached_access_token_info),
            histograms,
            clock: Rc::clone(&clock),
        };
        Self {
            base: ServerConnectionManager::new(transport, features.clone(), clock),
            features,
            cached_access_token_info,
        }
    }

    /// `ServerConnectionManager::PostBufferWithAccessToken`: posts with the
    /// given token.
    pub fn post_buffer_with_access_token(
        &mut self,
        buffer_in: &[u8],
        buffer_out: &mut Vec<u8>,
        access_token_info: &AccessTokenInfo,
    ) -> HttpResponse {
        self.base
            .post_buffer_with_access_token(buffer_in, buffer_out, access_token_info)
    }

    /// `ServerConnectionManager::PostBufferWithCachedAuth`.
    ///
    /// # Panics
    ///
    /// The C++ CHECKs that the propagated access token feature is off.
    pub fn post_buffer_with_cached_auth(
        &mut self,
        buffer_in: &[u8],
        buffer_out: &mut Vec<u8>,
    ) -> HttpResponse {
        assert!(!self.features.is_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN));
        let token = self.cached_access_token_info.borrow().clone();
        self.base
            .post_buffer_with_access_token(buffer_in, buffer_out, &token)
    }

    /// `ServerConnectionManager::SetAccessTokenInfo`. Returns false if the
    /// token is empty or expired, and the server is then in the auth error
    /// state.
    ///
    /// # Panics
    ///
    /// The C++ CHECKs that the propagated access token feature is off.
    pub fn set_access_token_info(&mut self, access_token_info: AccessTokenInfo) -> bool {
        assert!(!self.features.is_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN));
        *self.cached_access_token_info.borrow_mut() = access_token_info.clone();
        // The base class keeps its own copy of the token, which its unshadowed
        // methods read. It is set here too, so that both copies agree. The base
        // class sets the auth error state and notifies the listeners when the
        // token is not valid.
        let is_valid = self.base.set_access_token_info(access_token_info);
        if !is_valid {
            *self.cached_access_token_info.borrow_mut() = AccessTokenInfo::default();
        }
        is_valid
    }

    /// `ServerConnectionManager::HasCachedAccessToken`.
    ///
    /// # Panics
    ///
    /// The C++ CHECKs that the propagated access token feature is off.
    pub fn has_cached_access_token(&self) -> bool {
        assert!(!self.features.is_enabled(&SYNC_USE_PROPAGATED_ACCESS_TOKEN));
        !self.cached_access_token_info.borrow().token.is_empty()
    }
}

impl<'a, F: PostProviderFactory> Deref for SyncServerConnectionManager<'a, F> {
    type Target = ServerConnectionManager<SyncPostBufferTransport<'a, F>>;

    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

#[cfg(test)]
mod tests;
