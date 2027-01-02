// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/oauth_consumer.h` and `.cc`.

use google_apis_gaia_s2::oauth2_access_token_manager::ScopeSet;

/// `signin::OAuthConsumer`: the name and the scopes of a party that asks for an
/// OAuth2 access token. The C++ copy and move constructors are the derived
/// ones, so this type is `Clone`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthConsumer {
    name: String,
    scopes: ScopeSet,
}

impl OAuthConsumer {
    /// `OAuthConsumer(name, scopes)`.
    ///
    /// # Panics
    ///
    /// Panics if `name` is empty, as the C++ `CHECK(!name.empty())` does.
    pub fn new(name: &str, scopes: ScopeSet) -> Self {
        assert!(!name.is_empty());
        Self {
            name: name.to_string(),
            scopes,
        }
    }

    /// `GetName()`.
    pub fn get_name(&self) -> String {
        self.name.clone()
    }

    /// `GetScopes()`.
    pub fn get_scopes(&self) -> ScopeSet {
        self.scopes.clone()
    }
}
