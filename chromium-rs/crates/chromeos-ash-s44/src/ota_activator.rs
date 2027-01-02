// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/cellular_setup/ota_activator.{h,cc}`.
//!
//! The `CarrierPortalHandler` interface is defined in
//! `chromeos/ash/services/cellular_setup/public/mojom/cellular_setup.mojom`,
//! whose Rust bindings are not in `chromium-mojom`. The trait and the
//! `CarrierPortalStatus` enum below are the parts of that file that this class
//! uses. The interface is implemented by the subclass of the C++ class, and
//! the receiver is bound to that implementation by the caller of
//! [`OtaActivator::generate_remote`].

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver};

/// `ash::cellular_setup::mojom::CarrierPortalStatus`, from `cellular_setup.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CarrierPortalStatus {
    /// The portal failed to load.
    PortalFailedToLoad = 0,
    /// The portal loaded, but the user did not have a paid plan.
    PortalLoadedWithoutPaidUser = 1,
    /// The portal loaded, but an error occurred during the payment.
    PortalLoadedButErrorOccurredDuringPayment = 2,
    /// The portal loaded, and the user completed the payment.
    PortalLoadedAndUserCompletedPayment = 3,
}

/// `mojom::CarrierPortalHandler`.
pub trait CarrierPortalHandler {
    /// `OnCarrierPortalStatusChange(CarrierPortalStatus status)`.
    fn on_carrier_portal_status_change(&self, status: CarrierPortalStatus);
}

/// `ash::cellular_setup::OtaActivator`: activates a cellular SIM using the OTA
/// mechanism. It makes a single attempt at activation, then fires a callback on
/// completion, regardless of success or failure. An `OtaActivator` can only be
/// used for one attempt.
pub struct OtaActivator {
    on_finished_callback: Option<Box<dyn FnOnce()>>,
    /// The receiver, bound to the target of the remote. The C++ member is bound
    /// to the object itself.
    receiver: Option<Receiver<dyn CarrierPortalHandler>>,
}

impl OtaActivator {
    /// `OtaActivator(base::OnceClosure on_finished_callback)`.
    pub fn new(on_finished_callback: Box<dyn FnOnce()>) -> Self {
        Self {
            on_finished_callback: Some(on_finished_callback),
            receiver: None,
        }
    }

    /// `GenerateRemote()`: generates a remote bound to this instance. Only one
    /// remote may be bound to a single `OtaActivator`, so this can be called only
    /// once. The receiver calls `target`, which the implementation supplies. It
    /// should hold only a `Weak` reference to the object that owns this
    /// `OtaActivator`, so that no reference cycle is made.
    ///
    /// # Panics
    ///
    /// Debug builds panic when it is called twice, as the C++ `DCHECK` does.
    pub fn generate_remote(
        &mut self,
        queue: &TaskQueue,
        target: Rc<dyn CarrierPortalHandler>,
    ) -> PendingRemote<dyn CarrierPortalHandler> {
        // Only one PendingRemote should be created per instance.
        debug_assert!(self.receiver.is_none());
        let (remote, receiver) = pipe::<dyn CarrierPortalHandler>(queue);
        self.receiver = Some(receiver.bind(target));
        remote
    }

    /// `InvokeOnFinishedCallback()`: runs the callback once.
    ///
    /// # Panics
    ///
    /// Debug builds panic when the callback has already run, as the C++ `DCHECK`
    /// does.
    pub fn invoke_on_finished_callback(&mut self) {
        let callback = self.on_finished_callback.take();
        debug_assert!(callback.is_some());
        if let Some(callback) = callback {
            callback();
        }
    }
}
