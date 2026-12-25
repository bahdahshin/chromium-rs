// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_config_service.h` and
//! `proxy_config_service.cc`.
//!
//! The platform config services (Linux gsettings and the others) are in other
//! slices, so `CreateSystemProxyConfigService` is not ported. The direct
//! service and the ChromeOS unset service are ported.

use std::rc::Rc;

use crate::proxy_config_with_annotation::ProxyConfigWithAnnotation;

/// `ProxyConfigService::ConfigAvailability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigAvailability {
    /// The configuration is pending. Observers are notified later.
    Pending,
    /// The configuration is present and valid.
    Valid,
    /// No configuration is set.
    Unset,
}

/// `ProxyConfigService::Observer`. Implementors use interior mutability when
/// they need to change state.
pub trait ProxyConfigServiceObserver {
    /// `OnProxyConfigChanged`. `availability` is `Unset` or `Valid`, and
    /// `config` is only meaningful for `Valid`. Implementors must not pass
    /// `Pending`.
    fn on_proxy_config_changed(
        &self,
        config: &ProxyConfigWithAnnotation,
        availability: ConfigAvailability,
    );
}

/// `net::ProxyConfigService`: a source of the system proxy configuration.
pub trait ProxyConfigService {
    /// `AddObserver`: the observer is notified when the config changes.
    fn add_observer(&mut self, observer: Rc<dyn ProxyConfigServiceObserver>);

    /// `RemoveObserver`. Observers are matched by identity.
    fn remove_observer(&mut self, observer: &Rc<dyn ProxyConfigServiceObserver>);

    /// `GetLatestProxyConfig`. Returns `Valid` and writes `config` if there is
    /// a configuration. Returns `Pending` if it is not available yet.
    fn get_latest_proxy_config(
        &mut self,
        config: &mut ProxyConfigWithAnnotation,
    ) -> ConfigAvailability;

    /// `OnLazyPoll`: called periodically while there is activity. Polling
    /// implementations use it as a signal.
    fn on_lazy_poll(&mut self) {}

    /// `UsesPolling`: true if the implementation needs `on_lazy_poll`.
    fn uses_polling(&self) -> bool {
        false
    }
}

/// `ProxyConfigServiceDirect`: always a direct config.
#[derive(Debug, Default)]
pub struct ProxyConfigServiceDirect;

impl ProxyConfigService for ProxyConfigServiceDirect {
    fn add_observer(&mut self, _observer: Rc<dyn ProxyConfigServiceObserver>) {}

    fn remove_observer(&mut self, _observer: &Rc<dyn ProxyConfigServiceObserver>) {}

    fn get_latest_proxy_config(
        &mut self,
        config: &mut ProxyConfigWithAnnotation,
    ) -> ConfigAvailability {
        *config = ProxyConfigWithAnnotation::create_direct();
        ConfigAvailability::Valid
    }
}

/// `UnsetProxyConfigService`, the ChromeOS service for examples. It never has
/// a configuration.
#[derive(Debug, Default)]
pub struct UnsetProxyConfigService;

impl ProxyConfigService for UnsetProxyConfigService {
    fn add_observer(&mut self, _observer: Rc<dyn ProxyConfigServiceObserver>) {}

    fn remove_observer(&mut self, _observer: &Rc<dyn ProxyConfigServiceObserver>) {}

    fn get_latest_proxy_config(
        &mut self,
        _config: &mut ProxyConfigWithAnnotation,
    ) -> ConfigAvailability {
        ConfigAvailability::Unset
    }
}
