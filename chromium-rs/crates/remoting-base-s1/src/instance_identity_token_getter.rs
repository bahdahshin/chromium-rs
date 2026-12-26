// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interface for instance identity tokens. Ports
//! `remoting/base/instance_identity_token_getter.h`.

/// `InstanceIdentityTokenGetter::TokenCallback`. It gets the token, or an
/// empty string if the request fails.
pub type TokenCallback = Box<dyn FnOnce(&str)>;

/// Retrieves instance identity tokens for Compute Engine service requests.
pub trait InstanceIdentityTokenGetter {
    /// Calls `on_token` with an identity token, or with an empty string if the
    /// request fails. The token lasts at least 10 minutes and must not be cached.
    fn retrieve_token(&mut self, on_token: TokenCallback);
}
