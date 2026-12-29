// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/default_credentials_mojom_traits.{h,cc}`:
//! the `EnumTraits` of `net::HttpAuthPreferences::DefaultCredentials`.

use chromium_mojom::services::network::public::mojom::default_credentials::DefaultCredentials as Wire;
use net_http_s7::http_auth_preferences::DefaultCredentials;

/// `EnumTraits::ToMojom`.
pub fn to_mojom(input: DefaultCredentials) -> Wire {
    match input {
        DefaultCredentials::Allow => Wire::ALLOW_DEFAULT_CREDENTIALS,
        DefaultCredentials::Disallow => Wire::DISALLOW_DEFAULT_CREDENTIALS,
    }
}

/// `EnumTraits::FromMojom`.
pub fn from_mojom(input: Wire) -> DefaultCredentials {
    match input {
        Wire::ALLOW_DEFAULT_CREDENTIALS => DefaultCredentials::Allow,
        Wire::DISALLOW_DEFAULT_CREDENTIALS => DefaultCredentials::Disallow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_default_credentials() {
        for value in [DefaultCredentials::Allow, DefaultCredentials::Disallow] {
            assert_eq!(from_mojom(to_mojom(value)), value);
        }
    }
}
