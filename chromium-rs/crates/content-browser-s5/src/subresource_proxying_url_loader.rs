// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/loader/subresource_proxying_url_loader`: a URL loader that
//! forwards a subresource request to the network, and forwards the replies to a
//! client. The interceptors see the request and the replies on the way.
//!
//! The loader is kept in an `Rc`: its client receiver is served by a target that
//! holds a `Weak` reference to it, so the receiver does not keep it alive.
//!
//! The C++ constructor converts the `network::ResourceRequest` to the mojom
//! request itself (a typemap). The crates have no such conversion, so the caller
//! gives it as `to_url_request`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::bad_message::BadMessageReporter;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::early_hints::EarlyHints;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_mojom::url::mojom::url::Url;
use content_public_s9::weak_document_ptr::WeakDocumentPtr;
use net_extras_s1::redirect_info::RedirectInfo;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;

/// `SubresourceProxyingURLLoader::Interceptor`: sees the request and the replies.
pub trait Interceptor {
    /// `WillStartRequest(headers)`.
    fn will_start_request(&self, headers: &mut HttpRequestHeaders);

    /// `WillFollowRedirect(new_url, removed_headers, modified_headers)`.
    fn will_follow_redirect(
        &self,
        new_url: Option<&Url>,
        removed_headers: &mut Vec<String>,
        modified_headers: &mut HttpRequestHeaders,
    );

    /// `OnReceiveRedirect(redirect_info, head)`.
    fn on_receive_redirect(&self, redirect_info: &RedirectInfo, head: &mut URLResponseHead);

    /// `OnReceiveResponse(head)`.
    fn on_receive_response(&self, head: &mut URLResponseHead);
}

/// `content::SubresourceProxyingURLLoader`.
pub struct SubresourceProxyingURLLoader {
    /// `resource_request_`: the request as the client made it.
    resource_request: ResourceRequest,
    /// `loader_`: the loader of the network.
    loader: Remote<dyn URLLoader>,
    /// `forwarding_client_`: reset when the network connection fails.
    forwarding_client: RefCell<Option<Remote<dyn URLLoaderClient>>>,
    /// `interceptors_`. The C++ constructor only reads it, so it is empty.
    interceptors: Vec<Box<dyn Interceptor>>,
    /// `client_receiver_`: the receiver of the network's replies.
    client_receiver: RefCell<Option<Receiver<dyn URLLoaderClient>>>,
    /// `redirect_pending_`.
    redirect_pending: Cell<bool>,
}

/// The target of the client receiver. It holds a `Weak` reference to the loader.
struct ClientTarget {
    loader: Weak<SubresourceProxyingURLLoader>,
}

impl SubresourceProxyingURLLoader {
    /// `SubresourceProxyingURLLoader(document, request_id, options,
    /// resource_request, client, traffic_annotation, network_loader_factory)`.
    ///
    /// # Panics
    ///
    /// Panics when `network_loader_factory` is `None`, as the C++ `CHECK` does.
    #[allow(clippy::too_many_arguments)]
    pub fn new<H: ?Sized>(
        queue: &TaskQueue,
        _document: WeakDocumentPtr<H>,
        request_id: i32,
        options: u32,
        resource_request: ResourceRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
        network_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        to_url_request: impl Fn(&ResourceRequest) -> URLRequest,
    ) -> Rc<Self> {
        let Some(network_loader_factory) = network_loader_factory else {
            panic!("SubresourceProxyingURLLoader needs a network loader factory");
        };
        // The C++ copies the request, and the interceptors change the copy. The
        // interceptors are empty, since the C++ constructor only reads them, so the
        // request is sent as it was made.
        let interceptors: Vec<Box<dyn Interceptor>> = Vec::new();
        let (loader_remote, loader_receiver) = bindings::pipe::<dyn URLLoader>(queue);
        let (client_remote, client_receiver) = bindings::pipe::<dyn URLLoaderClient>(queue);
        network_loader_factory.create_loader_and_start(
            loader_receiver,
            request_id,
            options,
            to_url_request(&resource_request),
            client_remote,
            traffic_annotation,
        );
        let this = Rc::new(Self {
            resource_request,
            loader: loader_remote.bind(),
            forwarding_client: RefCell::new(Some(client.bind())),
            interceptors,
            client_receiver: RefCell::new(None),
            redirect_pending: Cell::new(false),
        });
        let target: Rc<dyn URLLoaderClient> = Rc::new(ClientTarget {
            loader: Rc::downgrade(&this),
        });
        let receiver = client_receiver.bind(target);
        let weak = Rc::downgrade(&this);
        receiver.set_disconnect_handler(move || {
            if let Some(loader) = weak.upgrade() {
                loader.on_network_connection_error();
            }
        });
        *this.client_receiver.borrow_mut() = Some(receiver);
        this
    }

    /// The request that the client made, as it was given to the loader.
    pub fn resource_request(&self) -> &ResourceRequest {
        &self.resource_request
    }

