// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_credentials_fetcher.h`.
//!
//! The class is an interface, so this is a trait that the caller implements.

use super::super::actor_login_types::Credential;

/// `ActorLoginCredentialsFetcher::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The credentials were fetched.
    Success,
    /// Password statuses: filling is not allowed.
    FillingNotAllowed,
}

/// `ActorLoginCredentialsFetcher::FetchResultCallback`: receives the
/// credentials and the status, once.
pub type FetchResultCallback = Box<dyn FnOnce(Vec<Credential>, Status)>;

/// `ActorLoginCredentialsFetcher`: fetches the credentials for a login.
pub trait ActorLoginCredentialsFetcher {
    /// `Fetch(callback)`: fetches the credentials asynchronously.
    fn fetch(&mut self, callback: FetchResultCallback);
}
