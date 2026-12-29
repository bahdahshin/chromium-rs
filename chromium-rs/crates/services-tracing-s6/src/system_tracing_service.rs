// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/system_tracing_service.{h,cc}`.
//!
//! The service is the browser side of a Mojo call: a sandboxed child asks for
//! a connected Unix socket to the Perfetto system tracing daemon, and gets the
//! socket back as a file, or an invalid file when the connection fails.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::os::fd::{IntoRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::task::{RemotePoster, TaskQueue};
use chromium_mojom::bindings::{pipe, Handle, PendingRemote, Receiver};
use chromium_mojom::mojo::public::mojom::base::file::File as MojoFile;
use chromium_mojom::services::tracing::public::mojom::system_tracing_service::SystemTracingService as SystemTracingServiceMojom;

/// The environment variable that overrides the producer socket name. Perfetto
/// reads it through `perfetto::GetProducerSocket()`.
pub const PRODUCER_SOCK_NAME_ENV: &str = "PERFETTO_PRODUCER_SOCK_NAME";

/// The size of `sockaddr_un::sun_path` on Linux (`UNIX_PATH_MAX`). No header
/// with this value is in the source tree, so the value was not compared.
const SUN_PATH_SIZE: usize = 108;

/// The reply of `OpenProducerSocket()`: `base::File`, or `None` when invalid.
pub type OpenProducerSocketCallback = Box<dyn FnOnce(Option<MojoFile>)>;

/// The test hook that `OpenProducerSocketForTesting()` runs before the reply.
pub type OnConnectCallback = Box<dyn FnOnce(bool)>;

/// `ProducerSocketConnector::ConnectSocket()`: connects to the Unix socket
/// named `name` and returns the connected socket.
///
/// The C++ names are rejected with `EINVAL` when the name does not fit into
/// `sun_path` with its terminating NUL, which is the check made here as well.
/// Other errors are the errors of the OS, returned unchanged.
pub fn connect_producer_socket(name: &str) -> io::Result<OwnedFd> {
    // The C++ checks `size() > sizeof(sun_path) - 1`.
    if name.len() > SUN_PATH_SIZE - 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "oversized producer socket name",
        ));
    }
    loop {
        match UnixStream::connect(name) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => return result.map(OwnedFd::from),
        }
    }
}

/// A task for a background thread.
pub type BackgroundTask = Box<dyn FnOnce() + Send>;

/// `base::ThreadPool` with `MayBlock()`: runs a task on a background thread. A
/// pool that has shut down drops the task.
pub type BackgroundRunner = Rc<dyn Fn(BackgroundTask)>;

/// A runner that starts a thread for each task.
pub fn thread_runner() -> BackgroundRunner {
    Rc::new(|task| {
        // Without a thread the task is dropped, as after a shutdown.
        let _ = std::thread::Builder::new()
            .name("producer-socket".to_owned())
            .spawn(task);
    })
}

/// `ProducerSocketConnector`: the callbacks of one request. They stay on the
/// calling thread, while the connection is made on a background thread.
struct ProducerSocketConnector {
    /// The Mojo callback.
    callback: Option<OpenProducerSocketCallback>,
    /// The callback for testing the `OnConnect()` event.
    on_connect_callback_for_testing: Option<OnConnectCallback>,
}

thread_local! {
    /// The connectors of this thread that wait for their socket. The entry is
    /// the reference that the reply task holds in C++.
    static PENDING_CONNECTORS: RefCell<HashMap<u64, ProducerSocketConnector>> =
        RefCell::new(HashMap::new());
}

/// The number of the next connector.
static NEXT_CONNECTOR: AtomicU64 = AtomicU64::new(0);

/// Sends the result of the background task to the calling thread. If the task
/// is dropped before it runs, the connector is destroyed there.
struct ConnectReply {
    poster: RemotePoster,
    connector: u64,
    result: Option<io::Result<OwnedFd>>,
}

