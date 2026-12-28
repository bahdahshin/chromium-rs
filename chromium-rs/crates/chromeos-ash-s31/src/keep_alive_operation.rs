// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/keep_alive_operation.{h,cc}`.
//!
//! [`KeepAliveOperation`] sends a keep-alive message to a tether host and receives
//! an update about the host's status. The C++ class derives from
//! `MessageTransferOperation`. Here it holds one, and dereferences to it, so the
//! base class methods can still be called. The callbacks of the base class are the
//! [`MessageTransferHooks`] of a private hooks object, which shares the state of the
//! operation.
//!
//! The C++ `UMA_HISTOGRAM_TIMES` writes to a global histogram. Here the histograms
//! are passed in, and the clock and the task queue are passed in too.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::ops::Deref;
use std::rc::Rc;

use chromeos_ash_s11::default_clock::DefaultClock;
use chromeos_ash_s11::tether::message_transfer_operation::{
    MessageTransferHooks, MessageTransferOperation,
};
use chromeos_ash_s9::tether::host_connection::{
    ConnectionPriority, Factory as HostConnectionFactory,
};
use chromeos_ash_s9::tether::message_wrapper::{MessageWrapper, WrappedProto};
use chromeos_ash_s9::tether::tether_host::{PresenceDevice, TetherHost};
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time};
use chromium_proto::chromeos::ash::components::tether::proto::tether::{
    DeviceStatus, KeepAliveTickle, MessageType,
};

/// The name of the histogram of the duration of a keep-alive tickle response.
pub const KEEP_ALIVE_TICKLE_RESPONSE_DURATION_HISTOGRAM: &str =
    "InstantTethering.Performance.KeepAliveTickleResponseDuration";

/// `KeepAliveOperation::Observer`.
pub trait KeepAliveObserver {
    /// `OnOperationFinished`. `device_status` is `Some` if the operation completed
    /// successfully, and `None` if it did not.
    fn on_operation_finished(&self, device_status: Option<DeviceStatus>);
}

/// `KeepAliveOperation::Factory::CreateInstance`: the factory that replaces the
/// default creation, for tests.
pub trait KeepAliveOperationFactory<P: PresenceDevice + 'static> {
    /// `CreateInstance`.
    fn create_instance(
        &self,
        tether_host: &TetherHost<P>,
        host_connection_factory: Rc<dyn HostConnectionFactory<P>>,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Rc<KeepAliveOperation<P>>;
}

thread_local! {
    // `Factory::factory_instance_`. It is per thread, and holds a
    // `Box<dyn KeepAliveOperationFactory<P>>` as `Rc<Box<..>>` for each presence
    // device type `P`, so that it can be read back by its type.
    static FACTORY_INSTANCE: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// The state of the operation that the hooks and the operation share.
struct KeepAliveState {
    clock: RefCell<Rc<dyn Clock>>,
    observer_list: ObserverList<dyn KeepAliveObserver>,
    // `device_status_`: the status of the last response, if one was received.
    device_status: RefCell<Option<DeviceStatus>>,
    // `keep_alive_tickle_request_start_time_`.
    keep_alive_tickle_request_start_time: Cell<Time>,
    histograms: Histograms,
}

/// The callbacks of [`KeepAliveOperation`], as the base class calls them.
struct KeepAliveHooks {
    state: Rc<KeepAliveState>,
}

impl<P: PresenceDevice + 'static> MessageTransferHooks<P> for KeepAliveHooks {
    fn message_type_for_connection(&self) -> MessageType {
        MessageType::KEEP_ALIVE_TICKLE
    }

    /// `OnDeviceAuthenticated`: sends the keep-alive tickle.
    fn on_device_authenticated(&self, operation: &MessageTransferOperation<P>) {
        let now = self.state.clock.borrow().now();
        self.state.keep_alive_tickle_request_start_time.set(now);
        operation.send_message(
            MessageWrapper::from(KeepAliveTickle::default()),
            Box::new(|| {}),
        );
    }

    fn on_message_received(
        &self,
        operation: &MessageTransferOperation<P>,
        message: MessageWrapper,
    ) {
        handle_message_received(&self.state, operation, message);
    }

    /// `OnOperationFinished`. The observers get a copy of the device status.
    fn on_operation_finished(&self, _operation: &MessageTransferOperation<P>) {
        // The status is copied before the observers run, so that they can use the
        // operation without a borrow of the status being held.
        let device_status = self.state.device_status.borrow().clone();
        self.state.observer_list.notify(|observer| {
            observer.on_operation_finished(device_status.clone());
        });
    }
}

