// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Chooses and runs the location providers (`location_provider_manager.h`,
//! `location_provider_manager.cc`).
//!
//! The manager picks one provider by mode: network, platform, custom, or a
//! hybrid with a fallback to the network. The providers themselves are made
//! by a [`LocationProviderFactory`], which the caller supplies. The platform
//! providers are not in this crate.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::env::Env;
use crate::location_provider::{LocationProvider, LocationProviderUpdateCallback};
use crate::types::{
    validate_geoposition, GeolocationDiagnostics, GeopositionError, GeopositionErrorCode,
    GeopositionResult, LocationProviderManagerMode,
};

const HIST_MODE: &str = "Geolocation.LocationProviderManager.Mode";
const HIST_SOURCE: &str = "Geolocation.LocationProviderManager.Source";

/// `LocationProviderManagerSource`. The values are logged to UMA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Network = 0,
    Platform = 1,
    Custom = 2,
}

/// Makes the providers. Each one returns `None` when it cannot be made. A
/// network provider is made only when there is a URL loader, so a factory
/// with no loader returns `None` for it.
pub trait LocationProviderFactory {
    fn new_network_location_provider(&self, api_key: &str) -> Option<Box<dyn LocationProvider>>;
    fn new_system_location_provider(&self) -> Option<Box<dyn LocationProvider>>;
}

/// Returns a custom provider, or `None` if there is none. The custom provider
/// overrides the mode when it is available.
pub type CustomLocationProviderGetter = Rc<dyn Fn() -> Option<Box<dyn LocationProvider>>>;

/// A provider in the manager. It is shared so that a provider's callback can
/// reach it, as the C++ code does with raw pointers.
type ProviderCell = Rc<RefCell<Box<dyn LocationProvider>>>;

/// `LocationProviderManager`.
///
/// Callbacks run with no borrow of the manager held, so a callback may call
/// back into the manager. A provider may report a result from inside its own
/// `start_provider` or `on_permission_granted`. If that starts the fallback,
/// the platform provider is stopped as soon as its own call returns.
#[derive(Clone)]
pub struct LocationProviderManager {
    inner: Rc<RefCell<Inner>>,
}

struct Inner {
    env: Env,
    custom_location_provider_getter: Option<CustomLocationProviderGetter>,
    factory: Rc<dyn LocationProviderFactory>,
    api_key: String,
    /// Set by `start_provider`, and kept for the fallback provider.
    enable_high_accuracy: bool,
    is_permission_granted: bool,
    /// Whether the providers should be running.
    is_running: bool,
    location_update_callback: Option<LocationProviderUpdateCallback>,
    internals_updated: Rc<dyn Fn()>,
    /// The mode in use. The fallback can change it.
    provider_manager_mode: LocationProviderManagerMode,
    /// The mode from configuration. `stop_provider` goes back to it.
    configured_mode: LocationProviderManagerMode,
    /// Whether `stop_provider` goes back to the configured mode. The C++ code
    /// does this on macOS and Linux only.
    reset_mode_on_stop: bool,
    network_location_provider: Option<ProviderCell>,
    platform_location_provider: Option<ProviderCell>,
    custom_location_provider: Option<ProviderCell>,
    network_location_provider_result: Option<GeopositionResult>,
    platform_location_provider_result: Option<GeopositionResult>,
    custom_location_provider_result: Option<GeopositionResult>,
    /// A platform provider that the fallback replaced while one of its own
    /// calls was running. It is stopped when that call returns.
    provider_to_stop: Option<ProviderCell>,
}

