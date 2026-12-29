// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fakes of `serial_port_impl_unittest.cc`: the platform of the serial
//! handler, the operating system, the watchers and the mojo runtime.
//!
//! The data pipes are not faked: the tests use the `chromium-mojom` pipes, as
//! the C++ tests do. The watchers are faked, since there is no mojo signal
//! here. A test calls [`FakeWatcher::fire`] where the C++ watcher would run
//! its callback.
//!
//! Posted tasks run on the test's [`TaskQueue`], which the test drains with
//! `run_until_idle`, as the C++ fixture drains its run loop.

use std::cell::{Cell, RefCell};
use std::io;
use std::os::fd::OwnedFd;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, Receiver};
use chromium_mojom::services::device::public::mojom::serial::{
    SerialConnectionInfo, SerialHostControlSignals, SerialPort, SerialPortConnectionWatcher,
    SerialPortControlSignals, SerialPortFlushMode, SerialReceiveError, SerialSendError,
};
use services_on_device_model_s2::serial_io_handler::{
    open_file_on_thread_pool, File, Flavour, OpenFlags, PathOpenErrorCallback, SerialIoHandler,
    SerialIoPlatform, SerialOs, TaskRunner, OPEN_FILE_FLAGS,
};
use storage_browser_s1::file_path::FilePath;

use super::{MojoResult, PortRuntime, SimpleWatcher, WatchTarget};

/// The path of the fake port. It is not empty, since the handler checks that.
pub const PORT_PATH: &str = "/dev/fake-serial";

/// A task runner that posts to the test queue.
pub struct QueueRunner(pub TaskQueue);

impl TaskRunner for QueueRunner {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.0.post(task);
    }
}

/// `SerialOs` for the tests. A file is `/dev/null`, and the replies run on the
/// test queue.
pub struct FakeOs {
    queue: TaskQueue,
    /// `SimulateOpenFailure`.
    pub fail_open: Cell<bool>,
    /// How many files were closed.
    pub closed_files: Cell<u32>,
}

impl FakeOs {
    /// A new fake that posts its replies to `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            fail_open: Cell::new(false),
            closed_files: Cell::new(0),
        }
    }
}

impl SerialOs for FakeOs {
    fn open_file(&self, _port: &FilePath, flags: OpenFlags) -> io::Result<File> {
        assert_eq!(flags, OPEN_FILE_FLAGS, "the handler opens with its flags");
        if self.fail_open.get() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        File::open("/dev/null")
    }

    fn post_open_and_reply(&self, port: FilePath, reply: Box<dyn FnOnce(io::Result<File>)>) {
        let result = open_file_on_thread_pool(self, &port);
        self.queue.post(move || reply(result));
    }

    fn post_close_and_reply(&self, file: File, reply: Option<Box<dyn FnOnce()>>) {
        self.closed_files.set(self.closed_files.get() + 1);
        drop(file);
        if let Some(reply) = reply {
            self.queue.post(reply);
        }
    }

    fn permission_broker_open_path(
        &self,
        _path: &[u8],
        _on_opened: Rc<dyn Fn(OwnedFd)>,
        _on_error: PathOpenErrorCallback,
    ) {
        // The Linux handler does not open its port through the broker.
    }
}

/// The state of the platform of the fake handler, which the tests change.
#[derive(Default)]
pub struct FakePlatformState {
    /// `SimulateGetControlSignalsFailure`.
    pub fail_get_control_signals: Cell<bool>,
    /// `SimulateSetControlSignalsFailure`.
    pub fail_set_control_signals: Cell<bool>,
    /// The signals that `SetControlSignals` set last.
    pub output_signals: RefCell<Option<SerialHostControlSignals>>,
}

/// `FakeSerialIoHandler`'s platform. Reads and writes stay pending until they
/// are cancelled, and a cancel completes them with zero bytes, as the C++
/// fake does.
pub struct FakePlatform(pub Rc<FakePlatformState>);

impl SerialIoPlatform for FakePlatform {
    fn flush(&self, _handler: &Rc<SerialIoHandler>, _mode: SerialPortFlushMode) {}

    fn drain(&self, _handler: &Rc<SerialIoHandler>) {}

    fn get_control_signals(
        &self,
        _handler: &Rc<SerialIoHandler>,
    ) -> Option<SerialPortControlSignals> {
        if self.0.fail_get_control_signals.get() {
            return None;
        }
        Some(SerialPortControlSignals::default())
    }

    fn set_control_signals(
        &self,
        _handler: &Rc<SerialIoHandler>,
        control_signals: &SerialHostControlSignals,
    ) -> bool {
        if self.0.fail_set_control_signals.get() {
            return false;
        }
        *self.0.output_signals.borrow_mut() = Some(control_signals.clone());
        true
    }

    fn get_port_info(&self, _handler: &Rc<SerialIoHandler>) -> Option<SerialConnectionInfo> {
        Some(SerialConnectionInfo::default())
    }

    fn read_impl(&self, _handler: &Rc<SerialIoHandler>) {}

    fn write_impl(&self, _handler: &Rc<SerialIoHandler>) {}

    fn cancel_read_impl(&self, handler: &Rc<SerialIoHandler>) {
        handler.read_completed(0, SerialReceiveError::NONE);
    }

