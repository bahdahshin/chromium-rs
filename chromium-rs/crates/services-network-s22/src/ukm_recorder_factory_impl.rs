// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/ukm_recorder_factory_impl.{h,cc}`.
//!
//! The C++ object is self-owned by its receiver. Here the caller keeps the
//! returned `Receiver`. The interfaces that `CreateUkmRecorder` makes are kept
//! in a `ReceiverSet` of the factory, so they end with the factory, where the
//! C++ interfaces outlive it. The recorder is held as a `Weak`: when it has
//! been dropped, a new interface is not bound and its pipe closes.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver, ReceiverSet};
use chromium_mojom::services::metrics::public::mojom::ukm_interface::{
    UkmRecorderFactory, UkmRecorderInterface as UkmRecorderInterfaceMojom,
};
use services_network_s21::ukm_recorder_interface::UkmRecorderInterface;
use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;

/// `metrics::UkmRecorderFactoryImpl`.
pub struct UkmRecorderFactoryImpl {
    /// `ukm_recorder_`. The C++ member is a `raw_ptr` that does not own it.
    ukm_recorder: Weak<dyn UkmRecorder>,
    /// The interfaces that were created by `create_ukm_recorder`.
    interfaces: ReceiverSet<dyn UkmRecorderInterfaceMojom>,
}

impl UkmRecorderFactoryImpl {
    /// `UkmRecorderFactoryImpl::UkmRecorderFactoryImpl`.
    pub fn new(ukm_recorder: &Rc<dyn UkmRecorder>) -> Self {
        Self {
            ukm_recorder: Rc::downgrade(ukm_recorder),
            interfaces: ReceiverSet::default(),
        }
    }

    /// `UkmRecorderFactoryImpl::Create`: binds a new factory to `receiver`.
    /// Returns the receiver that keeps the pipe open.
    pub fn create(
        ukm_recorder: &Rc<dyn UkmRecorder>,
        receiver: PendingReceiver<dyn UkmRecorderFactory>,
    ) -> Receiver<dyn UkmRecorderFactory> {
        let target: Rc<dyn UkmRecorderFactory> = Rc::new(Self::new(ukm_recorder));
        receiver.bind(target)
    }

    /// The number of interfaces that are still open.
    pub fn interface_count(&self) -> usize {
        self.interfaces.len()
    }
}

impl UkmRecorderFactory for UkmRecorderFactoryImpl {
    /// `UkmRecorderFactoryImpl::CreateUkmRecorder`.
    fn create_ukm_recorder(&self, receiver: PendingReceiver<dyn UkmRecorderInterfaceMojom>) {
        let Some(recorder) = self.ukm_recorder.upgrade() else {
            // The recorder is gone. Dropping `receiver` closes the pipe.
            return;
        };
        let target: Rc<dyn UkmRecorderInterfaceMojom> =
            Rc::new(UkmRecorderInterface::new(&recorder));
        self.interfaces.add(target, receiver);
    }
}
