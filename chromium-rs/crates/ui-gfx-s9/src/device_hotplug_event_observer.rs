// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/devices/device_hotplug_event_observer.h`: the interface that
//! receives the lists of input devices after a hotplug event. The C++ class
//! is pure virtual, so it is a trait. Its destructor is the trait's drop.

use ui_display_s1::stylus_state::StylusState;
use ui_events_s1::input_device::InputDevice;
use ui_events_s3::keyboard_device::KeyboardDevice;
use ui_ozone_s1::touchpad_device::TouchpadDevice;
use ui_ozone_s1::touchscreen_device::TouchscreenDevice;

/// `ui::DeviceHotplugEventObserver`.
pub trait DeviceHotplugEventObserver {
    /// On a hotplug event this is called with the list of available touchscreen
    /// devices. The set of touchscreen devices may not have changed.
    fn on_touchscreen_devices_updated(&mut self, devices: &[TouchscreenDevice]);

    /// On a hotplug event this is called with the list of available keyboard
    /// devices. The set of keyboard devices may not have changed.
    fn on_keyboard_devices_updated(&mut self, devices: &[KeyboardDevice]);

    /// On a hotplug event this is called with the list of available mice. The
    /// set of mice may not have changed.
    fn on_mouse_devices_updated(&mut self, devices: &[InputDevice]);

    /// On a hotplug event this is called with the list of available pointing
    /// sticks. The set of pointing sticks may not have changed.
    fn on_pointing_stick_devices_updated(&mut self, devices: &[InputDevice]);

    /// On a hotplug event this is called with the list of available touchpads.
    /// The set of touchpads may not have changed.
    fn on_touchpad_devices_updated(&mut self, devices: &[TouchpadDevice]);

    /// On a hotplug event this is called with the list of available graphics
    /// tablets. The set of graphics tablets may not have changed.
    fn on_graphics_tablet_devices_updated(&mut self, devices: &[InputDevice]);

    /// On a hotplug event this is called with the list of the available
    /// uncategorized input devices, which means not touchscreens, keyboards,
    /// mice and touchpads.
    fn on_uncategorized_devices_updated(&mut self, devices: &[InputDevice]);

    /// On completion of the initial startup scan. This means all of the above
    /// `on_*_devices_updated` methods have been called with a complete list.
    fn on_device_lists_complete(&mut self);

    /// The stylus was removed or inserted into the device; `state` contains the
    /// new stylus state.
    fn on_stylus_state_changed(&mut self, state: StylusState);
}
