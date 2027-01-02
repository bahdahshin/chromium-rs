// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/bluetooth_chooser.h` and `.cc`.

use std::rc::Rc;

/// `content::BluetoothChooserEvent`. A Java counterpart is generated for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BluetoothChooserEvent {
    DeniedPermission,
    Cancelled,
    Selected,
    Rescan,
    ShowOverviewHelp,
    ShowAdapterOffHelp,
    ShowNeedLocationHelp,
}

/// `BluetoothChooser::EventHandler`. The `&str` is the device ID, empty except
/// for `BluetoothChooserEvent::Selected`.
pub type EventHandler = Rc<dyn Fn(BluetoothChooserEvent, &str)>;

/// `BluetoothChooser::AdapterPresence`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdapterPresence {
    Absent,
    PoweredOff,
    PoweredOn,
    Unauthorized,
}

/// `BluetoothChooser::DiscoveryState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiscoveryState {
    FailedToStart,
    Discovering,
    Idle,
}

/// `content::BluetoothChooser`: asks the user to select a Bluetooth device from
/// a list of options.
pub trait BluetoothChooser {
    /// `BluetoothChooser::CanAskForScanningPermission`. Some platforms need the
    /// user's permission before scanning. Defaults to true.
    fn can_ask_for_scanning_permission(&self) -> bool {
        true
    }

    /// `BluetoothChooser::SetAdapterPresence`: tells the user the state of the
    /// adapter. Does nothing by default.
    fn set_adapter_presence(&mut self, presence: AdapterPresence) {
        let _ = presence;
    }

    /// `BluetoothChooser::ShowDiscoveryState`: tells the user whether discovery
    /// is happening. Does nothing by default.
    fn show_discovery_state(&mut self, state: DiscoveryState) {
        let _ = state;
    }

    /// `BluetoothChooser::AddOrUpdateDevice`: adds a device or updates it.
    ///
    /// When a device stops advertising, its name can be invalid, and then
    /// `should_update_name` is false. `signal_strength_level` is from -1 to 4.
    /// -1 means the device has no RSSI, which happens when it is connected.
    /// Does nothing by default.
    #[allow(clippy::too_many_arguments)]
    fn add_or_update_device(
        &mut self,
        device_id: &str,
        should_update_name: bool,
        device_name: &[u16],
        is_gatt_connected: bool,
        is_paired: bool,
        signal_strength_level: i32,
    ) {
        let _ = (
            device_id,
            should_update_name,
            device_name,
            is_gatt_connected,
            is_paired,
            signal_strength_level,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Chooser;

    impl BluetoothChooser for Chooser {}

    #[test]
    fn defaults_allow_asking_for_scanning() {
        assert!(Chooser.can_ask_for_scanning_permission());
    }

    #[test]
    fn default_updates_do_nothing() {
        let mut chooser = Chooser;
        chooser.set_adapter_presence(AdapterPresence::PoweredOn);
        chooser.show_discovery_state(DiscoveryState::Discovering);
        chooser.add_or_update_device("id", true, &[], false, false, -1);
    }
}