impl LocationProviderManager {
    /// `mode` is the mode from configuration. The C++ code reads it from the
    /// feature flag, and on Android and iOS the default is the platform mode.
    /// The caller passes the value here.
    pub fn new(
        env: &Env,
        custom_location_provider_getter: Option<CustomLocationProviderGetter>,
        factory: Rc<dyn LocationProviderFactory>,
        api_key: &str,
        mode: LocationProviderManagerMode,
        internals_updated: Rc<dyn Fn()>,
        reset_mode_on_stop: bool,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                env: env.clone(),
                custom_location_provider_getter,
                factory,
                api_key: api_key.to_owned(),
                enable_high_accuracy: false,
                is_permission_granted: false,
                is_running: false,
                location_update_callback: None,
                internals_updated,
                provider_manager_mode: mode,
                configured_mode: mode,
                reset_mode_on_stop,
                network_location_provider: None,
                platform_location_provider: None,
                custom_location_provider: None,
                network_location_provider_result: None,
                platform_location_provider_result: None,
                custom_location_provider_result: None,
                provider_to_stop: None,
            })),
        }
    }

    /// Whether permission has been granted. For tests.
    pub fn has_permission_been_granted_for_test(&self) -> bool {
        self.inner.borrow().is_permission_granted
    }

    /// The current mode. For tests.
    pub fn provider_manager_mode_for_test(&self) -> LocationProviderManagerMode {
        self.inner.borrow().provider_manager_mode
    }

    /// Whether the network provider exists. For tests.
    pub fn has_network_location_provider_for_test(&self) -> bool {
        self.inner.borrow().network_location_provider.is_some()
    }

    /// Whether the platform provider exists. For tests.
    pub fn has_platform_location_provider_for_test(&self) -> bool {
        self.inner.borrow().platform_location_provider.is_some()
    }

    /// Calls `f` with the network provider, if there is one. For tests.
    pub fn with_network_location_provider_for_test<R>(
        &self,
        f: impl FnOnce(&mut dyn LocationProvider) -> R,
    ) -> Option<R> {
        let cell = self.inner.borrow().network_location_provider.clone()?;
        let mut provider = cell.borrow_mut();
        Some(f(provider.as_mut()))
    }

    /// `OnPermissionGranted`. Tells the providers that exist.
    fn on_permission_granted(&self) {
        let cells = {
            let mut inner = self.inner.borrow_mut();
            inner.is_permission_granted = true;
            [
                inner.network_location_provider.clone(),
                inner.platform_location_provider.clone(),
                inner.custom_location_provider.clone(),
            ]
        };
        for cell in cells.into_iter().flatten() {
            self.call_provider(&cell, |provider| provider.on_permission_granted());
        }
    }

    /// Runs `f` on a provider. If the provider was replaced during the call, it
    /// is stopped afterwards.
    fn call_provider(&self, cell: &ProviderCell, f: impl FnOnce(&mut dyn LocationProvider)) {
        f(cell.borrow_mut().as_mut());
        let stop = self
            .inner
            .borrow_mut()
            .provider_to_stop
            .take_if(|provider| Rc::ptr_eq(provider, cell));
        if let Some(provider) = stop {
            provider.borrow_mut().stop_provider();
        }
    }

    /// `StartProvider`. Reports an error if no provider can be made.
    fn start_provider(&self, enable_high_accuracy: bool) {
        // Make sure that a provider is created before starting.
        if !self.initialize_provider() {
            // No location provider is available, so report "position unavailable".
            let callback = self.inner.borrow().location_update_callback.clone();
            if let Some(callback) = callback {
                callback(GeopositionResult::Error(GeopositionError {
                    error_code: GeopositionErrorCode::PositionUnavailable,
                    error_message: String::new(),
                    error_technical: String::new(),
                }));
            }
            return;
        }
        let cell = {
            let mut inner = self.inner.borrow_mut();
            inner.enable_high_accuracy = enable_high_accuracy;
            inner.is_running = true;
            match inner.provider_manager_mode {
                LocationProviderManagerMode::CustomOnly => inner.custom_location_provider.clone(),
                LocationProviderManagerMode::NetworkOnly
                | LocationProviderManagerMode::HybridFallbackNetwork => {
                    inner.network_location_provider.clone()
                }
                LocationProviderManagerMode::PlatformOnly
                | LocationProviderManagerMode::HybridPlatform
                | LocationProviderManagerMode::HybridPlatform2 => {
                    inner.platform_location_provider.clone()
                }
            }
        };
        if let Some(cell) = cell {
            self.call_provider(&cell, |provider| {
                provider.start_provider(enable_high_accuracy);
            });
        }
    }

    /// `StopProvider`. The providers are dropped, and the result of each one
    /// is forgotten. The mode goes back to the configured one.
    fn stop_provider(&self) {
        let (network, platform, custom) = {
            let mut inner = self.inner.borrow_mut();
            inner.network_location_provider_result = None;
            inner.platform_location_provider_result = None;
            inner.custom_location_provider_result = None;
            let providers = (
                inner.network_location_provider.take(),
                inner.platform_location_provider.take(),
                inner.custom_location_provider.take(),
            );
            inner.is_running = false;
            if inner.reset_mode_on_stop {
                inner.provider_manager_mode = inner.configured_mode;
            }
            providers
        };
        // Dropped outside the borrow, since a provider may drop state that
        // calls back into the manager.
        drop((network, platform, custom));
    }

    /// `InitializeProvider`. Returns whether a provider exists after the call.
    fn initialize_provider(&self) -> bool {
        // A provider that already exists means nothing needs to be done.
        {
            let inner = self.inner.borrow();
            if inner.network_location_provider.is_some()
                || inner.platform_location_provider.is_some()
                || inner.custom_location_provider.is_some()
            {
                return true;
            }
        }
        // A custom provider overrides the mode, and then only it is used.
        let getter = self.inner.borrow().custom_location_provider_getter.clone();
        if let Some(getter) = getter {
            if let Some(custom) = getter() {
                let mut inner = self.inner.borrow_mut();
                inner.custom_location_provider = Some(Rc::new(RefCell::new(custom)));
                inner.provider_manager_mode = LocationProviderManagerMode::CustomOnly;
            }
        }
        let mode = self.inner.borrow().provider_manager_mode;
        match mode {
            LocationProviderManagerMode::CustomOnly => {
                let cell = self.inner.borrow().custom_location_provider.clone();
                match cell {
                    Some(cell) => {
                        self.register_provider(&cell, Source::Custom);
                        true
                    }
                    None => false,
                }
            }
            LocationProviderManagerMode::NetworkOnly
            | LocationProviderManagerMode::HybridFallbackNetwork => {
                let Some(provider) = self.make_network_provider() else {
                    return false;
                };
                let cell = Rc::new(RefCell::new(provider));
                self.inner.borrow_mut().network_location_provider = Some(cell.clone());
                self.register_provider(&cell, Source::Network);
                true
            }
            LocationProviderManagerMode::PlatformOnly
            | LocationProviderManagerMode::HybridPlatform
            | LocationProviderManagerMode::HybridPlatform2 => {
                let factory = self.inner.borrow().factory.clone();
                let Some(provider) = factory.new_system_location_provider() else {
                    return false;
                };
                let cell = Rc::new(RefCell::new(provider));
                self.inner.borrow_mut().platform_location_provider = Some(cell.clone());
                self.register_provider(&cell, Source::Platform);
                true
            }
        }
    }

    fn make_network_provider(&self) -> Option<Box<dyn LocationProvider>> {
        let (factory, api_key) = {
            let inner = self.inner.borrow();
            (inner.factory.clone(), inner.api_key.clone())
        };
        factory.new_network_location_provider(&api_key)
    }

    /// `RegisterProvider`. Sets the callback that reports to this manager. If
    /// permission is already granted, tells the provider.
    fn register_provider(&self, cell: &ProviderCell, source: Source) {
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        let callback: LocationProviderUpdateCallback = Rc::new(move |result| {
            if let Some(inner) = weak.upgrade() {
                on_location_update(&inner, source, result);
            }
        });
        let granted = {
            let mut provider = cell.borrow_mut();
            provider.set_update_callback(callback);
            self.inner.borrow().is_permission_granted
        };
        if granted {
            self.call_provider(cell, |provider| provider.on_permission_granted());
        }
    }
}

