// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/bluetooth_config/device_operation_handler.{h,cc}`.
//!
//! The virtual methods of the C++ class are the trait
//! [`DeviceOperationDelegate`], which the derived object implements. The
//! delegate is held as a `Weak`, so the derived object may own the handler.
//! The 15 second timer is the trait [`OperationTimer`]: its callback holds a
//! `Weak` to the handler.
//!
//! No `RefCell` borrow is held while a delegate method or a callback runs, so
//! they can call back into the handler. The BLUETOOTH_LOG lines are not
//! ported.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::rc::{Rc, Weak};

use chromeos_ash_s39::adapter_state_controller::{AdapterStateController, AdapterStateObserver};
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::chromeos::ash::services::bluetooth_config::public::mojom::cros_bluetooth_config::BluetoothSystemState;
use device_bluetooth_s1::bluetooth_common::BluetoothTransport;
use device_bluetooth_s4::bluetooth_device::ConnectErrorCode;

/// `DeviceOperationHandler::kOperationTimeout`: 15 seconds.
pub const OPERATION_TIMEOUT: TimeDelta = TimeDelta::from_secs(15);

/// `DeviceOperationHandler::OperationCallback`.
pub type OperationCallback = Box<dyn FnOnce(bool)>;

/// `DeviceOperationHandler::Operation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Connect,
    Disconnect,
    Forget,
}

impl fmt::Display for Operation {
    /// `operator<<` for `Operation`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Operation::Connect => "[Connect]",
            Operation::Disconnect => "[Disconnect]",
            Operation::Forget => "[Forget]",
        })
    }
}

/// `DeviceOperationHandler::PendingOperation`. The callback is `None` after it
/// has been taken out to run it.
pub struct PendingOperation {
    pub operation: Operation,
    pub device_id: Vec<u8>,
    pub transport_type: BluetoothTransport,
    pub callback: Option<OperationCallback>,
}

/// The virtual methods of `DeviceOperationHandler`, which the derived class
/// implements.
pub trait DeviceOperationDelegate {
    /// `PerformConnect()`.
    fn perform_connect(&self, device_id: &[u8]);

    /// `PerformDisconnect()`.
    fn perform_disconnect(&self, device_id: &[u8]);

    /// `PerformForget()`.
    fn perform_forget(&self, device_id: &[u8]);

    /// `HandleOperationTimeout()`.
    fn handle_operation_timeout(&self, operation: &PendingOperation);

    /// `FindDevice()`, reduced to what the handler uses from the device: its
    /// transport type. `None` if there is no such device.
    fn find_device_transport(&self, device_id: &[u8]) -> Option<BluetoothTransport>;

    /// `RecordUserInitiatedReconnectionMetrics()`.
    fn record_user_initiated_reconnection_metrics(
        &self,
        transport: BluetoothTransport,
        reconnection_attempt_start: Option<Time>,
        error_code: Option<ConnectErrorCode>,
    );

    /// `base::Time::Now()`.
    fn now(&self) -> Time;
}

/// The one-shot timer of `current_operation_timer_`.
pub trait OperationTimer {
    /// `Start()`: replaces a running timer, then runs `callback` after `delay`.
    fn start(&self, delay: TimeDelta, callback: Box<dyn FnOnce()>);

    /// `Stop()`.
    fn stop(&self);
}

/// The queue and the running operation.
#[derive(Default)]
struct QueueState {
    current_operation: Option<PendingOperation>,
    queue: VecDeque<PendingOperation>,
}

struct Inner {
    state: RefCell<QueueState>,
    delegate: Weak<dyn DeviceOperationDelegate>,
    timer: Box<dyn OperationTimer>,
    adapter_state_controller: Rc<dyn AdapterStateController>,
    adapter_observer: RefCell<Option<Rc<dyn AdapterStateObserver>>>,
}

/// `DeviceOperationHandler`.
pub struct DeviceOperationHandler {
    inner: Rc<Inner>,
}

/// Observes the adapter state. `OnAdapterStateChanged()` only logs in the C++,
/// so this does nothing else.
struct AdapterObserver;

impl AdapterStateObserver for AdapterObserver {
    fn on_adapter_state_changed(&self) {}
}

