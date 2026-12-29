// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/disk_cache/mojo_shared_http_cache_client_remote.{h,cc}`.
//!
//! `MojoSharedHttpCacheClientRemote` is the cache's side of the Mojo pipes to
//! a shared-cache client. It sends the database files to the factory once, in
//! `initialize`, and then talks to the client that the factory creates.
//!
//! The C++ `base::Unretained(this)` callbacks become callbacks that hold a
//! `Weak` to the state. The posted `OnDisconnected()` uses the `TaskQueue`
//! passed to `new`, because Rust has no current-thread default task runner.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::components::sqlite_vfs::mojom::sqlite_vfs::PendingReadOnlyFileSet;
use chromium_mojom::services::network::public::mojom::shared_http_cache_client::{
    SharedHttpCacheClient, SharedHttpCacheClientFactory,
};
use net_disk_cache_s6::shared_cache_client_remote::SharedCacheClientRemote;

/// The state of the remote. Callbacks hold a `Weak` to it.
struct State {
    /// `factory_remote_`: used once, in `initialize`.
    factory_remote: Remote<dyn SharedHttpCacheClientFactory>,
    /// `client_remote_`: used to notify the client of new resources.
    client_remote: Remote<dyn SharedHttpCacheClient>,
    /// `client_receiver_`: held until `initialize` passes it to `create_client`.
    client_receiver: Option<PendingReceiver<dyn SharedHttpCacheClient>>,
    /// `disconnect_handler_`: invoked when the factory or the client disconnects.
    disconnect_handler: Option<Box<dyn FnOnce()>>,
}

/// `network::MojoSharedHttpCacheClientRemote`.
pub struct MojoSharedHttpCacheClientRemote {
    queue: TaskQueue,
    state: Rc<RefCell<State>>,
}

/// `OnDisconnected()`: runs the disconnect handler once, if it is set.
fn on_disconnected(state: &Rc<RefCell<State>>) {
    // Take the handler out first, so that it runs with no borrow held.
    let handler = state.borrow_mut().disconnect_handler.take();
    if let Some(handler) = handler {
        handler();
    }
}

impl MojoSharedHttpCacheClientRemote {
    /// Creates the remote for `pending_remote`, the factory. `queue` runs the
    /// posted tasks. The C++ `CHECK(factory_remote_)` is not reproduced: the
    /// `PendingRemote` of chromium-mojom has no public validity query.
    pub fn new(
        pending_remote: PendingRemote<dyn SharedHttpCacheClientFactory>,
        queue: TaskQueue,
    ) -> Self {
        let (client_pending, client_receiver) = pipe::<dyn SharedHttpCacheClient>(&queue);
        Self {
            queue,
            state: Rc::new(RefCell::new(State {
                factory_remote: pending_remote.bind(),
                client_remote: client_pending.bind(),
                client_receiver: Some(client_receiver),
                disconnect_handler: None,
            })),
        }
    }

    /// `is_factory_connected_for_testing()`.
    pub fn is_factory_connected_for_testing(&self) -> bool {
        self.state.borrow().factory_remote.is_connected()
    }
}

impl SharedCacheClientRemote for MojoSharedHttpCacheClientRemote {
    /// The read-only file set in the mojom form. The C++ `sqlite_vfs::PendingFileSet`
    /// is converted to it by the mojom type map. That conversion is done by the caller.
    type PendingFileSet = PendingReadOnlyFileSet;

    /// `Initialize`. The factory is single-use: after `create_client`, the
    /// client remote owns the lifetime of the client.
    ///
    /// # Panics
    ///
    /// If no disconnect handler was set, or the client receiver is gone (the C++ CHECKs).
    fn initialize(&mut self, pending_file_set: PendingReadOnlyFileSet) {
        let mut state = self.state.borrow_mut();
        // `SetDisconnectHandler()` must be called before `Initialize()`.
        assert!(
            state.disconnect_handler.is_some(),
            "CHECK(disconnect_handler_)"
        );
        let client_receiver = state.client_receiver.take();
        assert!(client_receiver.is_some(), "CHECK(client_receiver_)");
        let Some(client_receiver) = client_receiver else {
            return;
        };
        state.factory_remote.call(move |factory| {
            factory.create_client(pending_file_set, client_receiver);
        });
        // `CreateClient()` is the last use of the factory. A no-op handler
        // replaces the old one, as a null callback does in C++.
        state.factory_remote.set_disconnect_handler(|| {});
    }

    /// `OnResourcesAdded`.
    fn on_resources_added(&mut self, new_hashes: &[u32]) {
        let hashes = new_hashes.to_vec();
        self.state.borrow().client_remote.call(move |client| {
            client.on_resources_added(hashes);
        });
    }

