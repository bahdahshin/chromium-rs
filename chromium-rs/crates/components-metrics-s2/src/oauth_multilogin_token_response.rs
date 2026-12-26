// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/oauth_multilogin_token_response.{h,cc}`.

/// `signin::OAuthMultiloginTokenResponse`: the token of one account from a
/// multilogin token request. Move-only, as the C++ class is.
#[derive(Debug, PartialEq, Eq)]
pub struct OAuthMultiloginTokenResponse {
    oauth_token: String,
    token_binding_assertion: String,
}

impl OAuthMultiloginTokenResponse {
    /// Creates a response. Pass an empty `token_binding_assertion` when the
    /// token is not bound; [`Self::from_oauth_token`] does that.
    pub fn new(oauth_token: String, token_binding_assertion: String) -> Self {
        Self {
            oauth_token,
            token_binding_assertion,
        }
    }

    /// Creates a response for a token with no binding assertion, as the C++
    /// default argument does.
    pub fn from_oauth_token(oauth_token: String) -> Self {
        Self::new(oauth_token, String::new())
    }

    /// The access or refresh OAuth token.
    pub fn oauth_token(&self) -> &str {
        &self.oauth_token
    }

    /// An assertion that proves possession of the private key when
    /// `oauth_token` is bound. May be empty.
    pub fn token_binding_assertion(&self) -> &str {
        &self.token_binding_assertion
    }
}
