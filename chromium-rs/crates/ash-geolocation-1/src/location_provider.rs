// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The location provider interface.
//!
//! Ports `location_provider.h` and `location_provider.cc`. The C++ class
//! holds the location fetcher. In Rust each provider holds an `Rc` to its
//! fetcher, and this trait gives the common method.

use chromium_base::time::TimeDelta;

use crate::geoposition::Geoposition;
use crate::location_fetcher::LocationFetcher;

/// Receives a location. The arguments are the position, whether there was a
/// server or network error (no response, or a 500 error code), and the time
/// that the request took.
///
/// The position is passed by reference, as the C++ passes a const reference.
pub type ResponseCallback = Box<dyn FnOnce(&Geoposition, bool, TimeDelta)>;

/// Resolves the device's geographical position.
pub trait LocationProvider {
    /// Resolves the position and delivers it through `callback`. The callback
    /// may run before this method returns (for example on a cache hit), or
    /// later.
    ///
    /// Parameters:
    /// - `timeout`: the longest time the network fetch may take. If it is
    ///   exceeded, the callback gets [`Status::Timeout`](crate::geoposition::Status::Timeout).
    /// - `use_wifi`: if true, the position is also based on Wi-Fi scan data.
    /// - `use_cell_towers`: if true, the position is also based on cell
    ///   tower scan data.
    /// - `callback`: receives the result.
    fn request_location(
        &self,
        timeout: TimeDelta,
        use_wifi: bool,
        use_cell_towers: bool,
        callback: ResponseCallback,
    );

    /// The fetcher that this provider uses, for the tests.
    fn location_fetcher_for_testing(&self) -> &LocationFetcher;
}
