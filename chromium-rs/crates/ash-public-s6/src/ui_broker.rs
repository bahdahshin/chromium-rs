// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/ui/ui_broker.h`.

use std::rc::Rc;

use content_common_s1::quick_pair_actions::{
    AssociateAccountAction, CompanionAppAction, DiscoveryAction, PairingFailedAction,
};
use content_common_s1::quick_pair_device::Device;

/// `ash::quick_pair::UIBroker::Observer`.
pub trait UIBrokerObserver {
    /// Called when the user acts on the discovery notification.
    fn on_discovery_action(&self, device: Rc<Device>, action: DiscoveryAction);

    /// Called when the user acts on the companion app notification.
    fn on_companion_app_action(&self, device: Rc<Device>, action: CompanionAppAction);

    /// Called when the user acts on the pairing failure notification.
    fn on_pairing_failure_action(&self, device: Rc<Device>, action: PairingFailedAction);

    /// Called when the user acts on the associate account notification.
    fn on_associate_account_action(&self, device: Rc<Device>, action: AssociateAccountAction);
}

/// `ash::quick_pair::UIBroker`.
pub trait UIBroker {
    /// Adds an observer. Adding an observer again has no effect.
    fn add_observer(&self, observer: &Rc<dyn UIBrokerObserver>);

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn UIBrokerObserver>);

    /// Shows the discovery notification.
    fn show_discovery(&self, device: Rc<Device>);

    /// Shows the pairing notification.
    fn show_pairing(&self, device: Rc<Device>);

    /// Shows the pairing failed notification.
    fn show_pairing_failed(&self, device: Rc<Device>);

    /// Shows the associate account notification.
    fn show_associate_account(&self, device: Rc<Device>);

    /// Shows the install companion app notification.
    fn show_install_companion_app(&self, device: Rc<Device>);

    /// Shows the launch companion app notification.
    fn show_launch_companion_app(&self, device: Rc<Device>);

    /// Shows the passkey of the pairing.
    fn show_passkey(&self, device_name: &[u16], passkey: u32);

    /// Removes the notifications.
    fn remove_notifications(&self);

    /// Extends the notification.
    fn extend_notification(&self);
}
