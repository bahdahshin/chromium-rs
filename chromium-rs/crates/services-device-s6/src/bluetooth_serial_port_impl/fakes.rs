// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fakes of `bluetooth_serial_port_impl_unittest.cc`: the adapter, the
//! device, the socket, the watchers and the mojo runtime.
//!
//! The data pipes are not faked: the tests use the `chromium-mojom` pipes, as
//! the C++ tests do. The watchers are faked, since there is no mojo signal
//! here. [`Fixture::settle`] runs the posted tasks, and then runs each armed
//! watcher whose pipe is ready. That is what the mojo watchers do between two
//! messages of a test. Each remote call of a test is followed by a `settle`.
//!
//! The socket runs its calls as the C++ `MockBluetoothSocket` does when the
//! test has set an action for it. A call with no action is held, and the test
//! runs its callbacks later with [`FakeSocket::take_held_receive`] and
//! [`FakeSocket::take_held_send`].

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, DataPipeError, PendingRemote, Receiver};
use chromium_mojom::services::device::public::mojom::serial::{
    SerialConnectionOptions, SerialPort, SerialPortClient, SerialPortConnectionWatcher,
    SerialReceiveError, SerialSendError,
};
use device_bluetooth_s1::bluetooth_socket::{
    AcceptCompletionCallback, BluetoothSocket, ErrorCompletionCallback, ErrorReason,
    ReceiveCompletionCallback, ReceiveErrorCompletionCallback, SendCompletionCallback,
};
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use net_base_s4::io_buffer::{IOBuffer, VectorIOBuffer};
use services_device_s1::bluetooth_utils::get_serial_port_profile_uuid;
use services_device_s4::serial_port_impl::{
    DataPipeWriter, MojoResult, PortRuntime, ProducerPipe, SimpleWatcher, WatchTarget,
};

use super::{
    BluetoothAdapter, BluetoothDevice, BluetoothSerialPortImpl, OpenCallback, OpenParams,
    OPEN_SOCKET_RESULT_HISTOGRAM,
};

/// The address of the fake device, which the adapter has.
pub const DEVICE_ADDRESS: &str = "00:00:00:00:00:00";

/// What the socket does with a receive.
pub enum ReceiveAction {
    /// The receive completes at once with these bytes.
    Data(Vec<u8>),
    /// The receive fails at once with this reason.
    Fail(ErrorReason),
    /// The callbacks are kept, for the test to run.
    Hold,
}

/// What the socket does with a send.
pub enum SendAction {
    /// The send completes at once, with the size it was asked for.
    Complete,
    /// The send is kept, for the test to run.
    Hold,
}

/// A receive whose callbacks the test runs.
pub struct HeldReceive {
    pub success: ReceiveCompletionCallback,
}

/// A send whose callbacks the test runs.
pub struct HeldSend {
    pub success: SendCompletionCallback,
}

/// `MockBluetoothSocket`. The calls are recorded, and their actions are
/// scripted in order. A receive with no action left is held.
#[derive(Default)]
pub struct FakeSocket {
    pub receive_script: RefCell<VecDeque<ReceiveAction>>,
    pub send_script: RefCell<VecDeque<SendAction>>,
    /// The buffer size of each receive.
    pub receive_sizes: RefCell<Vec<i32>>,
    /// The bytes and the size of each send.
    pub sent: RefCell<Vec<(Vec<u8>, i32)>>,
    pub disconnects: Cell<u32>,
    held_receives: RefCell<VecDeque<HeldReceive>>,
    held_sends: RefCell<VecDeque<HeldSend>>,
}

impl FakeSocket {
    /// The oldest receive that was held.
    pub fn take_held_receive(&self) -> HeldReceive {
        let held = self.held_receives.borrow_mut().pop_front();
        held.expect("a receive was held")
    }

    /// The oldest send that was held.
    pub fn take_held_send(&self) -> HeldSend {
        let held = self.held_sends.borrow_mut().pop_front();
        held.expect("a send was held")
    }

    /// Whether a receive is held.
    pub fn has_held_receive(&self) -> bool {
        !self.held_receives.borrow().is_empty()
    }
}

impl BluetoothSocket for FakeSocket {
    fn disconnect(&self, success_callback: Box<dyn FnOnce()>) {
        self.disconnects.set(self.disconnects.get() + 1);
        success_callback();
    }