impl DeviceOperationHandler {
    /// The constructor. The handler observes `adapter_state_controller` until
    /// it is dropped.
    pub fn new(
        delegate: Weak<dyn DeviceOperationDelegate>,
        adapter_state_controller: Rc<dyn AdapterStateController>,
        timer: Box<dyn OperationTimer>,
    ) -> Self {
        let adapter_observer: Rc<dyn AdapterStateObserver> = Rc::new(AdapterObserver);
        adapter_state_controller.add_observer(&adapter_observer);
        let inner = Rc::new(Inner {
            state: RefCell::new(QueueState::default()),
            delegate,
            timer,
            adapter_state_controller,
            adapter_observer: RefCell::new(Some(adapter_observer)),
        });
        Self { inner }
    }

    /// `Connect()`.
    pub fn connect(&self, device_id: &[u8], callback: OperationCallback) {
        enqueue_operation(&self.inner, Operation::Connect, device_id, callback);
    }

    /// `Disconnect()`.
    pub fn disconnect(&self, device_id: &[u8], callback: OperationCallback) {
        enqueue_operation(&self.inner, Operation::Disconnect, device_id, callback);
    }

    /// `Forget()`.
    pub fn forget(&self, device_id: &[u8], callback: OperationCallback) {
        enqueue_operation(&self.inner, Operation::Forget, device_id, callback);
    }

    /// `HandleFinishedOperation()`: stops the timer, runs the callback of the
    /// running operation, and starts the next operation.
    pub fn handle_finished_operation(&self, success: bool) {
        handle_finished_operation(&self.inner, success);
    }

    /// `OnOperationTimeout()`, which the timer calls.
    pub fn on_operation_timeout(&self) {
        on_operation_timeout(&self.inner);
    }
}

impl Drop for DeviceOperationHandler {
    fn drop(&mut self) {
        // The observation ends with the handler, as `ScopedObservation` does.
        if let Some(observer) = self.inner.adapter_observer.borrow_mut().take() {
            self.inner
                .adapter_state_controller
                .remove_observer(&observer);
        }
    }
}

fn handle_finished_operation(inner: &Rc<Inner>, success: bool) {
    inner.timer.stop();
    // The callback runs while the operation is still the current one, as in the
    // C++. Take it out first so that no borrow is held while it runs.
    let callback = inner
        .state
        .borrow_mut()
        .current_operation
        .as_mut()
        .and_then(|operation| operation.callback.take());
    if let Some(callback) = callback {
        callback(success);
    }
    inner.state.borrow_mut().current_operation = None;
    process_queue(inner);
}

fn enqueue_operation(
    inner: &Rc<Inner>,
    operation: Operation,
    device_id: &[u8],
    callback: OperationCallback,
) {
    let transport_type = inner
        .delegate
        .upgrade()
        .and_then(|delegate| delegate.find_device_transport(device_id))
        .unwrap_or(BluetoothTransport::Invalid);
    inner.state.borrow_mut().queue.push_back(PendingOperation {
        operation,
        device_id: device_id.to_vec(),
        transport_type,
        callback: Some(callback),
    });
    process_queue(inner);
}

fn process_queue(inner: &Rc<Inner>) {
    if inner.state.borrow().current_operation.is_some() {
        return;
    }
    if inner.state.borrow().queue.is_empty() {
        return;
    }
    perform_next_operation(inner);
}

fn perform_next_operation(inner: &Rc<Inner>) {
    let next = {
        let mut state = inner.state.borrow_mut();
        let next = state.queue.pop_front();
        state.current_operation = next;
        state
            .current_operation
            .as_ref()
            .map(|operation| (operation.operation, operation.device_id.clone()))
    };
    let Some((operation, device_id)) = next else {
        return;
    };
    let delegate = inner.delegate.upgrade();

    if !is_bluetooth_enabled(inner) {
        if let Some(delegate) = &delegate {
            delegate.record_user_initiated_reconnection_metrics(
                BluetoothTransport::Invalid,
                delegate.now().into(),
                Some(ConnectErrorCode::Failed),
            );
        }
        handle_finished_operation(inner, false);
        return;
    }

    let weak_inner = Rc::downgrade(inner);
    inner.timer.start(
        OPERATION_TIMEOUT,
        Box::new(move || {
            if let Some(inner) = weak_inner.upgrade() {
                on_operation_timeout(&inner);
            }
        }),
    );

    let Some(delegate) = delegate else {
        return;
    };
    match operation {
        Operation::Connect => delegate.perform_connect(&device_id),
        Operation::Disconnect => delegate.perform_disconnect(&device_id),
        Operation::Forget => delegate.perform_forget(&device_id),
    }
}

