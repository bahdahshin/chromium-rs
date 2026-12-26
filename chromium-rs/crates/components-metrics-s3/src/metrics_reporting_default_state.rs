// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/metrics_reporting_default_state.{h,cc}`: the default
//! state of the metrics checkbox on first run.

use components_metrics_s1::metrics_pref_names::prefs::METRICS_DEFAULT_OPT_IN;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

/// Metrics reporting default state. This relates to the state of the enable
/// checkbox shown on first-run. The values are stored in a pref, and must not
/// be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum EnableMetricsDefault {
    /// We only record the value during first-run. The default of existing
    /// installs is considered unknown.
    DefaultUnknown = 0,
    /// The first-run checkbox was unchecked by default.
    OptIn = 1,
    /// The first-run checkbox was checked by default.
    OptOut = 2,
}

impl EnableMetricsDefault {
    /// Converts a stored value. Values that are not one of the three known
    /// states are read as [`EnableMetricsDefault::DefaultUnknown`]. The C++
    /// casts the integer, which gives an enum value that no name covers.
    fn from_stored(value: i32) -> Self {
        match value {
            1 => Self::OptIn,
            2 => Self::OptOut,
            _ => Self::DefaultUnknown,
        }
    }
}

/// Register prefs relating to metrics reporting state. Currently only registers
/// a pref for metrics reporting default opt-in state.
pub fn register_metrics_reporting_state_prefs(registry: &PrefRegistrySimple) {
    registry.register_integer_pref(
        METRICS_DEFAULT_OPT_IN,
        EnableMetricsDefault::DefaultUnknown as i32,
        NO_REGISTRATION_FLAGS,
    );
}

/// Sets whether metrics reporting was opt-in or not. If it was opt-in, then the
/// enable checkbox on first-run was default unchecked. If it was opt-out, then
/// the checkbox was default checked. This should only be set once, and only
/// during first-run.
pub fn record_metrics_reporting_default_state(
    local_state: &PrefService,
    default_state: EnableMetricsDefault,
) {
    debug_assert_eq!(
        get_metrics_reporting_default_state(local_state),
        EnableMetricsDefault::DefaultUnknown
    );
    local_state.set_integer(METRICS_DEFAULT_OPT_IN, default_state as i32);
}

/// Same as [`record_metrics_reporting_default_state`], but does not verify the
/// current state is unknown.
pub fn force_record_metrics_reporting_default_state(
    local_state: &PrefService,
    default_state: EnableMetricsDefault,
) {
    local_state.set_integer(METRICS_DEFAULT_OPT_IN, default_state as i32);
}

/// Gets information about the default value for the enable metrics reporting
/// checkbox shown during first-run.
pub fn get_metrics_reporting_default_state(local_state: &PrefService) -> EnableMetricsDefault {
    EnableMetricsDefault::from_stored(local_state.get_integer(METRICS_DEFAULT_OPT_IN))
}