    fn receive(
        &self,
        buffer_size: i32,
        success_callback: ReceiveCompletionCallback,
        error_callback: ReceiveErrorCompletionCallback,
    ) {
        self.receive_sizes.borrow_mut().push(buffer_size);
        let action = self.receive_script.borrow_mut().pop_front();
        match action.unwrap_or(ReceiveAction::Hold) {
            ReceiveAction::Data(bytes) => {
                let size = i32::try_from(bytes.len()).unwrap_or(0);
                success_callback(size, Rc::new(VectorIOBuffer::new(bytes)));
            }
            ReceiveAction::Fail(reason) => error_callback(reason, "Error"),
            ReceiveAction::Hold => {
                drop(error_callback);
                self.held_receives.borrow_mut().push_back(HeldReceive {
                    success: success_callback,
                });
            }
        }
    }

    fn send(
        &self,
        buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        success_callback: SendCompletionCallback,
        error_callback: ErrorCompletionCallback,
    ) {
        self.sent
            .borrow_mut()
            .push((buffer.span().to_vec(), buffer_size));
        let action = self.send_script.borrow_mut().pop_front();
        match action.unwrap_or(SendAction::Hold) {
            SendAction::Complete => success_callback(buffer_size),
            SendAction::Hold => {
                drop(error_callback);
                self.held_sends.borrow_mut().push_back(HeldSend {
                    success: success_callback,
                });
            }
        }
    }

    /// The port never accepts a connection, so the fake ignores the call.
    fn accept(
        &self,
        _success_callback: AcceptCompletionCallback,
        _error_callback: ErrorCompletionCallback,
    ) {
    }
}

/// What the device does with a connect request.
#[derive(Clone)]
pub enum ConnectAction {
    /// The connection succeeds with this socket.
    Socket(Rc<FakeSocket>),
    /// The connection fails with this message.
    Fail(&'static str),
}

/// The device at [`DEVICE_ADDRESS`]. It answers `ConnectToService` at once.
pub struct FakeDevice {
    pub connect: RefCell<ConnectAction>,
    pub connects: Cell<u32>,
}

impl BluetoothDevice for FakeDevice {
    fn connect_to_service(
        &self,
        service_class_id: &BluetoothUuid,
        callback: Box<dyn FnOnce(Rc<dyn BluetoothSocket>)>,
        error_callback: Box<dyn FnOnce(&str)>,
    ) {
        self.connects.set(self.connects.get() + 1);
        assert!(
            service_class_id == get_serial_port_profile_uuid(),
            "the serial port profile is requested"
        );
        let action = self.connect.borrow().clone();
        match action {
            ConnectAction::Socket(socket) => {
                let socket: Rc<dyn BluetoothSocket> = socket;
                callback(socket);
            }
            ConnectAction::Fail(message) => error_callback(message),
        }
    }
}

/// The adapter of the tests. It has the one device.
pub struct FakeAdapter {
    pub device: Rc<FakeDevice>,
    pub get_device_calls: Cell<u32>,
}

impl BluetoothAdapter for FakeAdapter {
    fn get_device(&self, address: &str) -> Option<Rc<dyn BluetoothDevice>> {
        self.get_device_calls.set(self.get_device_calls.get() + 1);
        if address == DEVICE_ADDRESS {
            let device: Rc<dyn BluetoothDevice> = self.device.clone();
            Some(device)
        } else {
            None
        }
    }
}

/// The callback of a watcher, which gets the result that it notifies.
type ResultCallback = Rc<dyn Fn(MojoResult)>;

/// A watcher that the runtime made. The port sets its target and its callback,
/// and [`Fixture::settle`] runs the callback when the target is ready.
#[derive(Default)]
pub struct FakeWatcher {
    target: RefCell<Option<WatchTarget>>,
    callback: RefCell<Option<ResultCallback>>,
    armed: Cell<bool>,
}

impl FakeWatcher {
    /// The result that the watcher would notify, if it is armed and its pipe
    /// is ready. A ready pipe is one that can be read or written, or whose
    /// other end is closed.
    fn ready(&self) -> Option<MojoResult> {
        if !self.armed.get() {
            return None;
        }
        let target = self.target.borrow();
        let outcome = match target.as_ref()? {
            WatchTarget::Reader(reader) => reader.begin_read().map(drop),
            WatchTarget::Writer(writer) => writer.begin_write().map(drop),
        };
        match outcome {
            Ok(()) => Some(MojoResult::Ok),
            Err(DataPipeError::ShouldWait) => None,
            Err(error) => Some(MojoResult::from(error)),
        }
    }

