// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/tether_availability_operation_orchestrator.h`
//! and `.cc`.
//!
//! The C++ class is abstract, since `Start()` is pure virtual. Here the trait
//! [`TetherAvailabilityOperationOrchestrator`] has `start()` and `base()`. The
//! state and the shared functions are in [`OrchestratorBase`], which a subclass
//! holds.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};
use chromium_base::observers::ObserverList;

use crate::tether::scanned_device_info::ScannedDeviceInfo;
use crate::tether::tether_availability_operation::{Initializer, TetherAvailabilityOperation};

/// `TetherAvailabilityOperationOrchestrator::Observer`.
pub trait Observer {
    /// Called once with empty lists when the operation begins, then once for
    /// each result. After all devices have been processed it is called one more
    /// time with `is_final_scan_result` set.
    fn on_tether_availability_response(
        &self,
        scanned_device_list_so_far: &[ScannedDeviceInfo],
        gms_core_notifications_disabled_devices: &[ScannedDeviceInfo],
        is_final_scan_result: bool,
    );
}

/// `TetherAvailabilityOperationOrchestrator::Factory`.
pub trait Factory<P: PresenceDevice + 'static> {
    /// `CreateInstance()`.
    fn create_instance(&self) -> Box<dyn TetherAvailabilityOperationOrchestrator<P>>;
}

/// The state of an orchestrator. It is shared with the callbacks of its
/// operations through a weak reference.
struct OrchestratorState<P: PresenceDevice + 'static> {
    observers: ObserverList<dyn Observer>,
    scanned_device_list_so_far: RefCell<Vec<ScannedDeviceInfo>>,
    gms_core_notifications_disabled_devices: RefCell<Vec<ScannedDeviceInfo>>,
    active_operations: RefCell<BTreeMap<String, TetherAvailabilityOperation<P>>>,
    tether_availability_operation_initializer: Initializer<P>,
}

/// The state and the shared functions of `TetherAvailabilityOperationOrchestrator`.
pub struct OrchestratorBase<P: PresenceDevice + 'static> {
    state: Rc<OrchestratorState<P>>,
}

/// `ash::tether::TetherAvailabilityOperationOrchestrator`.
pub trait TetherAvailabilityOperationOrchestrator<P: PresenceDevice + 'static> {
    /// The base that holds the state.
    fn base(&self) -> &OrchestratorBase<P>;

    /// `Start()`: begins the scan.
    fn start(&self);
}

impl<P: PresenceDevice + 'static> OrchestratorBase<P> {
    pub fn new(initializer: Initializer<P>) -> Self {
        Self {
            state: Rc::new(OrchestratorState {
                observers: ObserverList::default(),
                scanned_device_list_so_far: RefCell::new(Vec::new()),
                gms_core_notifications_disabled_devices: RefCell::new(Vec::new()),
                active_operations: RefCell::new(BTreeMap::new()),
                tether_availability_operation_initializer: initializer,
            }),
        }
    }

    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.state.observers.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.state.observers.remove(observer);
    }

    /// `StartOperation()`: starts an availability operation for `tether_host`,
    /// unless one is already running for that device.
    pub fn start_operation(&self, tether_host: &TetherHost<P>) {
        let device_id = tether_host.get_device_id();
        if self
            .state
            .active_operations
            .borrow()
            .contains_key(&device_id)
        {
            // The C++ logs an error and returns.
            return;
        }
        let weak: Weak<OrchestratorState<P>> = Rc::downgrade(&self.state);
        let result_host = tether_host.clone();
        let callback = Box::new(move |result: Option<ScannedDeviceInfo>| {
            if let Some(state) = weak.upgrade() {
                OrchestratorBase { state }.on_scanned_device_result(&result_host, result);
            }
        });
        // The operation is created before it is stored, so that the map is not
        // borrowed while the operation starts.
        let operation = self
            .state
            .tether_availability_operation_initializer
            .initialize(tether_host, callback);
        self.state
            .active_operations
            .borrow_mut()
            .insert(device_id, operation);
    }

    /// `NotifyObserversOfFinalScan()`.
    pub fn notify_observers_of_final_scan(&self) {
        let scanned = self.state.scanned_device_list_so_far.borrow().clone();
        let disabled = self
            .state
            .gms_core_notifications_disabled_devices
            .borrow()
            .clone();
        self.state
            .observers
            .notify(|observer| observer.on_tether_availability_response(&scanned, &disabled, true));
    }

    /// `OnScannedDeviceResult()`: the operation for `tether_host` has finished.
    ///
    /// # Panics
    ///
    /// Panics if no operation is running for the device, as the C++ CHECK does.
    fn on_scanned_device_result(
        &self,
        tether_host: &TetherHost<P>,
        result: Option<ScannedDeviceInfo>,
    ) {
        let device_id = tether_host.get_device_id();
        assert!(
            self.state
                .active_operations
                .borrow()
                .contains_key(&device_id),
            "an availability operation finished without being started"
        );
        if let Some(scanned_device_info) = result {
            if scanned_device_info.notifications_enabled {
                self.state
                    .scanned_device_list_so_far
                    .borrow_mut()
                    .push(scanned_device_info);
            } else {
                self.state
                    .gms_core_notifications_disabled_devices
                    .borrow_mut()
                    .push(scanned_device_info);
            }
        }
        // The operation is removed from the map after its result is recorded.
        // Its last reference is dropped at the end of the removal.
        let finished = self.state.active_operations.borrow_mut().remove(&device_id);
        drop(finished);
        let is_final_scan_result = self.state.active_operations.borrow().is_empty();

        let scanned = self.state.scanned_device_list_so_far.borrow().clone();
        let disabled = self
            .state
            .gms_core_notifications_disabled_devices
            .borrow()
            .clone();
        self.state.observers.notify(|observer| {
            observer.on_tether_availability_response(&scanned, &disabled, is_final_scan_result)
        });
    }
}

