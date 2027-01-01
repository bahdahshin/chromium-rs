// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/internal_authenticator.h`: the
//! interface of the browser-side authenticator that a frame uses to create and
//! use credentials. The implementation is not in this slice, so the interface
//! is a trait.

use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator::{
    AuthenticatorStatus, GetAssertionAuthenticatorResponse, MakeCredentialAuthenticatorResponse,
    PaymentOptions, PublicKeyCredentialCreationOptions, PublicKeyCredentialRequestOptions,
    WebAuthnDOMExceptionDetails,
};
use url_s3::origin::Origin;

/// `GetMatchingCredentialIdsCallback`: receives the matching credential IDs.
pub type GetMatchingCredentialIdsCallback = Box<dyn FnOnce(Vec<Vec<u8>>)>;

/// `blink::mojom::Authenticator::MakeCredentialCallback`: the status, the
/// response (`None` on failure) and the DOM exception details, if any.
pub type MakeCredentialCallback = Box<
    dyn FnOnce(
        AuthenticatorStatus,
        Option<MakeCredentialAuthenticatorResponse>,
        Option<WebAuthnDOMExceptionDetails>,
    ),
>;

/// `InternalAuthenticator::GetAssertionCallback`: the status, the response
/// (`None` on failure) and the DOM exception details, if any.
pub type GetAssertionCallback = Box<
    dyn FnOnce(
        AuthenticatorStatus,
        Option<GetAssertionAuthenticatorResponse>,
        Option<WebAuthnDOMExceptionDetails>,
    ),
>;

/// `IsUserVerifyingPlatformAuthenticatorAvailableCallback`.
pub type IsUserVerifyingPlatformAuthenticatorAvailableCallback = Box<dyn FnOnce(bool)>;

/// `webauthn::InternalAuthenticator`.
///
/// `RenderFrameHost` is the type of the frame that this authenticator is bound
/// to. The C++ returns a non-owned pointer, which is `None` here when there is no
/// frame.
pub trait InternalAuthenticator {
    /// The type of `content::RenderFrameHost` of the embedder.
    type RenderFrameHost: ?Sized;

    /// Sets the effective origin of the caller. Since this may be a browser
    /// process, the Relying Party ID may be different from the renderer's
    /// origin.
    fn set_effective_origin(&mut self, origin: &Origin);

    /// Sets the payment information to be added to the "clientDataJson". Should
    /// be used only if the user has confirmed the payment information that was
    /// displayed to the user.
    fn set_payment_options(&mut self, payment: Option<PaymentOptions>);

    /// Gets the credential info for a new public key credential created by an
    /// authenticator for the given `options`. Invokes `callback` with
    /// credentials if authentication was successful.
    fn make_credential(
        &mut self,
        options: PublicKeyCredentialCreationOptions,
        callback: MakeCredentialCallback,
    );

    /// Uses an existing credential to produce an assertion for the given
    /// `options`. Invokes `callback` with the assertion response if
    /// authentication was successful.
    fn get_assertion(
        &mut self,
        options: PublicKeyCredentialRequestOptions,
        callback: GetAssertionCallback,
    );

    /// Reports whether the user platform provides an authenticator that can
    /// verify the user.
    fn is_user_verifying_platform_authenticator_available(
        &mut self,
        callback: IsUserVerifyingPlatformAuthenticatorAvailableCallback,
    );

    /// Reports whether an authenticator supports the GetMatchingCredentialIds API.
    fn is_get_matching_credential_ids_supported(&mut self) -> bool;

    /// Queries the authenticator for known credentials for `relying_party_id`
    /// which are also in `credential_ids`. Optionally, restricts the result to
    /// third-party payment enabled credentials.
    fn get_matching_credential_ids(
        &mut self,
        relying_party_id: &str,
        credential_ids: &[Vec<u8>],
        require_third_party_payment_bit: bool,
        callback: GetMatchingCredentialIdsCallback,
    );

    /// Cancels an ongoing `make_credential` or `get_assertion` request. Only one
    /// of them is allowed at a time, and any future calls are cancelled.
    fn cancel(&mut self);

    /// Returns the frame associated with this authenticator, if any. It is not
    /// owned here, and can be used for observing the frame's deletion.
    fn get_render_frame_host(&self) -> Option<&Self::RenderFrameHost>;
}