    /// The watcher notifies `result`, and it is disarmed, as a mojo watcher is
    /// after it notifies.
    fn fire(&self, result: MojoResult) {
        assert!(self.armed.get(), "the watcher is not armed");
        self.armed.set(false);
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            callback(result);
        }
    }
}

/// The watcher that the port holds. It shares a [`FakeWatcher`] with the
/// runtime.
pub struct WatcherHandle(Rc<FakeWatcher>);

impl SimpleWatcher for WatcherHandle {
    fn watch(&self, target: WatchTarget, callback: ResultCallback) {
        *self.0.target.borrow_mut() = Some(target);
        *self.0.callback.borrow_mut() = Some(callback);
    }

    fn arm_or_notify(&self) {
        self.0.armed.set(true);
    }

    fn cancel(&self) {
        self.0.armed.set(false);
        let target = self.0.target.borrow_mut().take();
        drop(target);
        let callback = self.0.callback.borrow_mut().take();
        drop(callback);
    }
}

/// The runtime of the tests. It keeps the watchers in the order that the port
/// makes them: the input watcher first, then the output watcher.
pub struct FakeRuntime {
    queue: TaskQueue,
    watchers: RefCell<Vec<Rc<FakeWatcher>>>,
}

impl PortRuntime for FakeRuntime {
    fn new_watcher(&self) -> Box<dyn SimpleWatcher> {
        let watcher = Rc::new(FakeWatcher::default());
        self.watchers.borrow_mut().push(watcher.clone());
        Box::new(WatcherHandle(watcher))
    }

    fn task_queue(&self) -> TaskQueue {
        self.queue.clone()
    }
}

/// The client of the port. The tests do not check the errors it gets.
pub struct FakeClient;

impl SerialPortClient for FakeClient {
    fn on_read_error(&self, _error: SerialReceiveError) {}

    fn on_send_error(&self, _error: SerialSendError) {}
}

/// The connection watcher of the tests, which has no methods.
pub struct FakeConnectionWatcher;

impl SerialPortConnectionWatcher for FakeConnectionWatcher {}

/// The watcher pipe of a test. `remote` goes to the port, and `_receiver` stays
/// with the test. `closed` is set when the port has dropped its end.
pub struct WatcherPipe {
    pub remote: Option<PendingRemote<dyn SerialPortConnectionWatcher>>,
    _receiver: Receiver<dyn SerialPortConnectionWatcher>,
    pub closed: Rc<Cell<bool>>,
}

/// Everything one test needs.
pub struct Fixture {
    pub queue: TaskQueue,
    pub runtime: Rc<FakeRuntime>,
    pub histograms: Histograms,
    pub socket: Rc<FakeSocket>,
    pub device: Rc<FakeDevice>,
    pub adapter: Rc<FakeAdapter>,
}

impl Fixture {
    /// A new fixture. The device connects to the socket of the fixture.
    pub fn new() -> Self {
        let queue = TaskQueue::default();
        let socket = Rc::new(FakeSocket::default());
        let device = Rc::new(FakeDevice {
            connect: RefCell::new(ConnectAction::Socket(socket.clone())),
            connects: Cell::new(0),
        });
        let adapter = Rc::new(FakeAdapter {
            device: device.clone(),
            get_device_calls: Cell::new(0),
        });
        Self {
            runtime: Rc::new(FakeRuntime {
                queue: queue.clone(),
                watchers: RefCell::new(Vec::new()),
            }),
            queue,
            histograms: Histograms::default(),
            socket,
            device,
            adapter,
        }
    }

    /// Runs the posted tasks, and the watchers that are ready, until neither
    /// does anything.
    pub fn settle(&self) {
        for _ in 0..10_000 {
            self.queue.run_until_idle();
            let watchers = self.runtime.watchers.borrow().clone();
            let mut fired = false;
            for watcher in &watchers {
                if let Some(result) = watcher.ready() {
                    watcher.fire(result);
                    fired = true;
                }
            }
            if !fired {
                return;
            }
        }
        panic!("the port does not settle");
    }

