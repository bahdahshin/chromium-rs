// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_configuration_observer.h` and `.cc`.
//!
//! The C++ base class `base::CheckedObserver` is not ported. Observer lists in
//! `chromium-base` hold observers weakly, so the base class is not needed.

use chromium_base::value::Dict;

/// Observes network configuration events: creation, changes and removal. The
/// default methods do nothing, as in C++.
pub trait NetworkConfigurationObserver {
    /// Called after a new network configuration is created successfully.
    fn on_configuration_created(&self, _service_path: &str, _guid: &str) {}

    /// Called whenever properties on a network configuration are modified.
    /// `set_properties` is `None` if no properties were given.
    fn on_configuration_modified(
        &self,
        _service_path: &str,
        _guid: &str,
        _set_properties: Option<&Dict>,
    ) {
    }

    /// Called before a delete is attempted.
    fn on_before_configuration_removed(&self, _service_path: &str, _guid: &str) {}

    /// Called whenever a network configuration is removed. `guid` is empty if
    /// the GUID was not known at the time of removal.
    fn on_configuration_removed(&self, _service_path: &str, _guid: &str) {}

    /// Called just before the object is destroyed, so that observers can stop
    /// observing safely.
    fn on_shutting_down(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Plain;

    impl NetworkConfigurationObserver for Plain {}

    #[test]
    fn default_methods_do_nothing() {
        let observer = Plain;
        observer.on_configuration_created("/service", "guid");
        observer.on_configuration_modified("/service", "guid", None);
        observer.on_before_configuration_removed("/service", "guid");
        observer.on_configuration_removed("/service", "");
        observer.on_shutting_down();
    }
}