#[cfg(test)]
mod tests {
    // tether_availability_operation_orchestrator_unittest.cc.

    use std::cell::{Cell, RefCell};

    use chromeos_ash_s9::tether::message_wrapper::MessageWrapper;
    use chromium_base::metrics::Histograms;
    use chromium_base::task::TaskQueue;
    use chromium_proto::chromeos::ash::components::tether::proto::tether::{
        TetherAvailabilityResponse, TetherAvailabilityResponse_ResponseCode,
    };

    use super::*;
    use crate::test_fakes::{
        create_tether_host, FakeConnectionPreserver, FakeHostConnectionFactory, FakePresenceDevice,
        RecordingResponseRecorder,
    };
    use crate::tether::tether_availability_operation::Initializer;

    /// The observer of the test. It keeps the last call.
    #[derive(Default)]
    struct RecordingObserver {
        scanned_device_list_so_far: RefCell<Vec<ScannedDeviceInfo>>,
        gms_core_notifications_disabled_devices: RefCell<Vec<ScannedDeviceInfo>>,
        is_final_scan_result: Cell<bool>,
    }

    impl Observer for RecordingObserver {
        fn on_tether_availability_response(
            &self,
            scanned_device_list_so_far: &[ScannedDeviceInfo],
            gms_core_notifications_disabled_devices: &[ScannedDeviceInfo],
            is_final_scan_result: bool,
        ) {
            *self.scanned_device_list_so_far.borrow_mut() = scanned_device_list_so_far.to_vec();
            *self.gms_core_notifications_disabled_devices.borrow_mut() =
                gms_core_notifications_disabled_devices.to_vec();
            self.is_final_scan_result.set(is_final_scan_result);
        }
    }

    /// The orchestrator of the tests. It has no start behaviour of its own.
    struct FakeOrchestrator {
        base: OrchestratorBase<FakePresenceDevice>,
    }

    impl TetherAvailabilityOperationOrchestrator<FakePresenceDevice> for FakeOrchestrator {
        fn base(&self) -> &OrchestratorBase<FakePresenceDevice> {
            &self.base
        }

        fn start(&self) {}
    }

    #[test]
    fn test_will_return_gms_core_notifications_disabled_devices() {
        let queue = TaskQueue::default();
        let factory = Rc::new(FakeHostConnectionFactory::default());
        let recorder = Rc::new(RecordingResponseRecorder::default());
        let preserver = Rc::new(FakeConnectionPreserver::default());
        let initializer = Initializer::new(
            factory.clone(),
            recorder,
            preserver,
            Histograms::default(),
            queue.clone(),
        );
        let orchestrator = FakeOrchestrator {
            base: OrchestratorBase::new(initializer),
        };
        let observer = Rc::new(RecordingObserver::default());
        let observer_handle: Rc<dyn Observer> = observer.clone();
        orchestrator.base().add_observer(&observer_handle);

        let tether_host = create_tether_host();
        factory.setup_connection_attempt(&tether_host);
        orchestrator.base().start_operation(&tether_host);

        // The device answers that Google Play Services notifications are disabled.
        let connection = match factory.get_active_connection(&tether_host.get_device_id()) {
            Some(connection) => connection,
            None => panic!("the test expects an active connection"),
        };
        connection.receive_message(&MessageWrapper::from(TetherAvailabilityResponse {
            response_code: Some(
                TetherAvailabilityResponse_ResponseCode::NOTIFICATIONS_DISABLED_LEGACY,
            ),
            ..Default::default()
        }));
        queue.run_until_idle();

        assert!(observer.is_final_scan_result.get());
        assert!(observer.scanned_device_list_so_far.borrow().is_empty());
        let disabled = observer
            .gms_core_notifications_disabled_devices
            .borrow()
            .clone();
        assert_eq!(1, disabled.len());
        assert!(!disabled[0].notifications_enabled);
        assert_eq!(tether_host.get_device_id(), disabled[0].device_id);
    }
}
