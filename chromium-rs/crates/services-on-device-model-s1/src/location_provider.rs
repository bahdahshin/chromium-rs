// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/public/cpp/geolocation/location_provider.h`.

use std::rc::Rc;

use chromium_mojom::services::device::public::mojom::geolocation_internals::GeolocationDiagnostics;
use chromium_mojom::services::device::public::mojom::geoposition::GeopositionResult;

/// `device::LocationProvider::LocationProviderUpdateCallback`. It gets the
/// provider that sends the update, and the position.
pub type LocationProviderUpdateCallback =
    Rc<dyn Fn(&dyn LocationProvider, Option<GeopositionResult>)>;

/// `device::LocationProvider`: a source of positions.
pub trait LocationProvider {
    /// Fills `diagnostics` with the internal state of this provider.
    fn fill_diagnostics(&self, diagnostics: &mut GeolocationDiagnostics);

    /// Sets the callback that runs when a new position is available.
    fn set_update_callback(&mut self, callback: LocationProviderUpdateCallback);

    /// Starts the provider. It may be called again to change `high_accuracy`.
    fn start_provider(&mut self, high_accuracy: bool);

    /// Stops the provider from sending more requests. Until
    /// `on_permission_granted` has been called, no update runs and no network
    /// request is made, although the provider may be started earlier.
    fn stop_provider(&mut self);

    /// The current best position estimate, or `None` if none has been received.
    fn get_position(&self) -> Option<&GeopositionResult>;

    /// Called each time permission is granted to a page for geolocation.
    fn on_permission_granted(&mut self);

    /// Called when the GeolocationSystemPermissionManager is shutting down.
    fn on_permission_manager_shutting_down(&mut self) {}
}