impl ConnectReply {
    /// Sends `result`, when `self` is dropped.
    fn send(mut self, result: io::Result<OwnedFd>) {
        self.result = Some(result);
    }
}

impl Drop for ConnectReply {
    fn drop(&mut self) {
        let id = self.connector;
        let result = self.result.take();
        self.poster.post(move || {
            let connector = PENDING_CONNECTORS.with(|pending| pending.borrow_mut().remove(&id));
            if let (Some(mut connector), Some(result)) = (connector, result) {
                connector.on_connect_socket_result(result);
            }
        });
    }
}

impl ProducerSocketConnector {
    /// `Connect()`: connects on a background thread, and replies on `queue`.
    fn connect(self, socket_name: Option<String>, run: &BackgroundRunner, queue: &TaskQueue) {
        let id = NEXT_CONNECTOR.fetch_add(1, Ordering::Relaxed);
        PENDING_CONNECTORS.with(|pending| pending.borrow_mut().insert(id, self));
        let reply = ConnectReply {
            poster: queue.remote_poster(),
            connector: id,
            result: None,
        };
        run(Box::new(move || {
            let name = socket_name
                .unwrap_or_else(|| std::env::var(PRODUCER_SOCK_NAME_ENV).unwrap_or_default());
            reply.send(connect_producer_socket(&name));
        }));
    }

    /// `OnConnectSocketResult()` and `OnConnect()`.
    fn on_connect_socket_result(&mut self, result: io::Result<OwnedFd>) {
        // The test callback runs first.
        if let Some(on_connect) = self.on_connect_callback_for_testing.take() {
            on_connect(result.is_ok());
        }
        // Without a connection the reply is an invalid file, so that the child
        // retries. Else the ownership of the socket moves into the file.
        self.run_callback(result.ok().map(|fd| MojoFile {
            fd: Handle(u64::try_from(fd.into_raw_fd()).unwrap_or(u64::MAX)),
            r#async: false,
        }));
    }

    /// `RunCallback()`: does nothing after the first call.
    fn run_callback(&mut self, file: Option<MojoFile>) {
        if let Some(callback) = self.callback.take() {
            callback(file);
        }
    }
}

impl Drop for ProducerSocketConnector {
    /// Replies with an invalid file if there was no reply, for example because
    /// the thread pool has shut down.
    fn drop(&mut self) {
        self.run_callback(None);
    }
}

/// Browser-side implementation of `mojom::SystemTracingService`.
pub struct SystemTracingService {
    /// The socket name. `None` reads [`PRODUCER_SOCK_NAME_ENV`] at connect time,
    /// as `perfetto::GetProducerSocket()` does.
    producer_socket_name: Option<String>,
    /// The sequence of the service, where the callbacks run.
    queue: TaskQueue,
    background: BackgroundRunner,
    receiver: RefCell<Option<Receiver<dyn SystemTracingServiceMojom>>>,
}

impl SystemTracingService {
    /// `SystemTracingService::SystemTracingService()`. `queue` is the sequence
    /// of the caller. Connections are made on their own threads.
    pub fn new(queue: &TaskQueue) -> Self {
        Self::with_options(queue, None, thread_runner())
    }

    /// Same as [`SystemTracingService::new`], with a producer socket name in
    /// place of the environment variable, and with the runner for the
    /// connections. Tests use this, since the environment is global.
    pub fn with_options(
        queue: &TaskQueue,
        producer_socket_name: Option<String>,
        background: BackgroundRunner,
    ) -> Self {
        Self {
            producer_socket_name,
            queue: queue.clone(),
            background,
            receiver: RefCell::new(None),
        }
    }

