// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/connection_attempt_impl.{h,cc}`.
//!
//! The concrete connection attempt. It receives the `ConnectionDelegate` calls
//! of the Secure Channel service and passes them to its delegate, creating a
//! [`ClientChannel`] for a connection.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s16::client_channel::ClientChannel;
use chromeos_ash_s43::connection_attempt::ConnectionAttemptDelegate;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::NearbyConnectionStateListener;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    Channel, ConnectionAttemptFailureReason, ConnectionDelegate, MessageReceiver,
};

use crate::client_channel_impl;
use crate::connection_attempt::ConnectionAttemptDelegateSlot;

/// `ConnectionAttemptImpl::Factory`: the test factory.
pub trait ConnectionAttemptImplFactory {
    /// `CreateInstance`: makes the attempt that the test wants.
    fn create_instance(&self) -> Box<ConnectionAttemptImpl>;
}

thread_local! {
    // `ConnectionAttemptImpl::Factory::test_factory_`. Per thread, so that tests
    // on different threads do not share it.
    static TEST_FACTORY: RefCell<Option<Rc<dyn ConnectionAttemptImplFactory>>> =
        const { RefCell::new(None) };
}

/// `ConnectionAttemptImpl::Factory::Create`. `queue` is the queue that the
/// attempt and its channels run on.
pub fn create(queue: TaskQueue) -> Box<ConnectionAttemptImpl> {
    let test_factory = TEST_FACTORY.with(|factory| factory.borrow().clone());
    match test_factory {
        Some(factory) => factory.create_instance(),
        None => Box::new(ConnectionAttemptImpl::new(queue)),
    }
}

/// `ConnectionAttemptImpl::Factory::SetFactoryForTesting`. `None` removes the
/// test factory.
pub fn set_factory_for_testing(factory: Option<Rc<dyn ConnectionAttemptImplFactory>>) {
    TEST_FACTORY.with(|slot| *slot.borrow_mut() = factory);
}

/// `ConnectionAttemptImpl`.
pub struct ConnectionAttemptImpl {
    queue: TaskQueue,
    slot: Rc<ConnectionAttemptDelegateSlot>,
    // The receiver of the ConnectionDelegate pipe, bound by GenerateRemote().
    receiver: RefCell<Option<Receiver<dyn ConnectionDelegate>>>,
}

impl ConnectionAttemptImpl {
    /// Creates an attempt with no delegate and no pipe.
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            slot: Rc::new(ConnectionAttemptDelegateSlot::default()),
            receiver: RefCell::new(None),
        }
    }

    /// `ConnectionAttempt::SetDelegate`.
    pub fn set_delegate(&self, delegate: Option<Weak<dyn ConnectionAttemptDelegate>>) {
        self.slot.set_delegate(delegate);
    }

    /// `GenerateRemote`: the remote end of the ConnectionDelegate pipe. The
    /// attempt receives the calls on the other end.
    pub fn generate_remote(&self) -> PendingRemote<dyn ConnectionDelegate> {
        let (remote, receiver) = pipe::<dyn ConnectionDelegate>(&self.queue);
        let target: Rc<dyn ConnectionDelegate> = Rc::new(ConnectionDelegateTarget {
            queue: self.queue.clone(),
            slot: self.slot.clone(),
        });
        *self.receiver.borrow_mut() = Some(receiver.bind(target));
        remote
    }
}

/// Receives the calls of the ConnectionDelegate pipe and passes them to the
/// delegate slot. It holds no reference to the attempt.
struct ConnectionDelegateTarget {
    queue: TaskQueue,
    slot: Rc<ConnectionAttemptDelegateSlot>,
}

impl ConnectionDelegate for ConnectionDelegateTarget {
    fn on_connection_attempt_failure(&self, reason: ConnectionAttemptFailureReason) {
        self.slot.notify_connection_attempt_failure(reason);
    }

    fn on_connection(
        &self,
        channel: PendingRemote<dyn Channel>,
        message_receiver_receiver: PendingReceiver<dyn MessageReceiver>,
        nearby_connection_state_listener_receiver: PendingReceiver<
            dyn NearbyConnectionStateListener,
        >,
    ) {
        let client_channel: Box<dyn ClientChannel> = client_channel_impl::create(
            self.queue.clone(),
            channel,
            message_receiver_receiver,
            nearby_connection_state_listener_receiver,
        );
        self.slot.notify_connection(client_channel);
    }
}
