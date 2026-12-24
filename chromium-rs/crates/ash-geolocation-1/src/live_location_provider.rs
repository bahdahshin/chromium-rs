// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The provider that always asks the service.
//!
//! Ports `live_location_provider.h` and `live_location_provider.cc`.

use std::rc::Rc;

use chromium_base::time::TimeDelta;

use crate::location_fetcher::LocationFetcher;
use crate::location_provider::{LocationProvider, ResponseCallback};

/// Passes every request straight to the location fetcher. Nothing is cached.
pub struct LiveLocationProvider {
    location_fetcher: Rc<LocationFetcher>,
}

impl LiveLocationProvider {
    pub fn new(location_fetcher: Rc<LocationFetcher>) -> Self {
        Self { location_fetcher }
    }
}

impl LocationProvider for LiveLocationProvider {
    fn request_location(
        &self,
        timeout: TimeDelta,
        use_wifi: bool,
        use_cell_towers: bool,
        callback: ResponseCallback,
    ) {
        self.location_fetcher
            .request_geolocation(timeout, use_wifi, use_cell_towers, callback);
    }

    fn location_fetcher_for_testing(&self) -> &LocationFetcher {
        &self.location_fetcher
    }
}
