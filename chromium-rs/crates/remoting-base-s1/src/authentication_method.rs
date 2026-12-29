// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Authentication methods. Ports `remoting/base/authentication_method.{h,cc}`.

use crate::name_value_map::{name_to_value, value_to_name, NameMapElement};

/// `AuthenticationMethod`: an authentication algorithm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AuthenticationMethod {
    Invalid,
    /// SPAKE2 PIN or access code hashed with host_id using HMAC-SHA256.
    SharedSecretSpake2Curve25519,
    /// SPAKE2 using shared pairing secret.
    PairedSpake2Curve25519,
    /// SessionAuthz (Cloud machines). Incompatible with other SessionAuthz modes.
    CloudSessionAuthzSpake2Curve25519,
    /// SessionAuthz (Corp machines). Incompatible with other SessionAuthz modes.
    CorpSessionAuthzSpake2Curve25519,
}

const AUTHENTICATION_METHOD_STRINGS: [NameMapElement<AuthenticationMethod>; 4] = [
    NameMapElement {
        value: AuthenticationMethod::SharedSecretSpake2Curve25519,
        name: "spake2_curve25519",
    },
    NameMapElement {
        value: AuthenticationMethod::PairedSpake2Curve25519,
        name: "pair_spake2_curve25519",
    },
    NameMapElement {
        value: AuthenticationMethod::CloudSessionAuthzSpake2Curve25519,
        name: "cloud_session_authz_spake2_curve25519",
    },
    NameMapElement {
        value: AuthenticationMethod::CorpSessionAuthzSpake2Curve25519,
        name: "corp_session_authz_spake2_curve25519",
    },
];

/// Parses a string that defines an authentication method. Returns
/// `AuthenticationMethod::Invalid` if the string is invalid.
pub fn parse_authentication_method_string(value: &str) -> AuthenticationMethod {
    name_to_value(&AUTHENTICATION_METHOD_STRINGS, value).unwrap_or(AuthenticationMethod::Invalid)
}

/// Returns the string representation of `method`.
pub fn authentication_method_to_string(method: AuthenticationMethod) -> String {
    value_to_name(&AUTHENTICATION_METHOD_STRINGS, method).to_string()
}
