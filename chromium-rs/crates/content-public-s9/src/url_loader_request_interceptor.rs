// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/url_loader_request_interceptor.{h,cc}`.
//!
//! The interceptor is the embedder's hook for requests. The Mojo pipes and the
//! throttling loader of `blink` are in other slices. They are the associated
//! types `Receiver`, `Client` and `Throttler`.

use content_public_s7::stand_ins::BrowserContextRef;

/// `URLLoaderRequestInterceptor::LoaderCallback`: it gets the handler, or
/// nothing when the interceptor does not serve the request.
pub type LoaderCallback<Req, Rcv, Cli> = Box<dyn FnOnce(Option<RequestHandler<Req, Rcv, Cli>>)>;

/// `content::URLLoaderRequestInterceptor::RequestHandler`: it takes the
/// resource request, the receiver and the client, and serves the request.
pub type RequestHandler<Req, Rcv, Cli> = Box<dyn FnOnce(&Req, Rcv, Cli)>;

/// `content::URLLoaderRequestInterceptor`.
pub trait UrlLoaderRequestInterceptor {
    /// The resource request, `network::ResourceRequest`.
    type ResourceRequest;
    /// The pending receiver of the loader, `network::mojom::URLLoader`.
    type Receiver;
    /// The pending remote of the client, `network::mojom::URLLoaderClient`.
    type Client;
    /// `blink::ThrottlingURLLoader`.
    type ThrottlingUrlLoader;
    /// `network::URLLoaderCompletionStatus`.
    type CompletionStatus;
    /// `network::mojom::URLResponseHead`, as the head pointer holds it.
    type ResponseHead;
    /// `mojo::ScopedDataPipeConsumerHandle`.
    type BodyConsumer;
    /// `mojo::PendingReceiver<network::mojom::URLLoaderClient>`.
    type ClientReceiver;

    /// Calls `callback` with a handler, or with nothing, which means that this
    /// interceptor does not serve the request.
    fn maybe_create_loader(
        &mut self,
        tentative_resource_request: &Self::ResourceRequest,
        browser_context: &dyn BrowserContextRef,
        callback: LoaderCallback<Self::ResourceRequest, Self::Receiver, Self::Client>,
    );

    /// The C++ default returns false and changes nothing.
    fn maybe_create_loader_for_response(
        &mut self,
        _status: &Self::CompletionStatus,
        _request: &Self::ResourceRequest,
        _response_head: &mut Option<Self::ResponseHead>,
        _response_body: &mut Option<Self::BodyConsumer>,
        _client_receiver: &mut Option<Self::ClientReceiver>,
        _url_loader: &mut Option<Self::ThrottlingUrlLoader>,
    ) -> bool {
        false
    }
}
