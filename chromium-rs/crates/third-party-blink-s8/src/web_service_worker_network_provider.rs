// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/modules/service_worker/web_service_worker_network_provider.h`.
//!
//! The header is an interface. The types that the C++ names and that have no
//! port in any crate are associated types: `WebURLRequest` (the
//! `third_party_blink_s2::web_url_request` type takes a resource request
//! generic, so the trait leaves the request type to the implementor), the
//! `network::ResourceRequest` and `network::SharedURLLoaderFactory` types, and
//! the service worker mojom enums (`ControllerServiceWorkerMode`,
//! `ServiceWorkerFetchHandlerType`, `ServiceWorkerFetchHandlerBypassOption`),
//! whose generated code is not in `chromium-mojom`.

use std::rc::Rc;

/// `blink::WebServiceWorkerNetworkProvider`.
pub trait WebServiceWorkerNetworkProvider {
    /// `WebURLRequest`.
    type WebUrlRequest: ?Sized;
    /// `network::ResourceRequest`.
    type ResourceRequest: ?Sized;
    /// `network::SharedURLLoaderFactory`.
    type SharedUrlLoaderFactory: ?Sized;
    /// `blink::mojom::ControllerServiceWorkerMode`.
    type ControllerServiceWorkerMode;
    /// `blink::mojom::ServiceWorkerFetchHandlerType`.
    type ServiceWorkerFetchHandlerType;
    /// `blink::mojom::ServiceWorkerFetchHandlerBypassOption`.
    type ServiceWorkerFetchHandlerBypassOption;

    /// `WillSendRequest(WebURLRequest&)`.
    fn will_send_request(&mut self, request: &mut Self::WebUrlRequest);

    /// `GetSubresourceLoaderFactory`. Returns `None` where the C++ returns a
    /// null `scoped_refptr`.
    fn get_subresource_loader_factory(
        &mut self,
        network_request: &Self::ResourceRequest,
        is_from_origin_dirty_style_sheet: bool,
    ) -> Option<Rc<Self::SharedUrlLoaderFactory>>;

    /// `GetControllerServiceWorkerMode()`.
    fn get_controller_service_worker_mode(&self) -> Self::ControllerServiceWorkerMode;

    /// `GetFetchHandlerType()`.
    fn get_fetch_handler_type(&self) -> Self::ServiceWorkerFetchHandlerType;

    /// `GetFetchHandlerBypassOption()`.
    fn get_fetch_handler_bypass_option(&self) -> Self::ServiceWorkerFetchHandlerBypassOption;

    /// `ControllerServiceWorkerID()`.
    fn controller_service_worker_id(&self) -> i64;

    /// `DispatchNetworkQuiet()`.
    fn dispatch_network_quiet(&mut self);
}
