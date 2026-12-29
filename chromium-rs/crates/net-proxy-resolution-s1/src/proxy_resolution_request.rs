// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_resolution_request.h`.

use net_base_s3::load_states::LoadState;

/// `net::ProxyResolutionRequest`: a proxy resolution that completes later.
/// Dropping it cancels the request.
pub trait ProxyResolutionRequest {
    /// `GetLoadState`.
    fn get_load_state(&self) -> LoadState;
}
