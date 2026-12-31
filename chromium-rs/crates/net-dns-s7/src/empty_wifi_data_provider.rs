// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `services/device/geolocation/empty_wifi_data_provider.{h,cc}`:
//! a Wi-Fi data provider that gives no data. It is used on platforms without a
//! real implementation.

use services_device_geolocation_2::wifi_data::WifiData;
use services_device_geolocation_2::wifi_data_provider::WifiDataProviderBackend;

/// `device::EmptyWifiDataProvider`.
#[derive(Debug, Default, Clone, Copy)]
pub struct EmptyWifiDataProvider;

impl WifiDataProviderBackend for EmptyWifiDataProvider {
    /// `StartDataProvider` does nothing.
    fn start_data_provider(&mut self) {}

    /// `StopDataProvider` does nothing.
    fn stop_data_provider(&mut self) {}

    /// Empty data is never delayed.
    fn delayed_by_policy(&mut self) -> bool {
        false
    }

    /// This is all the data there is: nothing. `data` is left as it is.
    fn get_data(&mut self, _data: &mut WifiData) -> bool {
        true
    }

    /// `ForceRescan` does nothing.
    fn force_rescan(&mut self) {}
}

/// `WifiDataProviderHandle::DefaultFactoryFunction()`, for the platforms that
/// have no Wi-Fi data: an [`EmptyWifiDataProvider`].
pub fn default_factory_function() -> Box<dyn WifiDataProviderBackend> {
    Box::new(EmptyWifiDataProvider)
}