fn on_operation_timeout(inner: &Rc<Inner>) {
    // The delegate gets a copy of the running operation without its callback.
    // The operation stays current while the delegate runs, as in the C++, so a
    // call back into the handler queues work. No borrow is held during the call.
    let snapshot = inner
        .state
        .borrow()
        .current_operation
        .as_ref()
        .map(|operation| PendingOperation {
            operation: operation.operation,
            device_id: operation.device_id.clone(),
            transport_type: operation.transport_type,
            callback: None,
        });
    let Some(snapshot) = snapshot else {
        debug_assert!(false, "timeout without a running operation");
        return;
    };
    if let Some(delegate) = inner.delegate.upgrade() {
        delegate.handle_operation_timeout(&snapshot);
    }
    handle_finished_operation(inner, false);
}

fn is_bluetooth_enabled(inner: &Rc<Inner>) -> bool {
    inner.adapter_state_controller.get_adapter_state() == BluetoothSystemState::kEnabled
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::ObserverList;
    use std::cell::Cell;

    struct FakeAdapter {
        state: Cell<BluetoothSystemState>,
        observers: ObserverList<dyn AdapterStateObserver>,
    }

    impl AdapterStateController for FakeAdapter {
        fn observers(&self) -> &ObserverList<dyn AdapterStateObserver> {
            &self.observers
        }
        fn get_adapter_state(&self) -> BluetoothSystemState {
            self.state.get()
        }
        fn set_bluetooth_enabled_state(&self, _enabled: bool) {}
    }

    #[derive(Default)]
    struct FakeTimer {
        started: RefCell<Vec<TimeDelta>>,
        stops: Cell<u32>,
        callback: RefCell<Option<Box<dyn FnOnce()>>>,
    }

    impl OperationTimer for FakeTimer {
        fn start(&self, delay: TimeDelta, callback: Box<dyn FnOnce()>) {
            self.started.borrow_mut().push(delay);
            *self.callback.borrow_mut() = Some(callback);
        }
        fn stop(&self) {
            self.stops.set(self.stops.get() + 1);
        }
    }

    #[derive(Default)]
    struct FakeDelegate {
        performed: RefCell<Vec<(Operation, Vec<u8>)>>,
        timeouts: RefCell<Vec<(Operation, Vec<u8>, BluetoothTransport)>>,
        metrics: RefCell<Vec<(BluetoothTransport, Option<ConnectErrorCode>)>>,
    }

    impl DeviceOperationDelegate for FakeDelegate {
        fn perform_connect(&self, device_id: &[u8]) {
            self.performed
                .borrow_mut()
                .push((Operation::Connect, device_id.to_vec()));
        }
        fn perform_disconnect(&self, device_id: &[u8]) {
            self.performed
                .borrow_mut()
                .push((Operation::Disconnect, device_id.to_vec()));
        }
        fn perform_forget(&self, device_id: &[u8]) {
            self.performed
                .borrow_mut()
                .push((Operation::Forget, device_id.to_vec()));
        }
        fn handle_operation_timeout(&self, operation: &PendingOperation) {
            self.timeouts.borrow_mut().push((
                operation.operation,
                operation.device_id.clone(),
                operation.transport_type,
            ));
        }
        fn find_device_transport(&self, device_id: &[u8]) -> Option<BluetoothTransport> {
            (device_id == b"classic").then_some(BluetoothTransport::Classic)
        }
        fn record_user_initiated_reconnection_metrics(
            &self,
            transport: BluetoothTransport,
            _reconnection_attempt_start: Option<Time>,
            error_code: Option<ConnectErrorCode>,
        ) {
            self.metrics.borrow_mut().push((transport, error_code));
        }
        fn now(&self) -> Time {
            Time::default()
        }
    }

    struct Fixture {
        delegate: Rc<FakeDelegate>,
        adapter: Rc<FakeAdapter>,
        timer: Rc<FakeTimer>,
        handler: DeviceOperationHandler,
    }

    /// `Timer` is shared with the test through an `Rc` wrapper, since the
    /// handler owns a `Box<dyn OperationTimer>`.
    struct SharedTimer(Rc<FakeTimer>);
    impl OperationTimer for SharedTimer {
        fn start(&self, delay: TimeDelta, callback: Box<dyn FnOnce()>) {
            self.0.start(delay, callback);
        }
        fn stop(&self) {
            self.0.stop();
        }
    }

    fn fixture(state: BluetoothSystemState) -> Fixture {
        let delegate = Rc::new(FakeDelegate::default());
        let adapter = Rc::new(FakeAdapter {
            state: Cell::new(state),
            observers: ObserverList::default(),
        });
        let timer = Rc::new(FakeTimer::default());
        let delegate_dyn: Rc<dyn DeviceOperationDelegate> = Rc::clone(&delegate) as _;
        let adapter_dyn: Rc<dyn AdapterStateController> = Rc::clone(&adapter) as _;
        let handler = DeviceOperationHandler::new(
            Rc::downgrade(&delegate_dyn),
            adapter_dyn,
            Box::new(SharedTimer(Rc::clone(&timer))),
        );
        Fixture {
            delegate,
            adapter,
            timer,
            handler,
        }
    }

    #[test]
    fn connect_runs_operation_and_callback() {
        let fixture = fixture(BluetoothSystemState::kEnabled);
        let results = Rc::new(RefCell::new(Vec::new()));
        let results_for_callback = Rc::clone(&results);
        fixture.handler.connect(
            b"classic",
            Box::new(move |success| results_for_callback.borrow_mut().push(success)),
        );
        assert_eq!(
            *fixture.delegate.performed.borrow(),
            vec![(Operation::Connect, b"classic".to_vec())]
        );
        assert_eq!(*fixture.timer.started.borrow(), vec![OPERATION_TIMEOUT]);
        assert!(results.borrow().is_empty());

        fixture.handler.handle_finished_operation(true);
        assert_eq!(*results.borrow(), vec![true]);
        assert_eq!(fixture.timer.stops.get(), 1);
        let _ = &fixture.adapter;
    }

    #[test]
    fn operations_run_one_at_a_time() {
        let fixture = fixture(BluetoothSystemState::kEnabled);
        fixture.handler.disconnect(b"a", Box::new(|_| {}));
        fixture.handler.forget(b"b", Box::new(|_| {}));
        assert_eq!(
            *fixture.delegate.performed.borrow(),
            vec![(Operation::Disconnect, b"a".to_vec())]
        );
        fixture.handler.handle_finished_operation(false);
        assert_eq!(
            *fixture.delegate.performed.borrow(),
            vec![
                (Operation::Disconnect, b"a".to_vec()),
                (Operation::Forget, b"b".to_vec()),
            ]
        );
    }

    #[test]
    fn disabled_bluetooth_fails_without_performing() {
        let fixture = fixture(BluetoothSystemState::kDisabled);
        let results = Rc::new(RefCell::new(Vec::new()));
        let results_for_callback = Rc::clone(&results);
        fixture.handler.connect(
            b"classic",
            Box::new(move |success| results_for_callback.borrow_mut().push(success)),
        );
        assert_eq!(*results.borrow(), vec![false]);
        assert!(fixture.delegate.performed.borrow().is_empty());
        assert_eq!(
            *fixture.delegate.metrics.borrow(),
            vec![(BluetoothTransport::Invalid, Some(ConnectErrorCode::Failed))]
        );
    }

    #[test]
    fn timeout_fails_the_operation() {
        let fixture = fixture(BluetoothSystemState::kEnabled);
        let results = Rc::new(RefCell::new(Vec::new()));
        let results_for_callback = Rc::clone(&results);
        fixture.handler.connect(
            b"classic",
            Box::new(move |success| results_for_callback.borrow_mut().push(success)),
        );
        let callback = fixture.timer.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
        assert_eq!(
            *fixture.delegate.timeouts.borrow(),
            vec![(
                Operation::Connect,
                b"classic".to_vec(),
                BluetoothTransport::Classic
            )]
        );
        assert_eq!(*results.borrow(), vec![false]);
        assert_eq!(fixture.timer.stops.get(), 1);
    }
}
