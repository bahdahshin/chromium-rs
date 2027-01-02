// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/payment_app_provider.h`.
//!
//! The service worker based payment apps, as seen from the Chrome layer. The
//! class is a singleton per `WebContents`, and all methods are called on the
//! UI thread. The implementation is in `payment_app_provider_impl.cc`, which
//! is not in this slice.
//!
//! Differences from the C++:
//!
//! - The `payments.mojom` types that the methods take and return are not in
//!   `chromium-mojom`. They are associated types, which the implementation
//!   supplies: [`PaymentAppProvider::PaymentHandlerResponse`] and the others.
//! - `SupportedDelegations` is an associated type, as it is a struct of
//!   `content/browser/payments` that is not in this slice.
//! - Strings are `&str`, and the callbacks are `Box<dyn FnOnce>`.

use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use third_party_api::skia::Bitmap;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `content::PaymentAppProvider`.
pub trait PaymentAppProvider {
    /// `content::WebContents`.
    type WebContents: ?Sized;
    /// `payments::mojom::PaymentHandlerResponsePtr`.
    type PaymentHandlerResponse;
    /// `payments::mojom::CanMakePaymentResponsePtr`.
    type CanMakePaymentResponse;
    /// `payments::mojom::PaymentRequestEventDataPtr`.
    type PaymentRequestEventData;
    /// `payments::mojom::CanMakePaymentEventDataPtr`.
    type CanMakePaymentEventData;
    /// `payments::mojom::PaymentHandlerStatus`.
    type PaymentHandlerStatus;
    /// `payments::mojom::PaymentEventResponseType`.
    type PaymentEventResponseType;
    /// `content::SupportedDelegations`.
    type SupportedDelegations;

    /// `GetOrCreateForWebContents`: the provider of a `WebContents`, created if
    /// needed. Implemented by the embedder.
    fn get_or_create_for_web_contents(web_contents: &Self::WebContents) -> &Self
    where
        Self: Sized;

    /// `InvokePaymentApp`: sends a payment request event to a payment app.
    fn invoke_payment_app(
        &self,
        registration_id: i64,
        sw_origin: &Origin,
        event_data: Self::PaymentRequestEventData,
        callback: Box<dyn FnOnce(Self::PaymentHandlerResponse)>,
    );

    /// `InstallAndInvokePaymentApp`: installs a payment app, then invokes it.
    /// `registration_id_callback` is called with the registration ID first.
    #[allow(clippy::too_many_arguments)]
    fn install_and_invoke_payment_app(
        &self,
        requesting_frame_id: GlobalRenderFrameHostId,
        event_data: Self::PaymentRequestEventData,
        app_name: &str,
        app_icon: &Bitmap,
        sw_js_url: &GURL,
        sw_scope: &GURL,
        sw_use_cache: bool,
        method: &str,
        supported_delegations: &Self::SupportedDelegations,
        registration_id_callback: Box<dyn FnOnce(i64)>,
        callback: Box<dyn FnOnce(Self::PaymentHandlerResponse)>,
    );

    /// `UpdatePaymentAppMetadata`: updates the metadata of an installed app.
    #[allow(clippy::too_many_arguments)]
    fn update_payment_app_metadata(
        &self,
        registration_id: i64,
        instrument_key: &str,
        name: &str,
        string_encoded_icon: &str,
        method_name: &str,
        supported_delegations: &Self::SupportedDelegations,
        callback: Box<dyn FnOnce(Self::PaymentHandlerStatus)>,
    );

    /// `CanMakePayment`: asks a payment app whether it can make a payment.
    fn can_make_payment(
        &self,
        registration_id: i64,
        sw_origin: &Origin,
        payment_request_id: &str,
        event_data: Self::CanMakePaymentEventData,
        callback: Box<dyn FnOnce(Self::CanMakePaymentResponse)>,
    );

    /// `AbortPayment`: aborts a payment. `callback` gets whether it succeeded.
    fn abort_payment(
        &self,
        registration_id: i64,
        sw_origin: &Origin,
        payment_request_id: &str,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// `SetOpenedWindow`: sets the window of the payment handler. At most one
    /// window is open per browser context. The previous one is closed.
    fn set_opened_window(&self, payment_handler_web_contents: &Self::WebContents);

    /// `CloseOpenedWindow`.
    fn close_opened_window(&self);

    /// `OnClosingOpenedWindow`: the window of the payment handler is closing or
    /// was closed by the user, so the payment request is aborted.
    fn on_closing_opened_window(&self, reason: Self::PaymentEventResponseType);

    /// `SetRegistrationId`: the service worker registration of the payment
    /// handler. Used to notify the service worker when the window's renderer
    /// crashes or stops responding.
    fn set_registration_id(&self, registration_id: i64);

    /// `OnPaymentHandlerDisconnected`.
    fn on_payment_handler_disconnected(&self);

    /// `InstallPaymentAppForTesting`: installs a payment app for a test. The
    /// callback gets whether it succeeded.
    fn install_payment_app_for_testing(
        &self,
        app_icon: &Bitmap,
        service_worker_javascript_file_url: &GURL,
        service_worker_scope: &GURL,
        payment_method_identifier: &str,
        requesting_frame_id: GlobalRenderFrameHostId,
        callback: Box<dyn FnOnce(bool)>,
    );
}