    /// The watcher pipe of a test.
    pub fn watcher_pipe(&self) -> WatcherPipe {
        let (remote, pending_receiver) =
            bindings::pipe::<dyn SerialPortConnectionWatcher>(&self.queue);
        let receiver = pending_receiver.bind(Rc::new(FakeConnectionWatcher));
        let closed = Rc::new(Cell::new(false));
        let flag = closed.clone();
        receiver.set_disconnect_handler(move || flag.set(true));
        WatcherPipe {
            remote: Some(remote),
            _receiver: receiver,
            closed,
        }
    }

    /// The histogram samples of `OpenSocketResult`.
    pub fn open_socket_results(&self) -> Vec<i64> {
        self.histograms.samples(OPEN_SOCKET_RESULT_HISTOGRAM)
    }
}

/// A port that opened, with the remote the client holds.
pub struct OpenedPort {
    pub remote: bindings::Remote<dyn SerialPort>,
    pub watcher: WatcherPipe,
    /// The end of the client pipe that the test keeps.
    pub client: Receiver<dyn SerialPortClient>,
}

/// Opens a port through `BluetoothSerialPortImpl::open`, as the C++ fixture's
/// `CreatePort` does, and runs the queue until it is open. The callback gets
/// the remote, which the test binds.
pub fn create_port(fixture: &Fixture) -> OpenedPort {
    let mut watcher = fixture.watcher_pipe();
    let watcher_remote = watcher.remote.take();
    let (client_remote, client_receiver) = client_pipe(fixture);
    let opened: Rc<RefCell<Option<bindings::Remote<dyn SerialPort>>>> = Rc::new(RefCell::new(None));
    let slot = opened.clone();
    BluetoothSerialPortImpl::open(
        fixture.runtime.clone(),
        fixture.histograms.clone(),
        OpenParams {
            adapter: fixture.adapter.clone(),
            address: DEVICE_ADDRESS.to_owned(),
            service_class_id: get_serial_port_profile_uuid().clone(),
            options: SerialConnectionOptions::default(),
            client: Some(client_remote),
            watcher: watcher_remote,
        },
        open_callback(slot),
    );
    fixture.settle();
    assert_eq!(fixture.open_socket_results(), vec![1]);
    let remote = opened.borrow_mut().take();
    OpenedPort {
        remote: remote.expect("the port opened"),
        watcher,
        client: client_receiver,
    }
}

/// The client pipe of a test, and the end that the test keeps.
pub fn client_pipe(
    fixture: &Fixture,
) -> (
    PendingRemote<dyn SerialPortClient>,
    Receiver<dyn SerialPortClient>,
) {
    let (remote, pending_receiver) = bindings::pipe::<dyn SerialPortClient>(&fixture.queue);
    let receiver = pending_receiver.bind(Rc::new(FakeClient));
    (remote, receiver)
}

/// The open callback that stores the remote of the port.
fn open_callback(slot: Rc<RefCell<Option<bindings::Remote<dyn SerialPort>>>>) -> OpenCallback {
    Box::new(move |remote| {
        *slot.borrow_mut() = remote.map(PendingRemote::bind);
    })
}

/// An output pipe with room for `capacity` bytes. The tests use it for the
/// free space that `chromium-mojom` does not report: once `capacity` bytes have
/// been written, the pipe is full, and `begin_write` waits. The bytes go to the
/// `chromium-mojom` pipe through [`ProducerPipe`], as in the port.
pub struct CappedWriter {
    inner: ProducerPipe,
    capacity: usize,
    written: Cell<usize>,
}

impl CappedWriter {
    /// A writer on `producer`, whose pipe holds `capacity` bytes.
    pub fn new(producer: bindings::DataPipeProducer, capacity: usize) -> Self {
        Self {
            inner: ProducerPipe::new(producer),
            capacity,
            written: Cell::new(0),
        }
    }
}

impl DataPipeWriter for CappedWriter {
    fn begin_write(&self) -> Result<Vec<u8>, DataPipeError> {
        if self.written.get() >= self.capacity {
            return Err(DataPipeError::ShouldWait);
        }
        self.inner.begin_write()
    }

    fn end_write(&self, data: &[u8]) {
        self.written.set(self.written.get() + data.len());
        self.inner.end_write(data);
    }
}
