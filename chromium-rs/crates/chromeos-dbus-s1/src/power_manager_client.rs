// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/dbus/power/power_manager_client.h` and the parts of
//! `chromeos/dbus/power/power_manager_client.cc` that do not need the
//! power_manager protocol buffers.
//!
//! The header's `PowerManagerClient`, `Observer` and `RenderProcessManagerDelegate`
//! are traits. Methods that take or return a power_manager protocol buffer or
//! enum are not here; see the crate documentation.
//!
//! Observers are shared with `Rc` and the methods take `&self`, so an observer
//! that changes state uses interior mutability.

use std::os::fd::OwnedFd;
use std::rc::{Rc, Weak};

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::token::UnguessableToken;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{Message, MessageReader, Response};

use crate::dbus_callback::{DBusMethodCallback, VoidDBusMethodCallback};

/// `PowerManagerClient::TimerId`, an `int32_t`.
pub type TimerId = i32;

/// `clockid_t` from `<time.h>`. It is `int` on Linux.
pub type ClockId = i32;

/// `kSuspendDelayTimeoutMs`: the longest time, in milliseconds, that the power
/// manager waits for Chrome to say that it is ready for a suspend.
pub const SUSPEND_DELAY_TIMEOUT_MS: i32 = 5000;

/// `kSuspendDelayDescription`: the human-readable description of Chrome's
/// suspend delay, which the power manager logs.
pub const SUSPEND_DELAY_DESCRIPTION: &str = "chrome";

/// Lid state, from `PowerManagerClient::LidState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LidState {
    Open,
    Closed,
    NotPresent,
}

/// Tablet mode, from `PowerManagerClient::TabletMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabletMode {
    On,
    Off,
    Unsupported,
}

/// The lid and tablet-mode switches, from `PowerManagerClient::SwitchStates`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchStates {
    pub lid_state: LidState,
    pub tablet_mode: TabletMode,
}

/// Observer of changes from the power manager, from
/// `PowerManagerClient::Observer`.
///
/// Every method does nothing by default, as the C++ methods do. The methods
/// that take a power_manager protocol buffer or enum are not here.
pub trait Observer {
    /// Called when the power manager service becomes available. Called
    /// immediately when an observer is added and the availability is known.
    fn power_manager_became_available(&self, _available: bool) {}

    /// Called when the power manager is completely initialized.
    fn power_manager_initialized(&self) {}

    /// Called if the power manager process restarts.
    fn power_manager_restarted(&self) {}

    /// Called when the ambient light changes.
    fn ambient_color_changed(&self, _color_temperature: i32) {}

    /// Called when a suspend attempt that was announced has completed. The
    /// system may not have suspended, for example if the user cancelled.
    fn suspend_done(&self, _sleep_duration: TimeDelta) {}

    /// Called when the system wakes into a dark resume. Resuspending is
    /// deferred until all observers have finished running.
    fn dark_suspend_imminent(&self) {}

    /// Called when the power button is pressed or released.
    fn power_button_event_received(&self, _down: bool, _timestamp: TimeTicks) {}

    /// Called when the lid is opened or closed. `NotPresent` is never passed.
    fn lid_event_received(&self, _state: LidState, _timestamp: TimeTicks) {}

    /// Called when the tablet mode switch is turned on or off. `Unsupported`
    /// is never passed.
    fn tablet_mode_event_received(&self, _mode: TabletMode, _timestamp: TimeTicks) {}

    /// Called when the idle action will be performed after
    /// `time_until_idle_action`.
    fn idle_action_imminent(&self, _time_until_idle_action: TimeDelta) {}

    /// Called after `idle_action_imminent` when the inactivity timer is reset
    /// before the idle action was performed.
    fn idle_action_deferred(&self) {}
}

/// Interface for managing the power consumption of renderer processes, from
/// `PowerManagerClient::RenderProcessManagerDelegate`.
pub trait RenderProcessManagerDelegate {
    /// Called when a suspend attempt is imminent, after all observers have
    /// reported readiness. Not called for suspends from dark resume.
    fn suspend_imminent(&self);

    /// Called when a previously announced suspend attempt has completed,
    /// before the observers are notified.
    fn suspend_done(&self);
}

