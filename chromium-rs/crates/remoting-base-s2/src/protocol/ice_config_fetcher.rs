// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fetches the ICE configuration of the service. Ports
//! `remoting/protocol/ice_config_fetcher.h`.

/// Fetches the ICE configuration. `IceConfig` is the type of the configuration
/// that the service returns: `remoting::protocol::IceConfig` is in a header
/// that is not ported, so it is a type parameter here.
pub trait IceConfigFetcher<IceConfig> {
    /// Makes a service request and calls `callback` with the result. The result
    /// is `None` on error.
    fn get_ice_config(&mut self, callback: Box<dyn FnOnce(Option<IceConfig>)>);
}
