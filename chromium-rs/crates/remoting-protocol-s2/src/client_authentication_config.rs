// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/client_authentication_config.{h,cc}`.

use std::rc::Rc;

/// `SecretFetchedCallback`: called with the shared secret that was fetched.
pub type SecretFetchedCallback = Rc<dyn Fn(&str)>;

/// `FetchSecretCallback`: called with whether pairing is supported, and with the
/// callback that receives the secret.
pub type FetchSecretCallback = Rc<dyn Fn(bool, &SecretFetchedCallback)>;

/// The client's authentication settings. The C++ struct has default, copy and
/// destroy functions, which the derived traits give.
#[derive(Clone, Default)]
pub struct ClientAuthenticationConfig {
    /// Used for all authenticators.
    pub host_id: String,
    /// Used for pairing authenticators.
    pub pairing_client_id: String,
    /// Used for pairing authenticators.
    pub pairing_secret: String,
    /// Used for shared secret authenticators. `None` is the null callback.
    pub fetch_secret_callback: Option<FetchSecretCallback>,
}
