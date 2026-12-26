// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interface for OAuth token getters. Ports `remoting/base/oauth_token_getter.h`.

use std::rc::{Rc, Weak};

use crate::oauth_token_info::OAuthTokenInfo;

/// `OAuthTokenGetter::Status`: the result of a refresh attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenStatus {
    /// Success: the credentials are in the token info.
    Success,
    /// Network failure (the caller may retry).
    NetworkError,
    /// Authentication failure (permanent).
    AuthError,
}

/// `OAuthTokenGetter::TokenCallback`.
pub type TokenCallback = Box<dyn FnOnce(TokenStatus, &OAuthTokenInfo)>;

/// Caches OAuth access tokens and refreshes them as needed.
pub trait OAuthTokenGetter {
    /// Calls `on_access_token` with an access token, or with the failure status.
    fn call_with_token(&mut self, on_access_token: TokenCallback);

    /// Invalidates the cache, so that the next `call_with_token` gets a fresh
    /// access token.
    fn invalidate_cache(&mut self);

    /// Returns a weak pointer to the getter that `this` owns. It stops
    /// upgrading once the getter is dropped. Callable on the concrete type,
    /// since a trait object cannot return a `Weak` of itself.
    fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self>
    where
        Self: Sized,
    {
        Rc::downgrade(this)
    }
}