    /// `FollowRedirect(headers_update_params, new_url)`. A call when no redirect
    /// waits is reported to `bad_message`, and the request is not forwarded.
    ///
    /// The interceptors are always empty (see [`Self::new`]), so the C++ loop that
    /// calls `WillFollowRedirect` on each of them does nothing here. The
    /// parameters are forwarded unchanged.
    pub fn follow_redirect(
        &self,
        bad_message: &dyn BadMessageReporter,
        headers_update_params: HttpRequestHeadersUpdateParams,
        new_url: Option<Url>,
    ) {
        if !self.redirect_pending.get() {
            bad_message.report_bad_message("Unexpected FollowRedirect");
            return;
        }
        self.redirect_pending.set(false);
        debug_assert!(self.interceptors.is_empty());
        self.loader
            .call(move |loader| loader.follow_redirect(headers_update_params, new_url));
    }

    /// `SetPriority(priority, intra_priority_value)`: passes the priority to the
    /// network loader.
    pub fn set_priority(
        &self,
        priority: chromium_mojom::services::network::public::mojom::request_priority::RequestPriority,
        intra_priority_value: i32,
    ) {
        self.loader
            .call(move |loader| loader.set_priority(priority, intra_priority_value));
    }

    /// `OnReceiveEarlyHints(early_hints)`: forwards the early hints.
    fn on_receive_early_hints(&self, early_hints: EarlyHints) {
        self.call_forwarding_client(move |client| client.on_receive_early_hints(early_hints));
    }

    /// `OnReceiveResponse(head, body, cached_metadata)`.
    fn on_receive_response(
        &self,
        mut head: URLResponseHead,
        body: Option<bindings::DataPipeConsumer>,
        cached_metadata: Option<Vec<u8>>,
    ) {
        self.redirect_pending.set(false);
        for interceptor in &self.interceptors {
            interceptor.on_receive_response(&mut head);
        }
        self.call_forwarding_client(move |client| {
            client.on_receive_response(head, body, cached_metadata);
        });
    }

    /// `OnReceiveRedirect(redirect_info, head)`. A redirect that does not hold a
    /// `net::RedirectInfo` closes the forwarding client, since the message cannot
    /// be read.
    fn on_receive_redirect(
        &self,
        redirect_info: URLRequestRedirectInfo,
        mut head: URLResponseHead,
    ) {
        self.redirect_pending.set(true);
        if !self.interceptors.is_empty() {
            let Some(info) = redirect_info.native.get::<RedirectInfo>() else {
                self.on_network_connection_error();
                return;
            };
            for interceptor in &self.interceptors {
                interceptor.on_receive_redirect(info, &mut head);
            }
        }
        self.call_forwarding_client(move |client| {
            client.on_receive_redirect(redirect_info, head);
        });
    }

    /// `OnUploadProgress(current_position, total_size, callback)`.
    fn on_upload_progress(
        &self,
        current_position: i64,
        total_size: i64,
        callback: Box<dyn FnOnce()>,
    ) {
        self.call_forwarding_client(move |client| {
            client.on_upload_progress(current_position, total_size, callback);
        });
    }

    /// `OnTransferSizeUpdated(transfer_size_diff)`.
    fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        self.call_forwarding_client(move |client| {
            client.on_transfer_size_updated(transfer_size_diff);
        });
    }

    /// `OnComplete(status)`.
    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        self.redirect_pending.set(false);
        self.call_forwarding_client(move |client| client.on_complete(status));
    }

    /// `OnNetworkConnectionError()`: the forwarding client is reset.
    fn on_network_connection_error(&self) {
        // The client is dropped after the borrow is released.
        let client = self.forwarding_client.borrow_mut().take();
        drop(client);
    }

    /// Posts `call` to the forwarding client, if it is still there.
    fn call_forwarding_client(&self, call: impl FnOnce(&dyn URLLoaderClient) + 'static) {
        if let Some(client) = self.forwarding_client.borrow().as_ref() {
            client.call(move |client| call(client));
        }
    }
}

impl URLLoaderClient for ClientTarget {
    fn on_receive_early_hints(&self, early_hints: EarlyHints) {
        if let Some(loader) = self.loader.upgrade() {
            loader.on_receive_early_hints(early_hints);
        }
    }

    fn on_receive_response(
        &self,
        head: URLResponseHead,
        body: Option<bindings::DataPipeConsumer>,
        cached_metadata: Option<Vec<u8>>,
    ) {
        if let Some(loader) = self.loader.upgrade() {
            loader.on_receive_response(head, body, cached_metadata);
        }
    }

    fn on_receive_redirect(&self, redirect_info: URLRequestRedirectInfo, head: URLResponseHead) {
        if let Some(loader) = self.loader.upgrade() {
            loader.on_receive_redirect(redirect_info, head);
        }
    }

    fn on_upload_progress(
        &self,
        current_position: i64,
        total_size: i64,
        callback: Box<dyn FnOnce()>,
    ) {
        if let Some(loader) = self.loader.upgrade() {
            loader.on_upload_progress(current_position, total_size, callback);
        }
    }

    fn on_transfer_size_updated(&self, transfer_size_diff: i32) {
        if let Some(loader) = self.loader.upgrade() {
            loader.on_transfer_size_updated(transfer_size_diff);
        }
    }

    fn on_complete(&self, status: URLLoaderCompletionStatus) {
        if let Some(loader) = self.loader.upgrade() {
            loader.on_complete(status);
        }
    }
}
