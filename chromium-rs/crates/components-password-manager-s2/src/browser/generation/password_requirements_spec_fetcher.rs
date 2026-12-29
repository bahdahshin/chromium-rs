// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/generation/password_requirements_spec_fetcher.h`.
//!
//! The class is an interface. Its implementation is elsewhere, so this is a
//! trait that the caller implements.

use chromium_proto::components::autofill::core::browser::proto::password_requirements::PasswordRequirementsSpec;
use url_s2::gurl::GURL;

/// `PasswordRequirementsSpecFetcher::FetchCallback`: receives the spec, once.
pub type FetchCallback = Box<dyn FnOnce(&PasswordRequirementsSpec)>;

/// `PasswordRequirementsSpecFetcher`: fetches the password requirements of the
/// origin of a password form.
pub trait PasswordRequirementsSpecFetcher {
    /// `Fetch(origin, callback)`: fetches the configuration for `origin`.
    ///
    /// The callback must stay valid until it is called, but the fetcher may be
    /// destroyed before that. `Fetch` may be called several times at once, and
    /// the requests are batched when possible. If the network request fails or
    /// times out, the callback receives an empty spec.
    fn fetch(&mut self, origin: &GURL, callback: FetchCallback);
}
