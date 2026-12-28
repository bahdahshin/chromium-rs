// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/self_deleting_url_loader_factory.h` and
//! `.cc`: a `URLLoaderFactory` that deletes itself once no receiver is left.
//!
//! The C++ class is a base class with a `mojo::ReceiverSet` and a virtual
//! `CreateLoaderAndStart`. Here the subclass gives `CreateLoaderAndStart` as the
//! trait [`CreateLoaderAndStart`], and the factory is created with
//! [`SelfDeletingUrlLoaderFactory::make_self_deleting`], as `base::MakeSelfDeleting`.
//!
//! The factory owns its receiver set. The set holds the factory's own `Rc`
//! for each receiver, so the factory lives while a receiver is bound. When the
//! last receiver closes, the set forgets it, and the factory is dropped with
//! its implementation, which is the C++ `delete this`.
//!
//! `ReportBadMessage` takes the receiver that received the message, and the
//! reporter that the mojo bad-message handler is, as parameters. The bindings of
//! `chromium-mojom` have no dispatch context that gives them.
//!
//! The C++ `receiver_task_runner` only chooses the queue that dispatches the
//! messages. Here the caller chooses it when creating the pipe, with
//! `chromium_mojom::bindings::pipe`.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;

/// The `CreateLoaderAndStart` of a derived class of `SelfDeletingURLLoaderFactory`.
pub trait CreateLoaderAndStart: 'static {
    /// The mojom method, which the derived class overrides.
    #[allow(clippy::too_many_arguments)]
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    );
}

/// `network::SelfDeletingURLLoaderFactory`, with the implementation `I`.
pub struct SelfDeletingUrlLoaderFactory<I: CreateLoaderAndStart> {
    implementation: I,
    receivers: ReceiverSet<dyn URLLoaderFactory>,
    /// The factory itself, for `Clone`, which adds a receiver to the set.
    this: Weak<Self>,
}

impl<I: CreateLoaderAndStart> SelfDeletingUrlLoaderFactory<I> {
    /// `base::MakeSelfDeleting`: creates the factory, which binds
    /// `factory_receiver`. No caller keeps the factory: it is deleted when its
    /// last receiver closes.
    pub fn make_self_deleting(
        implementation: I,
        factory_receiver: PendingReceiver<dyn URLLoaderFactory>,
    ) {
        let _ = Self::bind(implementation, factory_receiver);
    }

    /// Creates the factory and binds `factory_receiver`. Returns the factory and
    /// the id of the receiver that is bound.
    fn bind(
        implementation: I,
        factory_receiver: PendingReceiver<dyn URLLoaderFactory>,
    ) -> (Rc<Self>, u64) {
        let factory = Rc::new_cyclic(|this| Self {
            implementation,
            receivers: ReceiverSet::default(),
            this: this.clone(),
        });
        let weak = Rc::downgrade(&factory);
        factory.receivers.set_disconnect_handler(move |id| {
            // The C++ `OnDisconnect`. The upgraded `Rc` is dropped at the end of
            // this closure: if no receiver is left, the factory is deleted then.
            if let Some(factory) = weak.upgrade() {
                factory.on_disconnect(id);
            }
        });
        let target: Rc<dyn URLLoaderFactory> = factory.clone();
        let id = factory.receivers.add(target, factory_receiver);
        (factory, id)
    }

    /// `SelfDeletingURLLoaderFactory::ReportBadMessage`. `receiver` is the id of
    /// the receiver that received the message being reported, which the mojo
    /// dispatch context gives. `report` gets the message, as the mojo bad-message
    /// handler does. The receiver is then removed, which closes its pipe.
    ///
    /// The C++ deletes the factory at once when no receiver is left. Here the
    /// factory is deleted when the last reference to it is dropped, since the
    /// caller that holds `&self` still has one.
    pub fn report_bad_message(&self, receiver: u64, message: &str, report: impl FnOnce(&str)) {
        report(message);
        // The set forgets the receiver. A receiver that is not bound is a no-op.
        let _ = self.receivers.remove(receiver);
    }

    /// The `OnDisconnect` of the C++ class: forgets the receiver that closed.
    fn on_disconnect(&self, id: u64) {
        // The set forgets a closed end itself. Removing it again is a no-op.
        let _ = self.receivers.remove(id);
    }

    /// `DisconnectReceiversAndDestroy`, without the `delete this`: the receivers
    /// are cleared, so no method is called after this. The factory is deleted
    /// when no reference to it is left, as the C++ `delete this` does.
    pub fn disconnect_receivers_and_destroy(&self) {
        self.receivers.clear();
    }

    /// The number of receivers that are bound.
    pub fn receiver_count(&self) -> usize {
        self.receivers.len()
    }
}

impl<I: CreateLoaderAndStart> URLLoaderFactory for SelfDeletingUrlLoaderFactory<I> {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        request_id: i32,
        options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        self.implementation.create_loader_and_start(
            loader,
            request_id,
            options,
            request,
            client,
            traffic_annotation,
        );
    }

    /// `Clone`: binds one more receiver to the factory.
    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        if let Some(this) = self.this.upgrade() {
            let target: Rc<dyn URLLoaderFactory> = this;
            let _ = self.receivers.add(target, factory);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;

    use super::*;

    /// The test factory of the C++ test: its destructor runs the callback, which
    /// here sets `deleted`.
    struct MockFactory {
        deleted: Rc<Cell<bool>>,
    }

    impl Drop for MockFactory {
        fn drop(&mut self) {
            self.deleted.set(true);
        }
    }

    impl CreateLoaderAndStart for MockFactory {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            _request: URLRequest,
            _client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
        }
    }

    /// `ReportBadMessage`: the message is reported, the receiver is removed, and
    /// the factory is deleted once no reference to it is left.
    #[test]
    fn report_bad_message_removes_the_receiver() {
        let queue = TaskQueue::default();
        let deleted = Rc::new(Cell::new(false));
        let (_pending_remote, pending_receiver) = pipe::<dyn URLLoaderFactory>(&queue);
        let (factory, id) = SelfDeletingUrlLoaderFactory::bind(
            MockFactory {
                deleted: deleted.clone(),
            },
            pending_receiver,
        );
        assert_eq!(factory.receiver_count(), 1);
        let mut reported = String::new();
        factory.report_bad_message(id, "bad message", |message| reported.push_str(message));
        assert_eq!(reported, "bad message");
        assert_eq!(factory.receiver_count(), 0);
        assert!(!deleted.get());
        drop(factory);
        assert!(deleted.get());
    }

    /// `SelfDeletingURLLoaderFactoryTest.InitializeAndReset`: when the remote is
    /// reset, the receiver closes, and the factory deletes itself.
    #[test]
    fn initialize_and_reset() {
        let queue = TaskQueue::default();
        let deleted = Rc::new(Cell::new(false));
        let (pending_remote, pending_receiver) = pipe::<dyn URLLoaderFactory>(&queue);
        SelfDeletingUrlLoaderFactory::make_self_deleting(
            MockFactory {
                deleted: deleted.clone(),
            },
            pending_receiver,
        );
        assert!(!deleted.get());
        drop(pending_remote);
        queue.run_until_idle();
        assert!(deleted.get());
    }
}
