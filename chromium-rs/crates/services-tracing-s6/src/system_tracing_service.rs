// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/system_tracing_service.{h,cc}`.
//!
//! The service is the browser side of a Mojo call: a sandboxed child asks for
//! a connected Unix socket to the Perfetto system tracing daemon, and gets the
//! socket back as a file, or an invalid file when the connection fails.

use std::cell::RefCell;
use std::io;
use std::os::fd::{IntoRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Handle, PendingRemote, Receiver};
use chromium_mojom::mojo::public::mojom::base::file::File as MojoFile;
use chromium_mojom::services::tracing::public::mojom::system_tracing_service::SystemTracingService as SystemTracingServiceMojom;

/// The environment variable that overrides the producer socket name. Perfetto
/// reads it through `perfetto::GetProducerSocket()`.
pub const PRODUCER_SOCK_NAME_ENV: &str = "PERFETTO_PRODUCER_SOCK_NAME";

/// `UNIX_PATH_MAX` of Linux, the size of `sockaddr_un::sun_path`
/// (`/usr/include/linux/un.h`).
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
    let stream = UnixStream::connect(name)?;
    Ok(OwnedFd::from(stream))
}

/// Browser-side implementation of `mojom::SystemTracingService`.
pub struct SystemTracingService {
    /// The socket name. `None` reads [`PRODUCER_SOCK_NAME_ENV`] at connect time,
    /// as `perfetto::GetProducerSocket()` does.
    producer_socket_name: Option<String>,
    receiver: RefCell<Option<Receiver<dyn SystemTracingServiceMojom>>>,
}

impl Default for SystemTracingService {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemTracingService {
    /// `SystemTracingService::SystemTracingService()`.
    pub fn new() -> Self {
        Self {
            producer_socket_name: None,
            receiver: RefCell::new(None),
        }
    }

    /// Same as [`SystemTracingService::new`], but with a fixed producer socket
    /// name instead of the environment variable. Tests use this, since the
    /// environment is global.
    pub fn with_producer_socket_name(name: impl Into<String>) -> Self {
        Self {
            producer_socket_name: Some(name.into()),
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
        queue: &TaskQueue,
    ) -> PendingRemote<dyn SystemTracingServiceMojom> {
        assert!(
            self.receiver.borrow().is_none(),
            "the receiver is already bound"
        );
        let (pending_remote, pending_receiver) = pipe::<dyn SystemTracingServiceMojom>(queue);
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

    /// `SystemTracingService::OpenProducerSocketForTesting()`.
    ///
    /// The C++ runs `ConnectSocket()` on the thread pool and replies on the
    /// calling sequence. This port connects on the calling thread, so the reply
    /// runs before this method returns.
    pub fn open_producer_socket_for_testing(
        &self,
        callback: OpenProducerSocketCallback,
        on_connect_callback: OnConnectCallback,
    ) {
        self.connect(callback, Some(on_connect_callback));
    }

    /// `ProducerSocketConnector::Connect()`, `OnConnectSocketResult()`,
    /// `OnConnect()` and `RunCallback()`.
    fn connect(&self, callback: OpenProducerSocketCallback, on_connect: Option<OnConnectCallback>) {
        let name = match &self.producer_socket_name {
            Some(name) => name.clone(),
            None => std::env::var(PRODUCER_SOCK_NAME_ENV).unwrap_or_default(),
        };
        let result = connect_producer_socket(&name);
        let connected = result.is_ok();
        // The test hook runs first, as in `OnConnect()`.
        if let Some(on_connect) = on_connect {
            on_connect(connected);
        }
        // A failed connection replies with an invalid file, so that the child
        // retries. The socket's ownership moves into the file handle.
        let file = result.ok().map(|fd| MojoFile {
            fd: Handle(u64::try_from(fd.into_raw_fd()).unwrap_or(u64::MAX)),
            r#async: false,
        });
        callback(file);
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
    use std::sync::atomic::{AtomicU64, Ordering};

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

    fn valid(file: &Option<MojoFile>) -> bool {
        file.is_some()
    }

    #[test]
    fn open_producer_socket() {
        let service_fake = FakeSystemService::new();
        let sts = SystemTracingService::with_producer_socket_name(service_fake.producer.clone());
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
        assert!(replied.get());
        assert_eq!(got.get(), Some(true));
    }

    #[test]
    fn open_producer_socket_nonexistent() {
        let sts = SystemTracingService::with_producer_socket_name("nonexistent_socket");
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
        assert!(replied.get());
        assert_eq!(got.get(), Some(false));
    }

    #[test]
    fn bind_and_pass_pending_remote() {
        let service_fake = FakeSystemService::new();
        let queue = TaskQueue::default();
        let sts = Rc::new(SystemTracingService::with_producer_socket_name(
            service_fake.producer.clone(),
        ));
        let remote = sts.bind_and_pass_pending_remote(&queue).bind();
        let replied = Rc::new(Cell::new(false));
        let replied2 = Rc::clone(&replied);
        remote.call(move |service| {
            service.open_producer_socket(Box::new(move |file| {
                assert!(valid(&file));
                replied2.set(true);
            }));
        });
        queue.run_until_idle();
        assert!(replied.get());
    }

    #[test]
    fn bind_and_pass_pending_remote_nonexistent() {
        let queue = TaskQueue::default();
        let sts = Rc::new(SystemTracingService::with_producer_socket_name(
            "nonexistent_socket",
        ));
        let remote = sts.bind_and_pass_pending_remote(&queue).bind();
        let replied = Rc::new(Cell::new(false));
        let replied2 = Rc::clone(&replied);
        remote.call(move |service| {
            service.open_producer_socket(Box::new(move |file| {
                assert!(!valid(&file));
                replied2.set(true);
            }));
        });
        queue.run_until_idle();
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
        let sts = Rc::new(SystemTracingService::with_producer_socket_name(sock_name));
        let remote = sts.bind_and_pass_pending_remote(&queue).bind();
        let replied = Rc::new(Cell::new(false));
        let replied2 = Rc::clone(&replied);
        remote.call(move |service| {
            service.open_producer_socket(Box::new(move |file| {
                assert!(!valid(&file));
                replied2.set(true);
            }));
        });
        queue.run_until_idle();
        assert!(replied.get());
    }
}
