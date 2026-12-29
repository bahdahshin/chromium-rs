// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Information about an OAuth token. Ports `remoting/base/oauth_token_info.{h,cc}`.

/// `OAuthTokenInfo`: an access token and the email address it belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OAuthTokenInfo {
    access_token: String,
    user_email: String,
}

impl OAuthTokenInfo {
    /// A token without a user email.
    pub fn new(access_token: &str) -> Self {
        Self {
            access_token: access_token.to_string(),
            user_email: String::new(),
        }
    }

    /// A token with its user email.
    pub fn with_user_email(access_token: &str, user_email: &str) -> Self {
        Self {
            access_token: access_token.to_string(),
            user_email: user_email.to_string(),
        }
    }

    pub fn access_token(&self) -> &str {
        &self.access_token
    }

    pub fn user_email(&self) -> &str {
        &self.user_email
    }

    pub fn set_access_token(&mut self, access_token: &str) {
        self.access_token = access_token.to_string();
    }

    pub fn set_user_email(&mut self, user_email: &str) {
        self.user_email = user_email.to_string();
    }
}