    fn cancel_write_impl(&self, handler: &Rc<SerialIoHandler>) {
        handler.write_completed(0, SerialSendError::NONE);
    }

    /// The C++ fake overrides `Open`, so its `ConfigurePortImpl` is not
    /// reached there. This handler runs `Open` of the base class, which calls
    /// it after the file is open, and the fake answers that it succeeded.
    fn configure_port_impl(&self, _handler: &Rc<SerialIoHandler>) -> bool {
        true
    }
}

/// The callback of a watcher, which gets the result of the watch.
type ResultCallback = Rc<dyn Fn(MojoResult)>;

/// A watcher that the test drives. It runs the callback only when the test
/// calls [`FakeWatcher::fire`], and only while it is armed.
#[derive(Default)]
pub struct FakeWatcher {
    target: RefCell<Option<WatchTarget>>,
    callback: RefCell<Option<ResultCallback>>,
    armed: Cell<bool>,
}

impl FakeWatcher {
    /// The watcher is ready: the callback runs with `result`, and the watcher
    /// is disarmed, as a mojo watcher is after it runs.
    pub fn fire(&self, result: MojoResult) {
        assert!(self.armed.get(), "the watcher is not armed");
        self.armed.set(false);
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// Whether the watcher holds its pipe.
    pub fn holds_target(&self) -> bool {
        self.target.borrow().is_some()
    }
}

/// The watcher that the port holds. It shares a [`FakeWatcher`] with the test.
pub struct WatcherHandle(pub Rc<FakeWatcher>);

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
    pub queue: TaskQueue,
    watchers: RefCell<Vec<Rc<FakeWatcher>>>,
}

impl FakeRuntime {
    /// A runtime on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            watchers: RefCell::new(Vec::new()),
        }
    }

    /// The watcher that the port made at `index`.
    pub fn watcher(&self, index: usize) -> Rc<FakeWatcher> {
        self.watchers
            .borrow()
            .get(index)
            .cloned()
            .expect("the port made that watcher")
    }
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

/// The client of the watcher remote. The C++ test's watcher has no methods.
pub struct FakeConnectionWatcher;

impl SerialPortConnectionWatcher for FakeConnectionWatcher {}

/// Everything one test needs: the queue, the runtime, the operating system
/// and the platform.
pub struct Fixture {
    pub queue: TaskQueue,
    pub runtime: Rc<FakeRuntime>,
    pub os: Rc<FakeOs>,
    pub platform: Rc<FakePlatformState>,
}

impl Fixture {
    /// A new fixture with an empty queue.
    pub fn new() -> Self {
        let queue = TaskQueue::default();
        Self {
            runtime: Rc::new(FakeRuntime::new(queue.clone())),
            os: Rc::new(FakeOs::new(queue.clone())),
            platform: Rc::new(FakePlatformState::default()),
            queue,
        }
    }

    /// Runs the posted tasks until none is left.
    pub fn run(&self) {
        self.queue.run_until_idle();
    }

    /// A serial handler on the Linux path, with the fake platform.
    pub fn handler(&self) -> Rc<SerialIoHandler> {
        SerialIoHandler::new(
            FilePath::from_utf8_unsafe(PORT_PATH),
            Flavour::Linux,
            Rc::new(QueueRunner(self.queue.clone())),
            Rc::new(QueueRunner(self.queue.clone())),
            self.os.clone(),
            Box::new(FakePlatform(self.platform.clone())),
        )
    }

    /// A pair of mojo ends for the watcher of a port, with the test's end kept
    /// open. The test learns that the port closed it through the flag.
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
}

/// The watcher pipe of a test. `remote` goes to the port, and `receiver` stays
/// with the test. `closed` is set when the port has dropped its end.
pub struct WatcherPipe {
    pub remote: Option<bindings::PendingRemote<dyn SerialPortConnectionWatcher>>,
    /// The end that the test keeps. Dropping it closes the pipe.
    pub _receiver: Receiver<dyn SerialPortConnectionWatcher>,
    pub closed: Rc<Cell<bool>>,
}

/// A port that opened, with the remote the client holds.
pub struct OpenedPort {
    pub remote: bindings::Remote<dyn SerialPort>,
    pub watcher: WatcherPipe,
}

/// Opens a port on `io` through `SerialPortImpl::open`, as the C++ fixture's
/// `CreatePort` does, and runs the queue until it is open.
pub fn create_port(fixture: &Fixture, io: Rc<SerialIoHandler>) -> OpenedPort {
    let mut watcher = fixture.watcher_pipe();
    let opened: Rc<RefCell<Option<bindings::Remote<dyn SerialPort>>>> = Rc::new(RefCell::new(None));
    let slot = opened.clone();
    super::SerialPortImpl::open(
        fixture.runtime.clone(),
        io,
        chromium_mojom::services::device::public::mojom::serial::SerialConnectionOptions::default(),
        None,
        watcher.remote.take(),
        Box::new(move |remote| {
            *slot.borrow_mut() = remote.map(bindings::PendingRemote::bind);
        }),
    );
    fixture.run();
    let remote = opened.borrow_mut().take();
    OpenedPort {
        remote: remote.expect("the port opened"),
        watcher,
    }
}
