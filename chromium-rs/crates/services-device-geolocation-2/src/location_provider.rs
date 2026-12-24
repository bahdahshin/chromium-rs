// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The interface that every location provider implements
//! (`services/device/public/cpp/geolocation/location_provider.h`).
//!
//! That header is outside this crate. The C++ update callback also receives
//! the provider that sent the update. Here the callback only receives the
//! result. A caller that needs to know the source wraps the callback for each
//! provider.

use std::rc::Rc;

use crate::types::{GeolocationDiagnostics, GeopositionResult};

/// Called with each new position or error from a provider.
pub type LocationProviderUpdateCallback = Rc<dyn Fn(GeopositionResult)>;

pub trait LocationProvider {
    /// Fills `diagnostics` with the internal state of this provider.
    fn fill_diagnostics(&self, diagnostics: &mut GeolocationDiagnostics);

    /// Sets the callback for new positions.
    fn set_update_callback(&mut self, callback: LocationProviderUpdateCallback);

    /// Starts the provider. It may be called again to change `high_accuracy`.
    ///
    /// The provider may start before permission is granted, so that it can
    /// warm up. No callback runs, and no network request is sent, until
    /// [`LocationProvider::on_permission_granted`] is called.
    fn start_provider(&mut self, high_accuracy: bool);

    /// Stops the provider from sending more requests.
    fn stop_provider(&mut self);

    /// The current best position, or `None` if none was received.
    fn get_position(&self) -> Option<GeopositionResult>;

    /// Called each time permission is granted to a page. This is either
    /// explicit user action or a persisted site permission.
    fn on_permission_granted(&mut self);

    /// Called when the system permission manager is shutting down.
    fn on_permission_manager_shutting_down(&mut self) {}
}