    /// `SystemTracingService::BindAndPassPendingRemote()`.
    ///
    /// # Panics
    ///
    /// Panics if the receiver is already bound (`DCHECK(!receiver_.is_bound())`).
    pub fn bind_and_pass_pending_remote(
        self: &Rc<Self>,
    ) -> PendingRemote<dyn SystemTracingServiceMojom> {
        assert!(
            self.receiver.borrow().is_none(),
            "the receiver is already bound"
        );
        let (pending_remote, pending_receiver) = pipe::<dyn SystemTracingServiceMojom>(&self.queue);
        // The receiver calls through a weak pointer, so the service and its
        // receiver do not keep each other alive.
        let receiver = pending_receiver.bind(Rc::new(ReceiverTarget(Rc::downgrade(self))));
        let weak = Rc::downgrade(self);
        receiver.set_disconnect_handler(move || {
            if let Some(service) = weak.upgrade() {
                service.on_connection_error();
            }
        });
        *self.receiver.borrow_mut() = Some(receiver);
        pending_remote
    }

    /// Whether the receiver is bound (`receiver_.is_bound()`).
    pub fn is_bound(&self) -> bool {
        self.receiver.borrow().is_some()
    }

    /// `SystemTracingService::OnConnectionError()`.
    fn on_connection_error(&self) {
        // Take the receiver out first, so that it is dropped without a borrow.
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
    }

    /// `SystemTracingService::OpenProducerSocketForTesting()`: as
    /// `OpenProducerSocket()`, with a callback for the connection.
    pub fn open_producer_socket_for_testing(
        &self,
        callback: OpenProducerSocketCallback,
        on_connect_callback: OnConnectCallback,
    ) {
        self.connect(callback, Some(on_connect_callback));
    }

    fn connect(&self, callback: OpenProducerSocketCallback, on_connect: Option<OnConnectCallback>) {
        ProducerSocketConnector {
            callback: Some(callback),
            on_connect_callback_for_testing: on_connect,
        }
        .connect(
            self.producer_socket_name.clone(),
            &self.background,
            &self.queue,
        );
    }
}

impl SystemTracingServiceMojom for SystemTracingService {
    /// `SystemTracingService::OpenProducerSocket()`.
    fn open_producer_socket(&self, callback: Box<dyn FnOnce(Option<MojoFile>)>) {
        self.connect(callback, None);
    }
}

/// The target of the receiver: it calls the service while the service lives.
struct ReceiverTarget(Weak<SystemTracingService>);

