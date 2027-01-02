// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/pending_ble_initiator_connection_request.{h,cc}`.
//!
//! The request counts the failures of a BLE connection attempt, and gives up
//! after too many of one kind.
//!
//! Differences from the C++: the factory takes the delegate as a `Weak`
//! reference and the adapter as an `Rc`, and its test factory is the trait
//! [`CreateInstance`]. Logging is not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s43::ble_initiator_failure_type::BleInitiatorFailureType;
use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s43::pending_connection_request_delegate::PendingConnectionRequestDelegate;
use chromeos_ash_s44::client_connection_parameters_impl::ClientConnectionParametersImpl;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::ConnectionAttemptFailureReason;

use crate::pending_ble_connection_request_base::{
    BluetoothAdapter, PendingBleConnectionRequestBase,
};
use crate::pending_connection_request::PendingConnectionRequest;
use crate::pending_connection_request_base::PendingConnectionRequestBase;

/// `kMaxEmptyScansPerDevice`: the timeouts after which the request gives up.
const MAX_EMPTY_SCANS_PER_DEVICE: usize = 3;
/// `kMaxGattConnectionAttemptsPerDevice`: the GATT failures after which the
/// request gives up.
const MAX_GATT_CONNECTION_ATTEMPTS_PER_DEVICE: usize = 6;

/// `PendingBleInitiatorConnectionRequest`.
pub struct PendingBleInitiatorConnectionRequest {
    ble_base: PendingBleConnectionRequestBase,
    num_empty_scan_failures: usize,
    num_gatt_failures: usize,
}

impl PendingBleInitiatorConnectionRequest {
    /// The constructor, which is private in C++. [`Factory::create`] makes the
    /// requests.
    fn new(
        client_connection_parameters: Box<ClientConnectionParametersImpl>,
        connection_priority: ConnectionPriority,
        delegate: Weak<dyn PendingConnectionRequestDelegate>,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
    ) -> Self {
        Self {
            ble_base: PendingBleConnectionRequestBase::new(
                client_connection_parameters,
                connection_priority,
                delegate,
                bluetooth_adapter,
            ),
            num_empty_scan_failures: 0,
            num_gatt_failures: 0,
        }
    }
}

impl PendingConnectionRequest<BleInitiatorFailureType> for PendingBleInitiatorConnectionRequest {
    fn base(&self) -> &PendingConnectionRequestBase {
        self.ble_base.base()
    }

    /// `HandleConnectionFailure`.
    fn handle_connection_failure(&mut self, failure_detail: BleInitiatorFailureType) {
        match failure_detail {
            BleInitiatorFailureType::AuthenticationError => {
                // Authentication errors cannot be solved via a retry. This
                // situation likely means that the keys for this device or the
                // remote device are out of sync.
                self.ble_base
                    .base()
                    .stop_request_due_to_connection_failures(
                        ConnectionAttemptFailureReason::AUTHENTICATION_ERROR,
                    );
            }
            BleInitiatorFailureType::GattConnectionError => {
                self.num_gatt_failures += 1;
                if self.num_gatt_failures == MAX_GATT_CONNECTION_ATTEMPTS_PER_DEVICE {
                    self.ble_base
                        .base()
                        .stop_request_due_to_connection_failures(
                            ConnectionAttemptFailureReason::GATT_CONNECTION_ERROR,
                        );
                }
            }
            BleInitiatorFailureType::InterruptedByHigherPriorityConnectionAttempt => {
                // This failure was not due to an actual failure to connect, so
                // there is nothing extra to do.
            }
            BleInitiatorFailureType::TimeoutContactingRemoteDevice => {
                self.num_empty_scan_failures += 1;
                if self.num_empty_scan_failures == MAX_EMPTY_SCANS_PER_DEVICE {
                    self.ble_base
                        .base()
                        .stop_request_due_to_connection_failures(
                            ConnectionAttemptFailureReason::TIMEOUT_FINDING_DEVICE,
                        );
                }
            }
            BleInitiatorFailureType::CouldNotGenerateAdvertisement => {
                // Valid BeaconSeeds are required for generating BLE
                // advertisements and scan filters.
                self.ble_base
                    .base()
                    .stop_request_due_to_connection_failures(
                        ConnectionAttemptFailureReason::COULD_NOT_GENERATE_ADVERTISEMENT,
                    );
            }
        }
    }
}

/// `PendingBleInitiatorConnectionRequest::Factory::CreateInstance`: the test
/// factory replaces [`Factory::create`] with it.
pub trait CreateInstance {
    /// Makes the request that [`Factory::create`] returns.
    fn create_instance(
        &self,
        client_connection_parameters: Box<ClientConnectionParametersImpl>,
        connection_priority: ConnectionPriority,
        delegate: Weak<dyn PendingConnectionRequestDelegate>,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
    ) -> Box<dyn PendingConnectionRequest<BleInitiatorFailureType>>;
}

thread_local! {
    /// `Factory::test_factory_`. It is per thread, so that tests on several
    /// threads do not share it.
    static TEST_FACTORY: RefCell<Option<Rc<dyn CreateInstance>>> = const { RefCell::new(None) };
}

/// `PendingBleInitiatorConnectionRequest::Factory`.
pub struct Factory;

impl Factory {
    /// `Create`: the request from the test factory when one is set, else a new
    /// request.
    pub fn create(
        client_connection_parameters: Box<ClientConnectionParametersImpl>,
        connection_priority: ConnectionPriority,
        delegate: Weak<dyn PendingConnectionRequestDelegate>,
        bluetooth_adapter: Rc<dyn BluetoothAdapter>,
    ) -> Box<dyn PendingConnectionRequest<BleInitiatorFailureType>> {
        let test_factory = TEST_FACTORY.with(|factory| factory.borrow().clone());
        match test_factory {
            Some(factory) => factory.create_instance(
                client_connection_parameters,
                connection_priority,
                delegate,
                bluetooth_adapter,
            ),
            None => Box::new(PendingBleInitiatorConnectionRequest::new(
                client_connection_parameters,
                connection_priority,
                delegate,
                bluetooth_adapter,
            )),
        }
    }

    /// `SetFactoryForTesting`. `None` removes the test factory.
    pub fn set_factory_for_testing(test_factory: Option<Rc<dyn CreateInstance>>) {
        TEST_FACTORY.with(|factory| *factory.borrow_mut() = test_factory);
    }
}

#[cfg(test)]
mod tests;
