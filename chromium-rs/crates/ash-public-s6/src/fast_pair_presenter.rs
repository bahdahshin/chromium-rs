// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/ui/fast_pair/fast_pair_presenter.h`.

use std::rc::Rc;

use content_common_s1::quick_pair_actions::{
    AssociateAccountAction, CompanionAppAction, DiscoveryAction, PairingFailedAction,
};
use content_common_s1::quick_pair_device::Device;

/// `base::RepeatingCallback<void(DiscoveryAction)>`.
pub type DiscoveryCallback = Rc<dyn Fn(DiscoveryAction)>;
/// `base::RepeatingCallback<void(PairingFailedAction)>`.
pub type PairingFailedCallback = Rc<dyn Fn(PairingFailedAction)>;
/// `base::RepeatingCallback<void(AssociateAccountAction)>`.
pub type AssociateAccountCallback = Rc<dyn Fn(AssociateAccountAction)>;
/// `base::RepeatingCallback<void(CompanionAppAction)>`.
pub type CompanionAppCallback = Rc<dyn Fn(CompanionAppAction)>;

/// `ash::quick_pair::FastPairPresenter`: shows the Fast Pair notifications.
pub trait FastPairPresenter {
    /// Shows the discovery notification.
    fn show_discovery(&self, device: Rc<Device>, callback: DiscoveryCallback);

    /// Shows the pairing notification.
    fn show_pairing(&self, device: Rc<Device>);

    /// Shows the pairing failed notification.
    fn show_pairing_failed(&self, device: Rc<Device>, callback: PairingFailedCallback);

    /// Shows the notification to associate the account.
    fn show_associate_account(&self, device: Rc<Device>, callback: AssociateAccountCallback);

    /// Shows the notification to install the companion app.
    fn show_install_companion_app(&self, device: Rc<Device>, callback: CompanionAppCallback);

    /// Shows the notification to launch the companion app.
    fn show_launch_companion_app(&self, device: Rc<Device>, callback: CompanionAppCallback);

    /// Shows the passkey of the pairing.
    fn show_passkey(&self, device_name: &[u16], passkey: u32);

    /// Removes the notifications.
    fn remove_notifications(&self);

    /// Extends the notification.
    fn extend_notification(&self);
}
