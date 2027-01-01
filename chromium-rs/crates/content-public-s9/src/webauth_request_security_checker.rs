// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/webauth_request_security_checker.{h,cc}`.
//!
//! The checker is a reference-counted interface, so callers hold it as
//! `Rc<dyn WebAuthRequestSecurityChecker>`. The `RemoteValidation` of
//! `webauthn` is not in any slice, and is an associated type.

use std::rc::Rc;

use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator::AuthenticatorStatus;
use url_s3::origin::Origin;

/// `content::WebAuthRequestSecurityChecker::RequestType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestType {
    MakeCredential,
    MakePaymentCredential,
    GetAssertion,
    GetPaymentCredentialAssertion,
    Report,
}

/// `content::WebAuthRequestSecurityChecker::RemoteDesktopParams`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteDesktopParams {
    pub origin: Origin,
    pub skip_rp_id_validation: bool,
}

/// `content::WebAuthRequestSecurityChecker`.
pub trait WebAuthRequestSecurityChecker {
    /// `webauthn::RemoteValidation`.
    type RemoteValidation;

    /// Validates the caller's origin and the relying party id. `callback` gets
    /// the status once the check is done.
    fn validate_domain_and_relying_party_id(
        &self,
        caller_origin: &Origin,
        relying_party_id: &str,
        request_type: RequestType,
        remote_desktop_client_override: Option<&RemoteDesktopParams>,
        callback: Box<dyn FnOnce(AuthenticatorStatus)>,
    ) -> Option<Self::RemoteValidation>;
}

/// Shares a checker, as `scoped_refptr` does in C++.
pub type SharedWebAuthRequestSecurityChecker<V> =
    Rc<dyn WebAuthRequestSecurityChecker<RemoteValidation = V>>;
