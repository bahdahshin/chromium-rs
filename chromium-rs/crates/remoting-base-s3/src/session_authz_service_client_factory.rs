// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/session_authz_service_client_factory.h`.
//!
//! `base::RefCountedThreadSafe` is not ported: a factory is shared with
//! `Arc<dyn SessionAuthzServiceClientFactory>` by the caller.

use remoting_base_s1::authentication_method::AuthenticationMethod;

use crate::session_authz_service_client::SessionAuthzServiceClient;

/// Creates session authorization clients for one authentication method.
pub trait SessionAuthzServiceClientFactory {
    /// Creates a new client.
    fn create(&self) -> Box<dyn SessionAuthzServiceClient>;

    /// The authentication method that the clients use.
    fn method(&self) -> AuthenticationMethod;
}
