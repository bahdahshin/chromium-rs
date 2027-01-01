// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/authenticator_common.h`.
//!
//! The callbacks have the types of the `blink::mojom::Authenticator` replies.

use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator::{
    AuthenticatorStatus, GetCredentialOptions, GetCredentialResponse,
    MakeCredentialAuthenticatorResponse, PaymentOptions, PublicKeyCredentialCreationOptions,
    WebAuthnDOMExceptionDetails,
};
use url_s3::origin::Origin;

use crate::stand_ins::RenderFrameHost;

/// `blink::mojom::Authenticator::MakeCredentialCallback`.
pub type MakeCredentialCallback = Box<
    dyn FnOnce(
        AuthenticatorStatus,
        Option<MakeCredentialAuthenticatorResponse>,
        Option<WebAuthnDOMExceptionDetails>,
    ),
>;

/// `blink::mojom::Authenticator::GetCredentialCallback`.
pub type GetCredentialCallback = Box<dyn FnOnce(GetCredentialResponse)>;

/// `blink::mojom::Authenticator::IsUserVerifyingPlatformAuthenticatorAvailableCallback`.
pub type IsUserVerifyingPlatformAuthenticatorAvailableCallback = Box<dyn FnOnce(bool)>;

/// `blink::mojom::Authenticator::IsConditionalMediationAvailableCallback`.
pub type IsConditionalMediationAvailableCallback = Box<dyn FnOnce(bool)>;

/// `content::AuthenticatorCommon`: the WebAuthn code that is common to the
/// authenticators.
pub trait AuthenticatorCommon {
    /// `AuthenticatorCommon::MakeCredential`: creates a new credential on
    /// behalf of `caller_origin`. `payment_options`, when set, is put into the
    /// asserted `clientDataJson` for Secure Payment Confirmation.
    fn make_credential(
        &mut self,
        caller_origin: Origin,
        options: PublicKeyCredentialCreationOptions,
        payment_options: Option<PaymentOptions>,
        callback: MakeCredentialCallback,
    );

    /// `AuthenticatorCommon::GetCredential`: generates a WebAuthn assertion on
    /// behalf of `caller_origin`. `payment_options`, when set, is put into the
    /// asserted `clientDataJson` after the Secure Payment Confirmation dialog.
    fn get_credential(
        &mut self,
        caller_origin: Origin,
        options: GetCredentialOptions,
        payment_options: Option<PaymentOptions>,
        callback: GetCredentialCallback,
    );

    /// `AuthenticatorCommon::IsUserVerifyingPlatformAuthenticatorAvailable`.
    fn is_user_verifying_platform_authenticator_available(
        &mut self,
        caller_origin: Origin,
        callback: IsUserVerifyingPlatformAuthenticatorAvailableCallback,
    );

    /// `AuthenticatorCommon::IsConditionalMediationAvailable`: whether
    /// WebAuthn conditional mediation is available for `caller_origin`.
    fn is_conditional_mediation_available(
        &mut self,
        caller_origin: Origin,
        callback: IsConditionalMediationAvailableCallback,
    );

    /// `AuthenticatorCommon::Cancel`: cancels an ongoing request. Only one
    /// MakeCredential or GetAssertion call is allowed at a time.
    fn cancel(&mut self);

    /// `AuthenticatorCommon::Cleanup`: cleanup after the request completes.
    fn cleanup(&mut self);

    /// `AuthenticatorCommon::DisableUI`.
    fn disable_ui(&mut self);

    /// `AuthenticatorCommon::DisableTLSCheck`: disables the TLS security level
    /// check for the tab hosting the request.
    fn disable_tls_check(&mut self);

    /// `AuthenticatorCommon::GetRenderFrameHost`: the frame given to the
    /// constructor. `None` once the frame is destroyed.
    fn get_render_frame_host(&self) -> Option<&dyn RenderFrameHost>;

    /// `AuthenticatorCommon::EnableRequestProxyExtensionsAPISupport`: lets
    /// remote desktop extensions act as a request proxy for this instance.
    fn enable_request_proxy_extensions_api_support(&mut self);

    /// `AuthenticatorCommon::IsGetMatchingCredentialIdsSupported`.
    fn is_get_matching_credential_ids_supported(&self) -> bool;

    /// `AuthenticatorCommon::GetMatchingCredentialIds`: asks the platform
    /// authenticator which of `credential_ids` match `relying_party_id`.
    /// Credential IDs are bytes.
    fn get_matching_credential_ids(
        &mut self,
        relying_party_id: &str,
        credential_ids: &[Vec<u8>],
        require_third_party_payment_bit: bool,
        callback: Box<dyn FnOnce(Vec<Vec<u8>>)>,
    );
}
