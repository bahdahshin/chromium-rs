// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/multidevice_setup_base.h`
//! and `.cc`.
//!
//! The C++ class implements `mojom::MultiDeviceSetup` and binds itself. Here the
//! receiver set holds the `target` that the caller makes for each receiver. The
//! target should hold a `Weak` to the object that owns this base, as the batch
//! notes say for a receiver that is stored in its own owner.

use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::MultiDeviceSetup;

/// `MultiDeviceSetupBase::SetHostDeviceWithoutAuthToken`, the pure virtual method
/// that a subclass implements.
pub trait SetHostDeviceWithoutAuthTokenImpl {
    /// `SetHostDeviceWithoutAuthToken`. `callback` is invoked with the outcome.
    fn set_host_device_without_auth_token(
        &self,
        host_instance_id_or_legacy_device_id: &str,
        callback: Box<dyn FnOnce(bool)>,
    );
}

/// `MultiDeviceSetupBase`: the receivers of the `MultiDeviceSetup` interface.
#[derive(Default)]
pub struct MultiDeviceSetupBase {
    receivers: ReceiverSet<dyn MultiDeviceSetup>,
}

impl MultiDeviceSetupBase {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `BindReceiver`: adds `target` as the implementation of `receiver`.
    pub fn bind_receiver(
        &self,
        target: Rc<dyn MultiDeviceSetup>,
        receiver: PendingReceiver<dyn MultiDeviceSetup>,
    ) -> u64 {
        self.receivers.add(target, receiver)
    }

    /// `CloseAllReceivers`.
    pub fn close_all_receivers(&self) {
        self.receivers.clear();
    }
}