/// `OnLocationUpdate`. A platform error may start the fallback to the network.
fn on_location_update(inner: &Rc<RefCell<Inner>>, source: Source, new_result: GeopositionResult) {
    debug_assert!(
        new_result.error().is_some() || new_result.position().is_some_and(validate_geoposition)
    );
    let mut fallback = false;
    let callback = {
        let mut state = inner.borrow_mut();
        match state.provider_manager_mode {
            LocationProviderManagerMode::HybridPlatform
            | LocationProviderManagerMode::HybridPlatform2 => {
                state.platform_location_provider_result = Some(new_result.clone());
                if let Some(error) = new_result.error() {
                    // Start the fallback to the network provider if:
                    // 1. The mode is HybridPlatform2, except for a permission
                    //    denial.
                    // 2. The mode is HybridPlatform, and the error is
                    //    WifiDisabled.
                    fallback = (state.provider_manager_mode
                        == LocationProviderManagerMode::HybridPlatform2
                        && error.error_code != GeopositionErrorCode::PermissionDenied)
                        || (state.provider_manager_mode
                            == LocationProviderManagerMode::HybridPlatform
                            && error.error_code == GeopositionErrorCode::WifiDisabled);
                }
            }
            LocationProviderManagerMode::PlatformOnly => {
                state.platform_location_provider_result = Some(new_result.clone());
            }
            LocationProviderManagerMode::NetworkOnly
            | LocationProviderManagerMode::HybridFallbackNetwork => {
                state.network_location_provider_result = Some(new_result.clone());
            }
            LocationProviderManagerMode::CustomOnly => {
                state.custom_location_provider_result = Some(new_result.clone());
            }
        }
        state.location_update_callback.clone()
    };
    if fallback {
        start_network_fallback(inner);
        // Wait for the network provider to give an update, so skip this one.
        return;
    }
    if new_result.is_position() {
        let (histograms, mode) = {
            let state = inner.borrow();
            (state.env.histograms.clone(), state.provider_manager_mode)
        };
        histograms.record(HIST_MODE, mode as i64);
        histograms.record(HIST_SOURCE, source as i64);
    }
    if let Some(callback) = callback {
        callback(new_result);
    }
}