impl SystemTracingServiceMojom for ReceiverTarget {
    fn open_producer_socket(&self, callback: Box<dyn FnOnce(Option<MojoFile>)>) {
        // When the service is gone, the call is dropped with its callback.
        if let Some(service) = self.0.upgrade() {
            service.open_producer_socket(callback);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;

    /// A listening socket in a temporary directory, removed when dropped. It
    /// stands in for the Perfetto system service of the C++ test.
    struct FakeSystemService {
        dir: PathBuf,
        producer: String,
        _listener: UnixListener,
    }

    impl FakeSystemService {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "system-tracing-service-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            assert!(std::fs::create_dir_all(&dir).is_ok());
            let producer = dir.join("producer").to_string_lossy().into_owned();
            let listener = UnixListener::bind(&producer).expect("bind the fake socket");
            Self {
                dir,
                producer,
                _listener: listener,
            }
        }
    }

    impl Drop for FakeSystemService {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn service(queue: &TaskQueue, name: impl Into<String>) -> SystemTracingService {
        SystemTracingService::with_options(queue, Some(name.into()), thread_runner())
    }

    /// `RunLoop::Run()` until the reply of the background thread.
    fn run_loop(queue: &TaskQueue) {
        assert!(queue.run_until_remote_task(Duration::from_secs(30)));
        queue.run_until_idle();
    }

    fn valid(file: &Option<MojoFile>) -> bool {
        file.is_some()
    }

    #[test]
    fn open_producer_socket() {
        let service_fake = FakeSystemService::new();
        let queue = TaskQueue::default();
        let sts = service(&queue, service_fake.producer.clone());
        let got = Rc::new(Cell::new(None::<bool>));
        let replied = Rc::new(Cell::new(false));
        let replied2 = Rc::clone(&replied);
        let got2 = Rc::clone(&got);
        let callback: OpenProducerSocketCallback = Box::new(move |file| {
            replied2.set(true);
            assert!(valid(&file));
        });
        let on_connect: OnConnectCallback = Box::new(move |connected| got2.set(Some(connected)));
        sts.open_producer_socket_for_testing(callback, on_connect);
        // The connection is made on another thread.
        assert!(!replied.get());
        run_loop(&queue);
        assert!(replied.get());
        assert_eq!(got.get(), Some(true));
    }

    #[test]
    fn open_producer_socket_nonexistent() {
        let queue = TaskQueue::default();
        let sts = service(&queue, "nonexistent_socket");
        let got = Rc::new(Cell::new(None::<bool>));
        let replied = Rc::new(Cell::new(false));
        let replied2 = Rc::clone(&replied);
        let got2 = Rc::clone(&got);
        let callback: OpenProducerSocketCallback = Box::new(move |file| {
            replied2.set(true);
            assert!(!valid(&file));
        });
        let on_connect: OnConnectCallback = Box::new(move |connected| got2.set(Some(connected)));
        sts.open_producer_socket_for_testing(callback, on_connect);
        // The connection is made on another thread.
        assert!(!replied.get());
        run_loop(&queue);
        assert!(replied.get());
        assert_eq!(got.get(), Some(false));
    }

    #[test]
    fn bind_and_pass_pending_remote() {
        let service_fake = FakeSystemService::new();
        let queue = TaskQueue::default();
        let sts = Rc::new(service(&queue, service_fake.producer.clone()));
        let remote = sts.bind_and_pass_pending_remote().bind();
        let replied = Rc::new(Cell::new(false));
        let replied2 = Rc::clone(&replied);
        remote.call(move |service| {
            service.open_producer_socket(Box::new(move |file| {
                assert!(valid(&file));
                replied2.set(true);
            }));
        });
        run_loop(&queue);
        assert!(replied.get());
    }

    #[test]
    fn bind_and_pass_pending_remote_nonexistent() {
        let queue = TaskQueue::default();
        let sts = Rc::new(service(&queue, "nonexistent_socket"));
        let remote = sts.bind_and_pass_pending_remote().bind();
        let replied = Rc::new(Cell::new(false));
        let replied2 = Rc::clone(&replied);
        remote.call(move |service| {
            service.open_producer_socket(Box::new(move |file| {
                assert!(!valid(&file));
                replied2.set(true);
            }));
        });
        run_loop(&queue);
        assert!(replied.get());
    }

    #[test]
    fn bind_and_pass_pending_remote_nonexistent_long() {
        let mut sock_name = String::new();
        while sock_name.len() < 1024 {
            sock_name.push_str("nonexistent/");
        }
        assert!(sock_name.len() > SUN_PATH_SIZE);
        let queue = TaskQueue::default();
        let sts = Rc::new(service(&queue, sock_name));
        let remote = sts.bind_and_pass_pending_remote().bind();
        let replied = Rc::new(Cell::new(false));
        let replied2 = Rc::clone(&replied);
        remote.call(move |service| {
            service.open_producer_socket(Box::new(move |file| {
                assert!(!valid(&file));
                replied2.set(true);
            }));
        });
        run_loop(&queue);
        assert!(replied.get());
    }

    #[test]
    fn thread_pool_shutdown_replies_with_an_invalid_file() {
        let queue = TaskQueue::default();
        let sts = SystemTracingService::with_options(
            &queue,
            Some("nonexistent_socket".to_owned()),
            Rc::new(drop),
        );
        let replied = Rc::new(Cell::new(false));
        let replied2 = Rc::clone(&replied);
        sts.open_producer_socket_for_testing(
            Box::new(move |file| {
                assert!(!valid(&file));
                replied2.set(true);
            }),
            Box::new(|_| unreachable!("no connection was tried")),
        );
        run_loop(&queue);
        assert!(replied.get());
    }
}
