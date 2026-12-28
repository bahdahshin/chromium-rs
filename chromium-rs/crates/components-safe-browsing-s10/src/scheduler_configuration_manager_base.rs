// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/system/scheduler_configuration_manager_base.{h,cc}`.

use chromium_base::observers::ObserverList;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use std::rc::Rc;

/// `prefs::kSchedulerConfiguration` from `ash/constants/ash_pref_names.h`: the
/// name of the OS level task scheduler configuration to use.
pub const SCHEDULER_CONFIGURATION: &str = "chromeos.scheduler_configuration";

/// `SchedulerConfigurationManagerBase::Observer`.
pub trait SchedulerConfigurationManagerObserver {
    /// Called when the SetSchedulerConfiguration D-Bus call to debugd returns.
    /// `num_cores_disabled` is the number of cores that were disabled.
    fn on_configuration_set(&self, success: bool, num_cores_disabled: usize);
}

/// `SchedulerConfigurationManagerBase`.
///
/// The C++ `Create()` is not ported here. It returns the derived
/// `SchedulerConfigurationManager`, which is defined in
/// `chromeos/ash/components/scheduler_config/scheduler_configuration_manager.cc`
/// and belongs to another slice. The C++ `observer_list_` is the
/// `observers()` accessor, since an implementer keeps the list.
pub trait SchedulerConfigurationManagerBase {
    /// The list of observers, as the C++ protected `observer_list_`.
    fn observers(&self) -> &ObserverList<dyn SchedulerConfigurationManagerObserver>;

    /// The most recent reply from debugd for the SetSchedulerConfiguration
    /// D-Bus call: whether it succeeded and how many cores were disabled. `None`
    /// until a reply has been received.
    fn get_last_reply(&self) -> Option<(bool, usize)>;

    /// `AddObserver`. Adding an observer again has no effect.
    fn add_observer(&self, obs: &Rc<dyn SchedulerConfigurationManagerObserver>) {
        self.observers().add(obs);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, obs: &Rc<dyn SchedulerConfigurationManagerObserver>) {
        self.observers().remove(obs);
    }
}

/// `SchedulerConfigurationManagerBase::RegisterLocalStatePrefs`.
///
/// The default is the empty string, not the feature parameter: the feature API
/// starts after local state is loaded, so the parameter is not known yet.
pub fn register_local_state_prefs(registry: &PrefRegistrySimple) {
    registry.register_string_pref(SCHEDULER_CONFIGURATION, "", NO_REGISTRATION_FLAGS);
}