/// Stops the platform provider and starts the network one, in
/// `HybridFallbackNetwork` mode.
fn start_network_fallback(inner: &Rc<RefCell<Inner>>) {
    let (platform, factory, api_key, high_accuracy, internals) = {
        let mut state = inner.borrow_mut();
        state.provider_manager_mode = LocationProviderManagerMode::HybridFallbackNetwork;
        (
            state.platform_location_provider.take(),
            state.factory.clone(),
            state.api_key.clone(),
            state.enable_high_accuracy,
            state.internals_updated.clone(),
        )
    };
    if let Some(platform) = platform {
        let stopped = match platform.try_borrow_mut() {
            Ok(mut provider) => {
                provider.stop_provider();
                true
            }
            // The error came from inside one of the provider's own calls.
            Err(_) => false,
        };
        if !stopped {
            inner.borrow_mut().provider_to_stop = Some(platform);
        }
    }
    let manager = LocationProviderManager {
        inner: inner.clone(),
    };
    let Some(network) = factory.new_network_location_provider(&api_key) else {
        // The C++ code expects the factory to succeed here. Without a network
        // provider, no fallback happens.
        internals();
        return;
    };
    let cell = Rc::new(RefCell::new(network));
    inner.borrow_mut().network_location_provider = Some(cell.clone());
    manager.register_provider(&cell, Source::Network);
    manager.call_provider(&cell, |provider| provider.start_provider(high_accuracy));
    // Tell the diagnostics that the mode has changed.
    internals();
}

impl LocationProvider for LocationProviderManager {
    fn fill_diagnostics(&self, diagnostics: &mut GeolocationDiagnostics) {
        let (is_running, mode, cell) = {
            let inner = self.inner.borrow();
            let cell = match inner.provider_manager_mode {
                LocationProviderManagerMode::HybridPlatform
                | LocationProviderManagerMode::HybridPlatform2
                | LocationProviderManagerMode::PlatformOnly => {
                    inner.platform_location_provider.clone()
                }
                LocationProviderManagerMode::NetworkOnly
                | LocationProviderManagerMode::HybridFallbackNetwork => {
                    inner.network_location_provider.clone()
                }
                LocationProviderManagerMode::CustomOnly => inner.custom_location_provider.clone(),
            };
            (inner.is_running, inner.provider_manager_mode, cell)
        };
        if !is_running {
            diagnostics.provider_state = crate::types::ProviderState::Stopped;
            return;
        }
        diagnostics.location_provider_manager_mode = Some(mode);
        // The C++ code returns from every branch of the switch, so the position
        // cache and WifiPollingPolicy diagnostics below it are not filled.
        // A provider that is inside one of its own calls cannot be asked.
        if let Some(cell) = cell {
            if let Ok(provider) = cell.try_borrow() {
                provider.fill_diagnostics(diagnostics);
            }
        }
    }

