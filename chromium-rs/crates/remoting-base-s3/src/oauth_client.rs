// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/oauth_client.h`.
//!
//! `gaia::OAuthClientInfo` is not in the workspace, so the trait takes it as
//! the associated type `ClientInfo`. `base::OnceCallback` is `Box<dyn
//! FnOnce(...)>`.

/// Exchanges OAuth authorization codes for credentials.
pub trait OAuthClient {
    /// The C++ `gaia::OAuthClientInfo`.
    type ClientInfo;

    /// Called with `(user_email, refresh_token)` when the request is complete.
    /// Both are empty strings on error.
    type CompletionCallback: FnOnce(String, String);

    /// Redeems `auth_code` using `oauth_client_info` to obtain a refresh token
    /// and an access token. If `need_user_email` is true, the user's email is
    /// obtained from the userinfo endpoint too. `on_done` is called when the
    /// request is complete. A request received while another is being
    /// processed is queued and processed after the first one.
    fn get_credentials_from_auth_code(
        &mut self,
        oauth_client_info: &Self::ClientInfo,
        auth_code: &str,
        need_user_email: bool,
        on_done: Self::CompletionCallback,
    );
}