/// Client of the power manager, from `PowerManagerClient`.
pub trait PowerManagerClient {
    /// Adds an observer.
    fn add_observer(&self, observer: &Rc<dyn Observer>);

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn Observer>);

    /// Returns true if `observer` has been added.
    fn has_observer(&self, observer: &Rc<dyn Observer>) -> bool;

    /// Sets the delegate. There can be only one.
    fn set_render_process_manager_delegate(&self, delegate: Weak<dyn RenderProcessManagerDelegate>);

    /// Decreases the screen brightness. `allow_off` says whether the backlight
    /// may be turned off.
    fn decrease_screen_brightness(&self, allow_off: bool);

    /// Increases the screen brightness.
    fn increase_screen_brightness(&self);

    /// Gets the screen brightness in the range [0.0, 100.0]. Gets `None` on error.
    fn get_screen_brightness_percent(&self, callback: DBusMethodCallback<f64>);

    /// Gets whether the ambient light sensor is enabled. Gets `None` on error.
    fn get_ambient_light_sensor_enabled(&self, callback: DBusMethodCallback<bool>);

    /// Gets whether the device has an ambient light sensor. Gets `None` on error.
    fn has_ambient_light_sensor(&self, callback: DBusMethodCallback<bool>);

    /// Gets whether the keyboard has a backlight. Gets `None` on error.
    fn has_keyboard_backlight(&self, callback: DBusMethodCallback<bool>);

    /// Decreases the keyboard brightness.
    fn decrease_keyboard_brightness(&self);

    /// Increases the keyboard brightness.
    fn increase_keyboard_brightness(&self);

    /// Gets the keyboard brightness in the range [0.0, 100.0]. Gets `None` on error.
    fn get_keyboard_brightness_percent(&self, callback: DBusMethodCallback<f64>);

    /// Toggles the keyboard backlight on or off.
    fn toggle_keyboard_backlight(&self);

    /// Gets whether the keyboard ambient light sensor is enabled. Gets `None` on error.
    fn get_keyboard_ambient_light_sensor_enabled(&self, callback: DBusMethodCallback<bool>);

    /// Requests an updated power status. The C++ `Observer::PowerChanged` is
    /// called later, but this port has no such observer method.
    fn request_status_update(&self);

    /// Requests that all peripheral batteries report their status again.
    fn request_all_peripheral_battery_update(&self);

    /// Requests the current thermal state.
    fn request_thermal_state(&self);

    /// Notifies the power manager that a video is playing, and whether its
    /// window is fullscreen.
    fn notify_video_activity(&self, is_fullscreen: bool);

    /// Notifies the power manager that a wake notification was created or updated.
    fn notify_wake_notification(&self);

    /// Tells the power manager whether the device is projecting.
    fn set_is_projecting(&self, is_projecting: bool);

    /// Tells the power manager to switch to the power source with this ID. An
    /// empty string selects the battery.
    fn set_power_source(&self, id: &str);

    /// Forces the display and keyboard backlights off, or lets them go on.
    fn set_backlights_forced_off(&self, forced_off: bool);

    /// Gets whether the backlights are forced off. Gets `None` on error.
    fn get_backlights_forced_off(&self, callback: DBusMethodCallback<bool>);

    /// Gets the lid and tablet-mode switch states. Gets `None` on error.
    fn get_switch_states(&self, callback: DBusMethodCallback<SwitchStates>);

    /// Temporarily blocks an imminent suspend, for up to 5 seconds. Callers
    /// must release the block with `unblock_suspend`.
    fn block_suspend(&self, token: &UnguessableToken, debug_info: &str);

    /// Says that the client that passed `token` is ready for suspend.
    fn unblock_suspend(&self, token: &UnguessableToken);

    /// Creates one timer per clock in `arc_timer_requests`. Gets the timer IDs
    /// in the same order, or `None` on error.
    fn create_arc_timers(
        &self,
        tag: &str,
        arc_timer_requests: Vec<(ClockId, OwnedFd)>,
        callback: DBusMethodCallback<Vec<TimerId>>,
    );

    /// Starts the timer `timer_id` to expire at `absolute_expiration_time`. The
    /// callback gets true if the timer started.
    fn start_arc_timer(
        &self,
        timer_id: TimerId,
        absolute_expiration_time: TimeTicks,
        callback: VoidDBusMethodCallback,
    );

    /// Deletes all timers created for `tag`. The callback gets true on success.
    fn delete_arc_timers(&self, tag: &str, callback: VoidDBusMethodCallback);

    /// Returns the time the power manager waits before resuspending from a
    /// dark resume.
    fn get_dark_suspend_delay_timeout(&self) -> TimeDelta;

    /// Enables or disables the ambient-light brightness adjustment on external displays.
    fn set_external_display_als_brightness(&self, enabled: bool);

    /// Gets whether the ambient-light brightness adjustment on external
    /// displays is enabled. Gets `false` on error.
    fn get_external_display_als_brightness(&self, callback: DBusMethodCallback<bool>);

    /// Stops delaying charging for Adaptive Charging for this charge session.
    fn charge_now_for_adaptive_charging(&self);
}

/// Callback for the D-Bus call made by `create_arc_timers`.
///
/// Gets `None` if there is no response, if the response has no array, or if an
/// ID cannot be read. Otherwise gets the IDs in the order they were sent.
pub fn on_create_arc_timers_dbus_method<L: LibDbus>(
    callback: DBusMethodCallback<Vec<TimerId>>,
    response: Option<&Response<L>>,
) {
    let Some(response) = response else {
        callback(None);
        return;
    };
    let message: &Message<L> = response;
    let mut reader = MessageReader::new(Some(message));
    let mut array_reader = MessageReader::new(None);
    if !reader.pop_array(&mut array_reader) {
        callback(None);
        return;
    }
    let mut timer_ids = Vec::new();
    while array_reader.has_more_data() {
        let mut timer_id: TimerId = 0;
        if !array_reader.pop_int32(&mut timer_id) {
            callback(None);
            return;
        }
        timer_ids.push(timer_id);
    }
    callback(Some(timer_ids));
}

/// Callback for the D-Bus calls that `start_arc_timer` and `delete_arc_timers` make.
///
/// The callback gets true if there was a response.
pub fn on_void_dbus_method<L: LibDbus>(
    callback: VoidDBusMethodCallback,
    response: Option<&Response<L>>,
) {
    callback(response.is_some());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suspend_delay_constants_match_cpp() {
        assert_eq!(SUSPEND_DELAY_TIMEOUT_MS, 5000);
        assert_eq!(SUSPEND_DELAY_DESCRIPTION, "chrome");
    }
}
