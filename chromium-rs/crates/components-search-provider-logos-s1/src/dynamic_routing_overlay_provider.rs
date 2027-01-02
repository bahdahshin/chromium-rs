// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/proxy_config/dynamic_routing_overlay_provider.h`: the interface
//! of a provider of the dynamic routing overlay.

use std::rc::Weak;

use net_proxy_resolution_s1::proxy_config::DynamicRoutingConfig;

/// `proxy_config::DynamicRoutingOverlayProvider::Observer`.
pub trait DynamicRoutingOverlayObserver {
    fn on_dynamic_routing_overlay_changed(&self);
    fn on_dynamic_routing_overlay_provider_destroyed(&self);
}

/// `proxy_config::DynamicRoutingOverlayProvider`. The observers are held as
/// `Weak` references, as the C++ `CheckedObserver` pointers are.
pub trait DynamicRoutingOverlayProvider {
    fn add_dynamic_routing_overlay_observer(
        &mut self,
        observer: Weak<dyn DynamicRoutingOverlayObserver>,
    );
    fn remove_dynamic_routing_overlay_observer(
        &mut self,
        observer: &Weak<dyn DynamicRoutingOverlayObserver>,
    );
    fn get_dynamic_routing_config(&self) -> DynamicRoutingConfig;
}

/// `base::ScopedObservationTraits<DynamicRoutingOverlayProvider, Observer>`:
/// forwards to the provider's add and remove methods.
pub struct DynamicRoutingOverlayScopedObservationTraits;

impl DynamicRoutingOverlayScopedObservationTraits {
    /// `ScopedObservationTraits::AddObserver`.
    pub fn add_observer<P: DynamicRoutingOverlayProvider + ?Sized>(
        source: &mut P,
        observer: Weak<dyn DynamicRoutingOverlayObserver>,
    ) {
        source.add_dynamic_routing_overlay_observer(observer);
    }

    /// `ScopedObservationTraits::RemoveObserver`.
    pub fn remove_observer<P: DynamicRoutingOverlayProvider + ?Sized>(
        source: &mut P,
        observer: &Weak<dyn DynamicRoutingOverlayObserver>,
    ) {
        source.remove_dynamic_routing_overlay_observer(observer);
    }
}
