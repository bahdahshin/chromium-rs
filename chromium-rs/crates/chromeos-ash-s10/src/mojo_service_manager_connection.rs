// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_service_manager/connection.h` and `.cc`:
//! the connection to the Mojo service manager, which is also the Mojo broker.
//!
//! C++ keeps the connection in a process-wide `static`. Here it is a value,
//! [`ServiceManagerConnection`], which the caller keeps. The socket, the Mojo
//! invitation and the thread sleep are the methods of [`ServiceManagerTransport`],
//! which the caller supplies. The retry loop, the single-bind check and the fatal
//! disconnect are ported here.

use std::cell::RefCell;

use chromium_base::time::{TimeDelta, TimeTicks};

/// `kServiceManagerSocketPath`.
pub const SERVICE_MANAGER_SOCKET_PATH: &str = "/run/mojo/service_manager.sock";

/// `kDefaultMojoInvitationPipeName`: the pipe that bootstraps Mojo.
pub const DEFAULT_MOJO_INVITATION_PIPE_NAME: u32 = 0;

/// `kRetryInterval`: the wait between two connection attempts.
pub const RETRY_INTERVAL: TimeDelta = TimeDelta::from_millis(1);

/// `kRetryTimeout`: how long the connection is retried.
pub const RETRY_TIMEOUT: TimeDelta = TimeDelta::from_secs(5);

/// The handler that runs when the service manager connection disconnects.
pub type DisconnectHandler = Box<dyn FnOnce(u32, &str)>;

/// The system and Mojo calls of the connection.
pub trait ServiceManagerTransport {
    /// `mojo::PendingRemote<ServiceManager>`, as bound by the connection.
    type Remote;
    /// `mojo::PendingReceiver<ServiceManager>`.
    type Receiver;

    /// `ConnectToMojoServiceManager()`: connects to the Unix socket, accepts the Mojo
    /// invitation, and extracts the pipe. `None` if the connection fails. The
    /// implementation logs the failure.
    fn connect_to_mojo_service_manager(&self) -> Option<Self::Remote>;

    /// `set_disconnect_with_reason_handler`: `on_disconnect` runs with the reason and
    /// the message when the remote disconnects.
    fn set_disconnect_handler(&self, remote: &Self::Remote, on_disconnect: DisconnectHandler);

    /// `BindNewPipeAndPassReceiver()`: binds `remote` to a new pipe, and returns the
    /// receiver of that pipe.
    fn bind_new_pipe_and_pass_receiver(&self, remote: &mut Option<Self::Remote>) -> Self::Receiver;

    /// `base::PlatformThread::Sleep`.
    fn sleep(&self, interval: TimeDelta);

    /// `base::TimeTicks::Now()`, for the retry timeout.
    fn now(&self) -> TimeTicks;
}

/// The Mojo service manager connection of the process.
pub struct ServiceManagerConnection<T: ServiceManagerTransport> {
    transport: T,
    remote: RefCell<Option<T::Remote>>,
}

impl<T: ServiceManagerTransport> ServiceManagerConnection<T> {
    /// A connection that is not bound yet.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            remote: RefCell::new(None),
        }
    }

    /// `BootstrapServiceManagerConnection()`: connects, and retries until the timeout.
    /// Returns `false` if it cannot connect in time.
    ///
    /// # Panics
    ///
    /// C++ `CHECK`s that the remote is not bound yet.
    pub fn bootstrap_service_manager_connection(&self) -> bool {
        assert!(self.remote.borrow().is_none(), "remote_ has already bound.");
        // Blocks and sleeps. As in C++, the code assumes that no retry is needed.
        let start = self.transport.now();
        while self.transport.now() - start < RETRY_TIMEOUT {
            if let Some(remote) = self.transport.connect_to_mojo_service_manager() {
                self.bind(remote);
                return true;
            }
            self.transport.sleep(RETRY_INTERVAL);
        }
        false
    }

    /// `IsServiceManagerBound()`.
    pub fn is_service_manager_bound(&self) -> bool {
        self.remote.borrow().is_some()
    }

    /// `ResetServiceManagerConnection()`.
    pub fn reset_service_manager_connection(&self) {
        let old = self.remote.borrow_mut().take();
        drop(old);
    }

    /// `GetServiceManagerProxy()`: the bound remote, if any. The remote stays in the
    /// connection, so the caller borrows it through `f`.
    pub fn with_service_manager_proxy<R>(&self, f: impl FnOnce(Option<&T::Remote>) -> R) -> R {
        f(self.remote.borrow().as_ref())
    }

    /// `SetServiceManagerRemoteForTesting(remote)`.
    ///
    /// # Panics
    ///
    /// C++ `CHECK`s that the remote is valid. `None` is not valid here.
    pub fn set_service_manager_remote_for_testing(&self, remote: Option<T::Remote>) {
        let Some(remote) = remote else {
            panic!("the remote must be valid");
        };
        self.bind(remote);
    }

    /// `BootstrapServiceManagerInUtilityProcess()`: the receiver of a new pipe whose
    /// other end is the bound remote.
    pub fn bootstrap_service_manager_in_utility_process(&self) -> T::Receiver {
        self.transport
            .bind_new_pipe_and_pass_receiver(&mut self.remote.borrow_mut())
    }

    /// Binds the remote, and makes a disconnect fatal: Mojo cannot work without the
    /// broker.
    fn bind(&self, remote: T::Remote) {
        self.transport.set_disconnect_handler(
            &remote,
            Box::new(|reason, message| {
                // LOG(FATAL) in C++.
                panic!(
                    "Disconnecting from ChromeOS mojo service manager is unexpected. \
                     Reason: {reason}, message: {message}"
                );
            }),
        );
        *self.remote.borrow_mut() = Some(remote);
    }
}
