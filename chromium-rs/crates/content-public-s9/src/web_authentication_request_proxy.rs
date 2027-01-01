// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/web_authentication_request_proxy.h`.
//!
//! The proxy is an interface that a virtual authenticator implements. The
//! request id is an `i32`, as in C++.

use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator::{
    GetAssertionAuthenticatorResponse, MakeCredentialAuthenticatorResponse,
    PublicKeyCredentialCreationOptions, PublicKeyCredentialRequestOptions,
    WebAuthnDOMExceptionDetails,
};
use url_s3::origin::Origin;

/// `content::WebAuthenticationRequestProxy::RequestId`.
pub type RequestId = i32;

/// `content::WebAuthenticationRequestProxy::CreateCallback`.
pub type CreateCallback = Box<
    dyn FnOnce(
        RequestId,
        Option<WebAuthnDOMExceptionDetails>,
        Option<MakeCredentialAuthenticatorResponse>,
    ),
>;

/// `content::WebAuthenticationRequestProxy::GetCallback`.
pub type GetCallback = Box<
    dyn FnOnce(
        RequestId,
        Option<WebAuthnDOMExceptionDetails>,
        Option<GetAssertionAuthenticatorResponse>,
    ),
>;

/// `content::WebAuthenticationRequestProxy::IsUvpaaCallback`.
pub type IsUvpaaCallback = Box<dyn FnOnce(bool)>;

/// `content::WebAuthenticationRequestProxy`.
pub trait WebAuthenticationRequestProxy {
    /// Whether the proxy handles requests from `caller_origin`.
    fn is_active(&self, caller_origin: &Origin) -> bool;

    fn signal_create_request(
        &mut self,
        options: &PublicKeyCredentialCreationOptions,
        callback: CreateCallback,
    ) -> RequestId;

    fn signal_get_request(
        &mut self,
        options: &PublicKeyCredentialRequestOptions,
        callback: GetCallback,
    ) -> RequestId;

    fn signal_is_uvpaa_request(&mut self, callback: IsUvpaaCallback) -> RequestId;

    fn cancel_request(&mut self, request_id: RequestId);
}