    fn set_update_callback(&mut self, callback: LocationProviderUpdateCallback) {
        self.inner.borrow_mut().location_update_callback = Some(callback);
    }

    fn start_provider(&mut self, enable_high_accuracy: bool) {
        LocationProviderManager::start_provider(self, enable_high_accuracy);
    }

    fn stop_provider(&mut self) {
        LocationProviderManager::stop_provider(self);
    }

    fn get_position(&self) -> Option<GeopositionResult> {
        let inner = self.inner.borrow();
        match inner.provider_manager_mode {
            LocationProviderManagerMode::HybridPlatform
            | LocationProviderManagerMode::HybridPlatform2
            | LocationProviderManagerMode::PlatformOnly => {
                inner.platform_location_provider_result.clone()
            }
            LocationProviderManagerMode::NetworkOnly
            | LocationProviderManagerMode::HybridFallbackNetwork => {
                inner.network_location_provider_result.clone()
            }
            LocationProviderManagerMode::CustomOnly => {
                inner.custom_location_provider_result.clone()
            }
        }
    }

    fn on_permission_granted(&mut self) {
        LocationProviderManager::on_permission_granted(self);
    }

    /// The C++ code clears the system permission manager here. That manager is
    /// not in this crate, so nothing is done.
    fn on_permission_manager_shutting_down(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Geoposition, ProviderState};
    use chromium_base::time::Clock;
    use std::cell::Cell;

    /// A provider whose state the test controls. Clones share the state, so
    /// the test can answer the manager through its own handle.
    #[derive(Clone, Default)]
    struct FakeLocationProvider {
        state: Rc<RefCell<FakeState>>,
    }

    #[derive(Default)]
    struct FakeState {
        provider_state: ProviderState,
        permission_granted: bool,
        result: Option<GeopositionResult>,
        callback: Option<LocationProviderUpdateCallback>,
        /// Reported from inside `start_provider`.
        error_on_start: Option<GeopositionErrorCode>,
        /// Reported from inside `on_permission_granted`.
        error_on_permission: Option<GeopositionErrorCode>,
    }

    impl FakeLocationProvider {
        /// `HandlePositionChanged`. The callback runs with no borrow held.
        fn handle_position_changed(&self, result: GeopositionResult) {
            let callback = {
                let mut state = self.state.borrow_mut();
                state.result = Some(result.clone());
                state.callback.clone()
            };
            if let Some(callback) = callback {
                callback(result);
            }
        }

        fn provider_state(&self) -> ProviderState {
            self.state.borrow().provider_state
        }

        fn is_permission_granted(&self) -> bool {
            self.state.borrow().permission_granted
        }
    }

    impl LocationProvider for FakeLocationProvider {
        fn fill_diagnostics(&self, diagnostics: &mut GeolocationDiagnostics) {
            diagnostics.provider_state = self.state.borrow().provider_state;
        }
        fn set_update_callback(&mut self, callback: LocationProviderUpdateCallback) {
            self.state.borrow_mut().callback = Some(callback);
        }
        fn start_provider(&mut self, high_accuracy: bool) {
            self.state.borrow_mut().provider_state = if high_accuracy {
                ProviderState::HighAccuracy
            } else {
                ProviderState::LowAccuracy
            };
            let error = self.state.borrow().error_on_start;
            if let Some(code) = error {
                self.handle_position_changed(error_result(code));
            }
        }
        fn stop_provider(&mut self) {
            self.state.borrow_mut().provider_state = ProviderState::Stopped;
        }
        fn get_position(&self) -> Option<GeopositionResult> {
            self.state.borrow().result.clone()
        }
        fn on_permission_granted(&mut self) {
            self.state.borrow_mut().permission_granted = true;
            let error = self.state.borrow().error_on_permission;
            if let Some(code) = error {
                self.handle_position_changed(error_result(code));
            }
        }
    }

    /// Makes fake providers, and keeps a handle to each one made.
    #[derive(Default)]
    struct FakeFactory {
        network: RefCell<Option<FakeLocationProvider>>,
        platform: RefCell<Option<FakeLocationProvider>>,
        has_url_loader: bool,
        platform_error_on_start: Cell<Option<GeopositionErrorCode>>,
        platform_error_on_permission: Cell<Option<GeopositionErrorCode>>,
    }