    /// `SetDisconnectHandler`. Must be called once before `initialize`. If the
    /// factory is already disconnected, `OnDisconnected()` is posted, not run
    /// here, so that the caller is not destroyed inside this call.
    ///
    /// # Panics
    ///
    /// If a handler is already set, or the client receiver is gone (the C++ CHECKs).
    fn set_disconnect_handler(&mut self, disconnect_handler: Box<dyn FnOnce()>) {
        {
            let mut state = self.state.borrow_mut();
            // `SetDisconnectHandler()` must be called before `Initialize()`.
            assert!(
                state.disconnect_handler.is_none(),
                "CHECK(!disconnect_handler_)"
            );
            assert!(state.client_receiver.is_some(), "CHECK(client_receiver_)");
            state.disconnect_handler = Some(disconnect_handler);
        }
        if !self.is_factory_connected_for_testing() {
            let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
            self.queue.post(move || {
                if let Some(state) = weak.upgrade() {
                    on_disconnected(&state);
                }
            });
            return;
        }
        let factory_weak = Rc::downgrade(&self.state);
        let client_weak = Rc::downgrade(&self.state);
        let state = self.state.borrow();
        state.factory_remote.set_disconnect_handler(move || {
            if let Some(state) = factory_weak.upgrade() {
                on_disconnected(&state);
            }
        });
        state.client_remote.set_disconnect_handler(move || {
            if let Some(state) = client_weak.upgrade() {
                on_disconnected(&state);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use chromium_mojom::bindings::{Handle, Receiver};
    use chromium_mojom::mojo::public::mojom::base::file::ReadOnlyFile;
    use chromium_mojom::mojo::public::mojom::base::shared_memory::UnsafeSharedMemoryRegion;

    /// A factory that keeps the client receiver of `create_client`.
    struct TestFactory {
        client_receiver: RefCell<Option<PendingReceiver<dyn SharedHttpCacheClient>>>,
        created: Cell<usize>,
    }

    impl SharedHttpCacheClientFactory for TestFactory {
        fn create_client(
            &self,
            _pending_file_set: PendingReadOnlyFileSet,
            client_receiver: PendingReceiver<dyn SharedHttpCacheClient>,
        ) {
            self.created.set(self.created.get() + 1);
            *self.client_receiver.borrow_mut() = Some(client_receiver);
        }
    }

    /// A file set with dummy handles, as the test uses it.
    fn dummy_file_set() -> PendingReadOnlyFileSet {
        PendingReadOnlyFileSet {
            db_file: ReadOnlyFile {
                fd: Handle(1),
                r#async: false,
            },
            journal_file: None,
            wal_file: None,
            wal_index_file: None,
            shared_lock: UnsafeSharedMemoryRegion { buffer: Handle(2) },
            wal_mode: false,
        }
    }

    #[test]
    fn disconnected_before_set_disconnect_handler() {
        let queue = TaskQueue::default();
        let (factory_pending, factory_receiver) = pipe::<dyn SharedHttpCacheClientFactory>(&queue);
        let mut client = MojoSharedHttpCacheClientRemote::new(factory_pending, queue.clone());
        // Dropping the receiver closes the factory pipe.
        drop(factory_receiver);
        queue.run_until_idle();
        assert!(!client.is_factory_connected_for_testing());

        let ran = Rc::new(Cell::new(false));
        let r = ran.clone();
        client.set_disconnect_handler(Box::new(move || r.set(true)));
        // The handler must not run synchronously inside `SetDisconnectHandler()`.
        assert!(!ran.get());
        queue.run_until_idle();
        assert!(ran.get());
    }

    #[test]
    fn lifecycle_transfers_to_client_remote_after_initialize() {
        let queue = TaskQueue::default();
        let factory = Rc::new(TestFactory {
            client_receiver: RefCell::new(None),
            created: Cell::new(0),
        });
        let (factory_pending, factory_receiver_pending) =
            pipe::<dyn SharedHttpCacheClientFactory>(&queue);
        let factory_receiver: Receiver<dyn SharedHttpCacheClientFactory> =
            factory_receiver_pending.bind(factory.clone());
        let mut client = MojoSharedHttpCacheClientRemote::new(factory_pending, queue.clone());

        let ran = Rc::new(Cell::new(false));
        let r = ran.clone();
        client.set_disconnect_handler(Box::new(move || r.set(true)));
        client.initialize(dummy_file_set());
        queue.run_until_idle();
        assert_eq!(factory.created.get(), 1);
        let client_receiver = factory.client_receiver.borrow_mut().take();
        assert!(client_receiver.is_some());

        // Destroying the single-use factory receiver should NOT trigger disconnect.
        drop(factory_receiver);
        queue.run_until_idle();
        assert!(!ran.get());

        // Destroying the client receiver SHOULD trigger disconnect.
        drop(client_receiver);
        queue.run_until_idle();
        assert!(ran.get());
    }
}
