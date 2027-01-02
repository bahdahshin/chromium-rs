// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/ble_synchronizer_base.h` and
//! `.cc`.
//!
//! The Bluetooth types (`device::BluetoothAdvertisement::Data`, the callbacks
//! and the discovery session) are not taken from the `device-bluetooth` crates
//! here: they are associated types of [`BleSynchronizerTypes`], which the
//! subclass chooses. This base only queues the commands.
//!
//! The C++ class is a base class with a pure virtual `ProcessQueue`, and the
//! queue itself is in the base. Here the queue is the one thing the subclass
//! stores, through [`BleSynchronizerBase::command_queue`], and the trait's
//! default methods are the base's methods.

use std::collections::VecDeque;

/// The Bluetooth types that the commands carry.
pub trait BleSynchronizerTypes {
    /// `device::BluetoothAdvertisement::Data`.
    type AdvertisementData;
    /// `device::BluetoothAdvertisement`, as a shared pointer.
    type Advertisement;
    /// `device::BluetoothAdapter::CreateAdvertisementCallback`.
    type CreateAdvertisementCallback;
    /// `device::BluetoothAdapter::AdvertisementErrorCallback`.
    type AdvertisementErrorCallback;
    /// `device::BluetoothAdvertisement::SuccessCallback`.
    type AdvertisementSuccessCallback;
    /// `device::BluetoothAdvertisement::ErrorCallback`.
    type AdvertisementErrorHandler;
    /// `device::BluetoothAdapter::DiscoverySessionCallback`.
    type DiscoverySessionCallback;
    /// `device::BluetoothAdapter::ErrorCallback`.
    type AdapterErrorCallback;
    /// `base::WeakPtr<device::BluetoothDiscoverySession>`.
    type DiscoverySession;
    /// `device::BluetoothDiscoverySession::ErrorCallback`.
    type DiscoverySessionErrorCallback;
}

/// `BleSynchronizerBase::RegisterArgs`.
pub struct RegisterArgs<T: BleSynchronizerTypes> {
    /// The data to advertise.
    pub advertisement_data: T::AdvertisementData,
    /// Invoked with the new advertisement.
    pub callback: T::CreateAdvertisementCallback,
    /// Invoked on failure.
    pub error_callback: T::AdvertisementErrorCallback,
}

/// `BleSynchronizerBase::UnregisterArgs`.
pub struct UnregisterArgs<T: BleSynchronizerTypes> {
    /// The advertisement to unregister.
    pub advertisement: T::Advertisement,
    /// Invoked on success.
    pub callback: T::AdvertisementSuccessCallback,
    /// Invoked on failure.
    pub error_callback: T::AdvertisementErrorHandler,
}

/// `BleSynchronizerBase::StartDiscoveryArgs`.
pub struct StartDiscoveryArgs<T: BleSynchronizerTypes> {
    /// Invoked with the discovery session.
    pub callback: T::DiscoverySessionCallback,
    /// Invoked on failure.
    pub error_callback: T::AdapterErrorCallback,
}

/// `BleSynchronizerBase::StopDiscoveryArgs`.
pub struct StopDiscoveryArgs<T: BleSynchronizerTypes> {
    /// The session to stop.
    pub discovery_session: T::DiscoverySession,
    /// Invoked on success.
    pub callback: Box<dyn FnOnce()>,
    /// Invoked on failure.
    pub error_callback: T::DiscoverySessionErrorCallback,
}

/// `BleSynchronizerBase::CommandType` with its arguments. Exactly one of the
/// argument sets is present, as in the C++ `Command`.
pub enum Command<T: BleSynchronizerTypes> {
    /// `REGISTER_ADVERTISEMENT`.
    RegisterAdvertisement(Box<RegisterArgs<T>>),
    /// `UNREGISTER_ADVERTISEMENT`.
    UnregisterAdvertisement(Box<UnregisterArgs<T>>),
    /// `START_DISCOVERY`.
    StartDiscovery(Box<StartDiscoveryArgs<T>>),
    /// `STOP_DISCOVERY`.
    StopDiscovery(Box<StopDiscoveryArgs<T>>),
}

impl<T: BleSynchronizerTypes> Command<T> {
    /// The `command_type` of this command.
    pub fn command_type(&self) -> CommandType {
        match self {
            Command::RegisterAdvertisement(_) => CommandType::RegisterAdvertisement,
            Command::UnregisterAdvertisement(_) => CommandType::UnregisterAdvertisement,
            Command::StartDiscovery(_) => CommandType::StartDiscovery,
            Command::StopDiscovery(_) => CommandType::StopDiscovery,
        }
    }
}

/// `BleSynchronizerBase::CommandType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandType {
    /// `REGISTER_ADVERTISEMENT`.
    RegisterAdvertisement,
    /// `UNREGISTER_ADVERTISEMENT`.
    UnregisterAdvertisement,
    /// `START_DISCOVERY`.
    StartDiscovery,
    /// `STOP_DISCOVERY`.
    StopDiscovery,
}

/// `secure_channel::BleSynchronizerBase`: the queue of Bluetooth operations,
/// which a subclass processes in `process_queue`.
pub trait BleSynchronizerBase<T: BleSynchronizerTypes> {
    /// The queue, which the subclass stores.
    fn command_queue(&mut self) -> &mut VecDeque<Command<T>>;

    /// `ProcessQueue`: the subclass runs the queued commands.
    fn process_queue(&mut self);

    /// `RegisterAdvertisement`: queues the command and processes the queue.
    fn register_advertisement(
        &mut self,
        advertisement_data: T::AdvertisementData,
        callback: T::CreateAdvertisementCallback,
        error_callback: T::AdvertisementErrorCallback,
    ) {
        self.command_queue()
            .push_back(Command::RegisterAdvertisement(Box::new(RegisterArgs {
                advertisement_data,
                callback,
                error_callback,
            })));
        self.process_queue();
    }

    /// `UnregisterAdvertisement`: queues the command and processes the queue.
    fn unregister_advertisement(
        &mut self,
        advertisement: T::Advertisement,
        callback: T::AdvertisementSuccessCallback,
        error_callback: T::AdvertisementErrorHandler,
    ) {
        self.command_queue()
            .push_back(Command::UnregisterAdvertisement(Box::new(UnregisterArgs {
                advertisement,
                callback,
                error_callback,
            })));
        self.process_queue();
    }

    /// `StartDiscoverySession`: queues the command and processes the queue.
    fn start_discovery_session(
        &mut self,
        callback: T::DiscoverySessionCallback,
        error_callback: T::AdapterErrorCallback,
    ) {
        self.command_queue()
            .push_back(Command::StartDiscovery(Box::new(StartDiscoveryArgs {
                callback,
                error_callback,
            })));
        self.process_queue();
    }

    /// `StopDiscoverySession`: queues the command and processes the queue.
    fn stop_discovery_session(
        &mut self,
        discovery_session: T::DiscoverySession,
        callback: Box<dyn FnOnce()>,
        error_callback: T::DiscoverySessionErrorCallback,
    ) {
        self.command_queue()
            .push_back(Command::StopDiscovery(Box::new(StopDiscoveryArgs {
                discovery_session,
                callback,
                error_callback,
            })));
        self.process_queue();
    }
}