    impl LocationProviderFactory for FakeFactory {
        fn new_network_location_provider(
            &self,
            _api_key: &str,
        ) -> Option<Box<dyn LocationProvider>> {
            if !self.has_url_loader {
                return None;
            }
            let provider = FakeLocationProvider::default();
            *self.network.borrow_mut() = Some(provider.clone());
            Some(Box::new(provider))
        }
        fn new_system_location_provider(&self) -> Option<Box<dyn LocationProvider>> {
            let provider = FakeLocationProvider::default();
            provider.state.borrow_mut().error_on_start = self.platform_error_on_start.get();
            provider.state.borrow_mut().error_on_permission =
                self.platform_error_on_permission.get();
            *self.platform.borrow_mut() = Some(provider.clone());
            Some(Box::new(provider))
        }
    }

    struct Setup {
        env: Env,
        factory: Rc<FakeFactory>,
        manager: LocationProviderManager,
        last_result: Rc<RefCell<Option<GeopositionResult>>>,
    }

    fn setup(
        custom: Option<CustomLocationProviderGetter>,
        has_url_loader: bool,
        mode: LocationProviderManagerMode,
    ) -> Setup {
        let env = Env::default();
        let factory = Rc::new(FakeFactory {
            has_url_loader,
            ..FakeFactory::default()
        });
        let manager = LocationProviderManager::new(
            &env,
            custom,
            factory.clone(),
            "",
            mode,
            Rc::new(|| {}),
            true,
        );
        let mut manager = manager;
        let last_result: Rc<RefCell<Option<GeopositionResult>>> = Rc::new(RefCell::new(None));
        let sink = last_result.clone();
        manager.set_update_callback(Rc::new(move |result| {
            *sink.borrow_mut() = Some(result);
        }));
        Setup {
            env,
            factory,
            manager,
            last_result,
        }
    }

    fn no_custom() -> Option<CustomLocationProviderGetter> {
        Some(Rc::new(|| None))
    }

    fn reference_position_result(
        latitude: f64,
        longitude: f64,
        accuracy: f64,
        setup: &Setup,
    ) -> GeopositionResult {
        GeopositionResult::Position(Geoposition {
            latitude,
            longitude,
            accuracy,
            timestamp: setup.env.tasks.now(),
            ..Geoposition::default()
        })
    }

    fn error_result(code: GeopositionErrorCode) -> GeopositionResult {
        GeopositionResult::Error(GeopositionError {
            error_code: code,
            error_message: String::new(),
            error_technical: String::new(),
        })
    }

    fn state_of(manager: &LocationProviderManager) -> ProviderState {
        let mut diagnostics = GeolocationDiagnostics::default();
        manager.fill_diagnostics(&mut diagnostics);
        diagnostics.provider_state
    }

    fn check_last_position(setup: &Setup, latitude: f64, longitude: f64, accuracy: f64) {
        match setup.last_result.borrow().as_ref() {
            Some(GeopositionResult::Position(position)) => {
                assert_eq!(latitude, position.latitude);
                assert_eq!(longitude, position.longitude);
                assert_eq!(accuracy, position.accuracy);
            }
            other => panic!("expected a position, got {other:?}"),
        }
    }

    #[test]
    fn create_destroy() {
        let setup = setup(no_custom(), false, LocationProviderManagerMode::NetworkOnly);
        assert_eq!(ProviderState::Stopped, state_of(&setup.manager));
        drop(setup);
    }

    #[test]
    fn on_permission_granted() {
        let setup = setup(no_custom(), false, LocationProviderManagerMode::NetworkOnly);
        assert!(!setup.manager.has_permission_been_granted_for_test());
        setup.manager.on_permission_granted();
        assert!(setup.manager.has_permission_been_granted_for_test());
        // No provider has been made yet.
        assert!(!setup.manager.has_network_location_provider_for_test());
        assert!(!setup.manager.has_platform_location_provider_for_test());
    }

