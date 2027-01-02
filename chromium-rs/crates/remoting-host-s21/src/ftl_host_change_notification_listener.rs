// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/ftl_host_change_notification_listener.h` and
//! `remoting/host/ftl_host_change_notification_listener.cc`.
//!
//! ## Differences from the C++
//!
//! - `LOG(ERROR)` for an unknown directory state is not ported.
//! - The C++ posts `OnHostDeleted` to the current sequence. There is no current
//!   sequence in this port, so the task queue of the sequence is passed to the
//!   constructor.
//! - The C++ listener is a raw pointer that must outlive the object. Here it is
//!   a `Weak`, so a listener that has been dropped is skipped instead of used.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::remoting::proto::ftl::v1::chromoting_message::{
    ChromotingMessage, HostStatusChangeMessage_DirectoryState,
};
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_s2::ftl_signal_strategy::FtlListener;

use crate::ftl_listener_host::FtlListenerHost;

/// `FtlHostChangeNotificationListener::Listener`: receives the notification
/// that the host was deleted.
pub trait Listener {
    /// Invoked when a notification that the host was deleted is received.
    fn on_host_deleted(&mut self);
}

/// Listens for the status messages that the backend sends when the host
/// directory changes.
///
/// The listener registers itself with the strategy when it is made, and removes
/// itself when it is dropped.
pub struct FtlHostChangeNotificationListener<H: FtlListenerHost + 'static> {
    listener: Weak<RefCell<dyn Listener>>,
    signal_strategy: Rc<RefCell<H>>,
    task_queue: TaskQueue,
    // The registration, which is removed when the listener is dropped.
    registered: Weak<RefCell<dyn FtlListener>>,
    // The posted tasks hold this, so that they stop when the listener is dropped.
    self_weak: Weak<RefCell<Self>>,
}

impl<H: FtlListenerHost + 'static> FtlHostChangeNotificationListener<H> {
    /// Makes the listener and registers it with `signal_strategy`. `listener`
    /// must outlive the notification, which is delivered as a task on
    /// `task_queue`.
    pub fn new(
        listener: Weak<RefCell<dyn Listener>>,
        signal_strategy: Rc<RefCell<H>>,
        task_queue: TaskQueue,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak: &Weak<RefCell<Self>>| {
            let registered: Weak<RefCell<dyn FtlListener>> = weak.clone();
            signal_strategy
                .borrow_mut()
                .add_ftl_listener(registered.clone());
            RefCell::new(Self {
                listener,
                signal_strategy: Rc::clone(&signal_strategy),
                task_queue,
                registered,
                self_weak: weak.clone(),
            })
        })
    }

    /// `OnHostDeleted()`: calls the listener, if it still exists.
    fn on_host_deleted(&self) {
        if let Some(listener) = self.listener.upgrade() {
            listener.borrow_mut().on_host_deleted();
        }
    }
}

impl<H: FtlListenerHost + 'static> Drop for FtlHostChangeNotificationListener<H> {
    fn drop(&mut self) {
        self.signal_strategy
            .borrow_mut()
            .remove_ftl_listener(&self.registered);
    }
}

impl<H: FtlListenerHost + 'static> FtlListener for FtlHostChangeNotificationListener<H> {
    fn on_incoming_ftl_message(
        &mut self,
        sender_address: &SignalingAddress,
        message: &ChromotingMessage,
    ) -> bool {
        if !message.has_status() {
            return false;
        }
        // Status messages can only be sent by a backend server (i.e., SYSTEM).
        if !sender_address.is_system() {
            return false;
        }
        let directory_state = message.status().directory_state();
        if directory_state == HostStatusChangeMessage_DirectoryState::DELETED {
            // OnHostDeleted() may want to delete the signal strategy, but the
            // strategy cannot be deleted from a listener callback, so
            // OnHostDeleted() has to be invoked later.
            let weak_self = self.self_weak.clone();
            self.task_queue.post(move || {
                if let Some(this) = weak_self.upgrade() {
                    this.borrow().on_host_deleted();
                }
            });
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
