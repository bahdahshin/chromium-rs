// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The interfaces of the battery saver mode manager
//! (`performance_manager::user_tuning::BatterySaverModeManager`): its delegates,
//! its observer and the provider of the battery state.
//!
//! The manager itself, its constants and its feature are defined in other
//! files, which are not in this slice. Time is taken as `chromium_base::time::Time`.

use chromium_base::time::Time;

/// Throttles the frame rate of all frame sinks in battery saver mode.
pub trait FrameThrottlingDelegate {
    fn start_throttling_all_frame_sinks(&self);
    fn stop_throttling_all_frame_sinks(&self);
}

/// Sets the battery saver mode of all child processes.
pub trait ChildProcessTuningDelegate {
    fn set_battery_saver_mode_for_all_child_process_hosts(&self, enabled: bool);
}

/// Freezes the background tabs in battery saver mode.
pub trait FreezingDelegate {
    fn toggle_freezing_on_battery_saver_mode(&self, is_enabled: bool);
}

/// Observes the battery saver mode. Each method does nothing by default.
pub trait BatterySaverModeObserver {
    /// The browser level battery saver mode was enabled or disabled. Both
    /// `kEnabledOnBattery` and `kEnabledBelowThreshold` count as enabled. This
    /// does not say whether the mode is active.
    fn on_battery_saver_mode_changed(&self, _is_enabled: bool) {}

    /// The battery saver mode interventions were activated or deactivated.
    fn on_battery_saver_active_changed(&self, _is_active: bool) {}

    /// The device was plugged in or unplugged. When that changes the battery
    /// saver state, the state is not yet updated here;
    /// `on_battery_saver_active_changed` follows after the update.
    fn on_external_power_connected_changed(&self, _on_battery_power: bool) {}

    /// It became known that the device has a battery, or that a device that
    /// had one does not have one anymore.
    fn on_device_has_battery_changed(&self, _device_has_battery: bool) {}

    /// The battery reached the 20% threshold.
    fn on_battery_threshold_reached(&self) {}

    /// The manager is being destroyed. Observers that outlive it use this to
    /// reset their observations.
    fn on_battery_saver_mode_manager_destroyed(&self) {}
}

/// The source of the battery state. The manager asks it for every value.
pub trait BatterySaverProvider {
    fn device_has_battery(&self) -> bool;
    fn is_battery_saver_mode_enabled(&mut self) -> bool;
    fn is_battery_saver_mode_managed(&mut self) -> bool;
    fn is_battery_saver_active(&self) -> bool;
    fn is_using_battery_power(&self) -> bool;
    fn get_last_battery_usage_timestamp(&self) -> Time;
    fn sampled_battery_percentage(&self) -> i32;
    fn set_temporary_battery_saver_disabled_for_session(&mut self, disabled: bool);
    fn is_battery_saver_mode_disabled_for_session(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct CountingObserver {
        enabled_calls: Cell<u32>,
    }

    impl BatterySaverModeObserver for CountingObserver {
        fn on_battery_saver_mode_changed(&self, is_enabled: bool) {
            if is_enabled {
                self.enabled_calls.set(self.enabled_calls.get() + 1);
            }
        }
    }

    struct Silent;

    impl BatterySaverModeObserver for Silent {}

    #[test]
    fn observer_methods_have_no_effect_by_default() {
        Silent.on_battery_threshold_reached();
        Silent.on_battery_saver_mode_manager_destroyed();
        Silent.on_device_has_battery_changed(true);
    }

    #[test]
    fn observer_override_is_called() {
        let observer = CountingObserver {
            enabled_calls: Cell::new(0),
        };
        observer.on_battery_saver_mode_changed(true);
        observer.on_battery_saver_mode_changed(false);
        assert_eq!(observer.enabled_calls.get(), 1);
    }
}
