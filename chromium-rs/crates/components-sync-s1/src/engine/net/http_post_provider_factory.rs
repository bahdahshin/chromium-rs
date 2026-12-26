// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/net/http_post_provider_factory.h`.

use std::rc::Rc;

/// Makes HTTP post providers for the sync engine.
///
/// `HttpPostProvider` is not ported by any crate of the tree, so it is an
/// associated type here.
pub trait HttpPostProviderFactory {
    /// `HttpPostProvider`.
    type HttpPostProvider;

    /// `Create`: a new provider, owned by the caller.
    fn create(&self) -> Rc<Self::HttpPostProvider>;
}

/// `CreateHttpPostProviderFactory`: makes a factory from the user agent and the
/// pending URL loader factory. `U` is the pending loader factory, which no crate
/// of the tree ports here, and `P` is the provider.
pub type CreateHttpPostProviderFactory<P, U> =
    Rc<dyn Fn(&str, Box<U>) -> Box<dyn HttpPostProviderFactory<HttpPostProvider = P>>>;