/// `OnMessageReceived`. Only a keep-alive tickle response is used. Any other
/// message is ignored.
fn handle_message_received<P: PresenceDevice + 'static>(
    state: &KeepAliveState,
    operation: &MessageTransferOperation<P>,
    message: MessageWrapper,
) {
    if message.message_type() != MessageType::KEEP_ALIVE_TICKLE_RESPONSE {
        // If another type of message has been received, ignore it.
        return;
    }
    let WrappedProto::KeepAliveTickleResponse(response) = message.proto() else {
        return;
    };
    let device_status = response.device_status.clone().unwrap_or_default();
    *state.device_status.borrow_mut() = Some(device_status);

    let start_time = state.keep_alive_tickle_request_start_time.get();
    debug_assert!(!start_time.is_null());
    let now = state.clock.borrow().now();
    state.histograms.record(
        KEEP_ALIVE_TICKLE_RESPONSE_DURATION_HISTOGRAM,
        (now - start_time).in_millis(),
    );

    // Now that a response has been received, the device can be unregistered.
    operation.stop_operation();
}

/// `KeepAliveOperation`: sends a keep-alive tickle to a tether host, and reports
/// the device status that the response carries.
pub struct KeepAliveOperation<P: PresenceDevice + 'static> {
    operation: Rc<MessageTransferOperation<P>>,
    state: Rc<KeepAliveState>,
}

impl<P: PresenceDevice + 'static> KeepAliveOperation<P> {
    /// `KeepAliveOperation(tether_host, host_connection_factory)`. The clock is the
    /// default clock, which tests replace with [`Self::set_clock_for_test`].
    pub fn new(
        tether_host: TetherHost<P>,
        host_connection_factory: Rc<dyn HostConnectionFactory<P>>,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Rc<Self> {
        let state = Rc::new(KeepAliveState {
            clock: RefCell::new(Rc::new(DefaultClock)),
            observer_list: ObserverList::default(),
            device_status: RefCell::new(None),
            keep_alive_tickle_request_start_time: Cell::new(Time::default()),
            histograms,
        });
        let hooks = Rc::new(KeepAliveHooks {
            state: state.clone(),
        });
        let operation = MessageTransferOperation::new(
            tether_host,
            ConnectionPriority::Medium,
            host_connection_factory,
            hooks,
            task_queue,
        );
        Rc::new(Self { operation, state })
    }

    /// `Factory::Create`: the factory that tests set creates the instance, and
    /// otherwise the operation is made directly.
    pub fn create(
        tether_host: TetherHost<P>,
        host_connection_factory: Rc<dyn HostConnectionFactory<P>>,
        histograms: Histograms,
        task_queue: TaskQueue,
    ) -> Rc<Self> {
        let instance = FACTORY_INSTANCE.with(|instance| instance.borrow().clone());
        let factory = instance.and_then(|instance| {
            Rc::downcast::<Box<dyn KeepAliveOperationFactory<P>>>(instance).ok()
        });
        match factory {
            Some(factory) => factory.create_instance(
                &tether_host,
                host_connection_factory,
                histograms,
                task_queue,
            ),
            None => Self::new(tether_host, host_connection_factory, histograms, task_queue),
        }
    }

    /// `Factory::SetFactoryForTesting`. `None` clears the factory. The factory is
    /// per thread.
    pub fn set_factory_for_testing(factory: Option<Box<dyn KeepAliveOperationFactory<P>>>) {
        let instance: Option<Rc<dyn Any>> = factory.map(|factory| Rc::new(factory) as Rc<dyn Any>);
        FACTORY_INSTANCE.with(|cell| *cell.borrow_mut() = instance);
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn KeepAliveObserver>) {
        self.state.observer_list.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn KeepAliveObserver>) {
        self.state.observer_list.remove(observer);
    }

    /// `OnMessageReceived`: a message from the connection of the operation. The
    /// base class delivers each received message to the hooks, which call this.
    pub fn on_message_received(&self, message_wrapper: MessageWrapper) {
        handle_message_received(&self.state, &self.operation, message_wrapper);
    }

    /// `SetClockForTest`.
    pub fn set_clock_for_test(&self, clock_for_test: Rc<dyn Clock>) {
        *self.state.clock.borrow_mut() = clock_for_test;
    }
}

impl<P: PresenceDevice + 'static> Deref for KeepAliveOperation<P> {
    type Target = MessageTransferOperation<P>;

    fn deref(&self) -> &MessageTransferOperation<P> {
        &self.operation
    }
}

#[cfg(test)]
mod tests;