    #[test]
    fn network_only() {
        let setup = setup(no_custom(), true, LocationProviderManagerMode::NetworkOnly);
        setup.manager.start_provider(false);
        assert!(setup.manager.has_network_location_provider_for_test());
        assert!(!setup.manager.has_platform_location_provider_for_test());
        let network = setup.factory.network.borrow().clone().unwrap_or_default();
        assert_eq!(ProviderState::LowAccuracy, network.provider_state());
        assert!(setup.last_result.borrow().is_none());
        // A valid position reaches the listener.
        network.handle_position_changed(reference_position_result(51.0, -0.1, 400.0, &setup));
        check_last_position(&setup, 51.0, -0.1, 400.0);
        assert!(!network.is_permission_granted());
        assert!(!setup.manager.has_permission_been_granted_for_test());
        setup.manager.on_permission_granted();
        assert!(setup.manager.has_permission_been_granted_for_test());
        assert!(network.is_permission_granted());
        // In NetworkOnly mode an error is reported directly.
        network.handle_position_changed(error_result(GeopositionErrorCode::PositionUnavailable));
        assert!(matches!(
            setup.last_result.borrow().as_ref(),
            Some(GeopositionResult::Error(_))
        ));
        assert!(matches!(
            setup.manager.get_position(),
            Some(GeopositionResult::Error(_))
        ));
    }

    #[test]
    fn custom_system_provider_only() {
        let custom_handle: Rc<RefCell<Option<FakeLocationProvider>>> = Rc::new(RefCell::new(None));
        let slot = custom_handle.clone();
        let getter: CustomLocationProviderGetter = Rc::new(move || {
            let provider = FakeLocationProvider::default();
            *slot.borrow_mut() = Some(provider.clone());
            Some(Box::new(provider))
        });
        let setup = setup(
            Some(getter),
            false,
            LocationProviderManagerMode::NetworkOnly,
        );
        setup.manager.start_provider(false);
        assert!(!setup.manager.has_network_location_provider_for_test());
        assert!(!setup.manager.has_platform_location_provider_for_test());
        let custom = custom_handle.borrow().clone().unwrap_or_default();
        assert_eq!(ProviderState::LowAccuracy, custom.provider_state());
        assert!(setup.last_result.borrow().is_none());
        custom.handle_position_changed(reference_position_result(51.0, -0.1, 400.0, &setup));
        check_last_position(&setup, 51.0, -0.1, 400.0);
        assert!(!custom.is_permission_granted());
        setup.manager.on_permission_granted();
        assert!(custom.is_permission_granted());
    }

    #[test]
    fn set_observer_options() {
        let setup = setup(no_custom(), true, LocationProviderManagerMode::NetworkOnly);
        setup.manager.start_provider(false);
        assert!(setup.manager.has_network_location_provider_for_test());
        assert!(!setup.manager.has_platform_location_provider_for_test());
        let network = setup.factory.network.borrow().clone().unwrap_or_default();
        assert_eq!(ProviderState::LowAccuracy, state_of(&setup.manager));
        network.handle_position_changed(reference_position_result(51.0, -0.1, 400.0, &setup));
        assert_eq!(ProviderState::LowAccuracy, state_of(&setup.manager));
        setup.manager.start_provider(true);
        assert_eq!(ProviderState::HighAccuracy, state_of(&setup.manager));
    }

    #[test]
    fn hybrid_platform_fallback() {
        let setup = setup(
            no_custom(),
            true,
            LocationProviderManagerMode::HybridPlatform,
        );
        setup.manager.start_provider(false);
        assert!(!setup.manager.has_network_location_provider_for_test());
        assert!(setup.manager.has_platform_location_provider_for_test());
        let platform = setup.factory.platform.borrow().clone().unwrap_or_default();
        assert_eq!(ProviderState::LowAccuracy, platform.provider_state());
        assert!(setup.last_result.borrow().is_none());
        // PositionUnavailable does not start the fallback.
        platform.handle_position_changed(error_result(GeopositionErrorCode::PositionUnavailable));
        assert_eq!(
            LocationProviderManagerMode::HybridPlatform,
            setup.manager.provider_manager_mode_for_test()
        );
        assert!(matches!(
            setup.last_result.borrow().as_ref(),
            Some(GeopositionResult::Error(_))
        ));
        assert!(setup.manager.has_platform_location_provider_for_test());
        assert!(!setup.manager.has_network_location_provider_for_test());
        assert_eq!(ProviderState::LowAccuracy, platform.provider_state());
        *setup.last_result.borrow_mut() = None;
        // WifiDisabled starts the fallback.
        platform.handle_position_changed(error_result(GeopositionErrorCode::WifiDisabled));
        assert_eq!(
            LocationProviderManagerMode::HybridFallbackNetwork,
            setup.manager.provider_manager_mode_for_test()
        );
        assert!(setup.last_result.borrow().is_none());
        assert!(!setup.manager.has_platform_location_provider_for_test());
        assert!(setup.manager.has_network_location_provider_for_test());
        let network = setup.factory.network.borrow().clone().unwrap_or_default();
        assert_eq!(ProviderState::LowAccuracy, network.provider_state());
        // Stopping resets the mode.
        setup.manager.stop_provider();
        assert_eq!(
            LocationProviderManagerMode::HybridPlatform,
            setup.manager.provider_manager_mode_for_test()
        );
    }

