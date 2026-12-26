// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of the network stack that `SimpleURLLoader` uses and that no crate
//! here provides. The caller supplies them, once per thread, with
//! [`super::SimpleURLLoader::set_environment`].
//!
//! - The `mojo::SimpleWatcher`s that tell the loader when a body pipe or an
//!   upload pipe is ready. See [`crate::simple_watcher`].
//! - The conversion of a `network::ResourceRequest` into the mojom
//!   `URLRequest`, which the C++ mojom struct traits do. The Rust mojom has no
//!   such traits, so the loader cannot start a request without this.
//! - The response code of a `URLResponseHead`, which the C++ gets by parsing
//!   the headers with `net::HttpResponseHeaders`.
//!
//! When no environment is set, a request that needs one fails with
//! `ERR_FAILED`. The loader never completes a request as a success without it.

use std::rc::Rc;

use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use services_network_s6::resource_request::ResourceRequest;

use crate::simple_watcher::SimpleWatcherFactory;

/// Services that `SimpleURLLoader` needs from the caller.
pub trait SimpleUrlLoaderEnvironment {
    /// Creates the watchers of the body and upload pipes.
    fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory>;

    /// Converts a request into the mojom request that `CreateLoaderAndStart`
    /// takes. `None` means the request cannot be converted.
    fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest>;

    /// The HTTP status code of the response, or `None` when the response has no
    /// headers (the loader then assumes 200, as in C++).
    fn response_code(&self, head: &URLResponseHead) -> Option<i32>;
}