    #[test]
    fn hybrid_platform2_fallback() {
        let setup = setup(
            no_custom(),
            true,
            LocationProviderManagerMode::HybridPlatform2,
        );
        setup.manager.start_provider(false);
        assert!(!setup.manager.has_network_location_provider_for_test());
        assert!(setup.manager.has_platform_location_provider_for_test());
        let platform = setup.factory.platform.borrow().clone().unwrap_or_default();
        assert_eq!(ProviderState::LowAccuracy, platform.provider_state());
        // PermissionDenied does not start the fallback.
        platform.handle_position_changed(error_result(GeopositionErrorCode::PermissionDenied));
        assert_eq!(
            LocationProviderManagerMode::HybridPlatform2,
            setup.manager.provider_manager_mode_for_test()
        );
        assert!(matches!(
            setup.last_result.borrow().as_ref(),
            Some(GeopositionResult::Error(error))
                if error.error_code == GeopositionErrorCode::PermissionDenied
        ));
        assert!(setup.manager.has_platform_location_provider_for_test());
        assert!(!setup.manager.has_network_location_provider_for_test());
        *setup.last_result.borrow_mut() = None;
        // PositionUnavailable starts the fallback.
        platform.handle_position_changed(error_result(GeopositionErrorCode::PositionUnavailable));
        assert_eq!(
            LocationProviderManagerMode::HybridFallbackNetwork,
            setup.manager.provider_manager_mode_for_test()
        );
        assert!(setup.last_result.borrow().is_none());
        assert!(!setup.manager.has_platform_location_provider_for_test());
        assert!(setup.manager.has_network_location_provider_for_test());
        let network = setup.factory.network.borrow().clone().unwrap_or_default();
        assert_eq!(ProviderState::LowAccuracy, network.provider_state());
        setup.manager.stop_provider();
        assert_eq!(
            LocationProviderManagerMode::HybridPlatform2,
            setup.manager.provider_manager_mode_for_test()
        );
    }

    /// Not a C++ test. The platform provider reports an error from inside
    /// `start_provider`, then from inside `on_permission_granted`.
    #[test]
    fn fallback_from_inside_a_provider_call() {
        for on_start in [true, false] {
            let mut setup = setup(
                no_custom(),
                true,
                LocationProviderManagerMode::HybridPlatform2,
            );
            let error = Some(GeopositionErrorCode::PositionUnavailable);
            if on_start {
                setup.factory.platform_error_on_start.set(error);
            } else {
                setup.factory.platform_error_on_permission.set(error);
            }
            LocationProvider::start_provider(&mut setup.manager, true);
            LocationProvider::on_permission_granted(&mut setup.manager);

            assert_eq!(
                setup.manager.provider_manager_mode_for_test(),
                LocationProviderManagerMode::HybridFallbackNetwork
            );
            assert!(!setup.manager.has_platform_location_provider_for_test());
            let platform = setup.factory.platform.borrow().clone().unwrap();
            assert_eq!(platform.provider_state(), ProviderState::Stopped);
            let network = setup.factory.network.borrow().clone().unwrap();
            assert_eq!(network.provider_state(), ProviderState::HighAccuracy);
            assert!(network.is_permission_granted());
            assert!(setup.last_result.borrow().is_none());
        }
    }
}
