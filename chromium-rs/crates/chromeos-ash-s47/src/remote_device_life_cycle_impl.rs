// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/remote_device_life_cycle_impl.{h,cc}`.
//!
//! `RemoteDeviceLifeCycleImpl` finds a connection to a remote device, waits for
//! the authentication of the channel, and then runs a messenger on it. When the
//! channel disconnects, it looks for a connection again.
//!
//! The C++ class is also the delegate of the connection attempt and an observer
//! of the messenger. Here these are two small objects that hold a `Weak`
//! reference to the life cycle, so the life cycle does not own itself.
//!
//! The accessors return owned handles. The channel is kept in a `RefCell`,
//! which a reference could not leave, so `get_channel` gives an `Rc`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s16::client_channel::{ClientChannel, ClientChannelBase};
use chromeos_ash_s3::messenger_observer::MessengerObserver;
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s5::proximity_auth::messenger::Messenger;
use chromeos_ash_s8::proximity_auth::remote_device_life_cycle::{Observer, State};
use chromeos_ash_s8::proximity_auth::remote_status_update::RemoteStatusUpdate;
use chromeos_ash_s28::messenger_impl::{MessengerImpl, MessengerObserverCell};
use chromeos_ash_s43::connection_attempt::{ConnectionAttempt, ConnectionAttemptDelegate};
use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s43::secure_channel_client::{ConnectionMedium, SecureChannelClient};
use chromium_base::task::TaskQueue;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    ConnectionAttemptFailureReason, ConnectionMetadata,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferUpdate, PayloadFiles,
};

/// The feature that the connection is looked for with, `kSmartLockFeatureName`.
const SMART_LOCK_FEATURE_NAME: &str = "easy_unlock";

/// A channel that the messenger owns. It delegates to the channel that the life
/// cycle keeps, so both can use it.
pub struct SharedChannel(pub Rc<dyn ClientChannel>);

impl ClientChannel for SharedChannel {
    fn base(&self) -> &ClientChannelBase {
        self.0.base()
    }

    fn perform_send_message(&self, payload: &[u8], on_sent_callback: Box<dyn FnOnce()>) {
        self.0.perform_send_message(payload, on_sent_callback);
    }

    fn perform_register_payload_file(
        &self,
        payload_id: i64,
        payload_files: PayloadFiles,
        file_transfer_update_callback: Box<dyn FnMut(FileTransferUpdate)>,
        registration_result_callback: Box<dyn FnOnce(bool)>,
    ) {
        self.0.perform_register_payload_file(
            payload_id,
            payload_files,
            file_transfer_update_callback,
            registration_result_callback,
        );
    }

    fn perform_get_connection_metadata(&self, callback: Box<dyn FnOnce(ConnectionMetadata)>) {
        self.0.perform_get_connection_metadata(callback);
    }
}

/// The state of a life cycle, which the connection attempt, the messenger
/// observer and the public methods share.
struct Inner {
    queue: TaskQueue,
    remote_device: RemoteDeviceRef,
    /// `local_device_`. The connection is looked for only with a local device.
    local_device: Option<RemoteDeviceRef>,
    /// `secure_channel_client_`, which the caller keeps.
    secure_channel_client: Rc<dyn SecureChannelClient>,
    /// `state_`.
    state: Cell<State>,
    /// `observers_`: the observers that were added, in order.
    observers: RefCell<Vec<Weak<dyn Observer>>>,
    /// `messenger_`: the messenger of the SECURE_CHANNEL_ESTABLISHED state.
    messenger: RefCell<Option<Rc<MessengerImpl<SharedChannel>>>>,
    /// `connection_attempt_`.
    connection_attempt: RefCell<Option<Box<dyn ConnectionAttempt>>>,
    /// `channel_`: the channel, until the messenger takes it.
    channel: RefCell<Option<Rc<dyn ClientChannel>>>,
    /// The delegate of the connection attempts, which is this life cycle.
    connection_delegate: Rc<dyn ConnectionAttemptDelegate>,
    /// The messenger observer, which is this life cycle.
    messenger_observer: Rc<MessengerObserverCell>,
}

/// The connection attempt delegate. It holds only a weak reference to the life
/// cycle.
struct ConnectionDelegate {
    life_cycle: Weak<Inner>,
}

impl ConnectionAttemptDelegate for ConnectionDelegate {
    fn on_connection_attempt_failure(&self, reason: ConnectionAttemptFailureReason) {
        if let Some(inner) = self.life_cycle.upgrade() {
            inner.on_connection_attempt_failure(reason);
        }
    }

    fn on_connection(&self, channel: Box<dyn ClientChannel>) {
        if let Some(inner) = self.life_cycle.upgrade() {
            inner.on_connection(channel);
        }
    }
}

/// The messenger observer. It holds only a weak reference to the life cycle.
struct MessengerObserverTarget {
    life_cycle: Weak<Inner>,
}

impl MessengerObserver for MessengerObserverTarget {
    type RemoteStatusUpdate = RemoteStatusUpdate;

    fn on_disconnected(&mut self) {
        if let Some(inner) = self.life_cycle.upgrade() {
            inner.on_disconnected();
        }
    }
}

impl Inner {
    /// `TransitionToState`: sets the state, then notifies the observers that
    /// existed when the state changed.
    fn transition_to_state(&self, new_state: State) {
        let old_state = self.state.replace(new_state);
        let observers: Vec<Rc<dyn Observer>> = self
            .observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for observer in observers {
            observer.on_life_cycle_state_changed(old_state, new_state);
        }
    }

    /// `FindConnection`: starts looking for a connection, and transitions to
    /// FINDING_CONNECTION. Without a local device no connection is looked for,
    /// and the state does not change.
    fn find_connection(self: &Rc<Self>) {
        let Some(local_device) = self.local_device.clone() else {
            return;
        };
        let mut connection_attempt = self
            .secure_channel_client
            .listen_for_connection_from_device(
                self.remote_device.clone(),
                local_device,
                SMART_LOCK_FEATURE_NAME,
                ConnectionMedium::BluetoothLowEnergy,
                ConnectionPriority::High,
            );
        connection_attempt.set_delegate(Some(Rc::downgrade(&self.connection_delegate)));
        let old_attempt = self.connection_attempt.replace(Some(connection_attempt));
        drop(old_attempt);
        self.transition_to_state(State::FindingConnection);
    }

    /// `CreateMessenger`: the messenger takes the channel, and is observed.
    fn create_messenger(self: &Rc<Self>) {
        debug_assert!(self.state.get() == State::Authenticating);
        let Some(channel) = self.channel.borrow_mut().take() else {
            return;
        };
        let messenger = Rc::new(MessengerImpl::new(SharedChannel(channel)));
        messenger.add_observer(&self.messenger_observer);
        *self.messenger.borrow_mut() = Some(messenger);
        self.transition_to_state(State::SecureChannelEstablished);
    }

    /// `OnConnectionAttemptFailure`.
    fn on_connection_attempt_failure(self: &Rc<Self>, reason: ConnectionAttemptFailureReason) {
        let old_attempt = self.connection_attempt.borrow_mut().take();
        drop(old_attempt);
        if reason == ConnectionAttemptFailureReason::ADAPTER_DISABLED
            || reason == ConnectionAttemptFailureReason::ADAPTER_NOT_PRESENT
        {
            // Transition to state STOPPED, and wait for Bluetooth to become
            // powered. If it does, UnlockManager will start RemoteDeviceLifeCycle
            // again.
            self.transition_to_state(State::Stopped);
        } else {
            self.transition_to_state(State::AuthenticationFailed);
        }
    }

    /// `OnConnection`: the channel is kept, and the messenger is created
    /// after the current task. The messenger registers itself as an observer of
    /// the channel, so it must not be created in this call.
    fn on_connection(self: &Rc<Self>, channel: Box<dyn ClientChannel>) {
        debug_assert!(self.state.get() == State::FindingConnection);
        self.transition_to_state(State::Authenticating);
        *self.channel.borrow_mut() = Some(Rc::from(channel));
        let weak = Rc::downgrade(self);
        self.queue.post(move || {
            if let Some(inner) = weak.upgrade() {
                inner.create_messenger();
            }
        });
    }

    /// `OnDisconnected`: the messenger is dropped, and the connection is looked
    /// for again.
    fn on_disconnected(self: &Rc<Self>) {
        debug_assert!(self.state.get() == State::SecureChannelEstablished);
        let messenger = self.messenger.borrow_mut().take();
        if let Some(messenger) = messenger.as_ref() {
            messenger.remove_observer(&self.messenger_observer);
        }
        drop(messenger);
        self.find_connection();
    }
}

/// `RemoteDeviceLifeCycleImpl`: the life cycle of one remote device.
pub struct RemoteDeviceLifeCycleImpl {
    inner: Rc<Inner>,
}

impl RemoteDeviceLifeCycleImpl {
    /// `RemoteDeviceLifeCycleImpl(remote_device, local_device,
    /// secure_channel_client)`. `secure_channel_client` is kept by the caller.
    /// `queue` runs the task that creates the messenger.
    pub fn new(
        queue: TaskQueue,
        remote_device: RemoteDeviceRef,
        local_device: Option<RemoteDeviceRef>,
        secure_channel_client: Rc<dyn SecureChannelClient>,
    ) -> Self {
        let inner = Rc::new_cyclic(|weak: &Weak<Inner>| Inner {
            queue,
            remote_device,
            local_device,
            secure_channel_client,
            state: Cell::new(State::Stopped),
            observers: RefCell::new(Vec::new()),
            messenger: RefCell::new(None),
            connection_attempt: RefCell::new(None),
            channel: RefCell::new(None),
            connection_delegate: Rc::new(ConnectionDelegate {
                life_cycle: weak.clone(),
            }),
            messenger_observer: Rc::new(RefCell::new(MessengerObserverTarget {
                life_cycle: weak.clone(),
            })),
        });
        Self { inner }
    }

    /// `Start`: starts looking for a connection. The life cycle must be stopped.
    pub fn start(&self) {
        debug_assert!(self.inner.state.get() == State::Stopped);
        self.inner.find_connection();
    }

    /// `GetRemoteDevice`.
    pub fn get_remote_device(&self) -> RemoteDeviceRef {
        self.inner.remote_device.clone()
    }

    /// `GetChannel`: the channel that is kept, or else the channel of the
    /// messenger. `None` if there is neither.
    pub fn get_channel(&self) -> Option<Rc<dyn ClientChannel>> {
        if let Some(channel) = self.inner.channel.borrow().as_ref() {
            return Some(Rc::clone(channel));
        }
        let messenger = self.inner.messenger.borrow();
        let messenger = messenger.as_ref()?;
        messenger.get_channel().map(|channel| Rc::clone(&channel.0))
    }

    /// `GetState`.
    pub fn get_state(&self) -> State {
        self.inner.state.get()
    }

    /// `GetMessenger`: the messenger of the SECURE_CHANNEL_ESTABLISHED state,
    /// or `None`.
    pub fn get_messenger(&self) -> Option<Rc<MessengerImpl<SharedChannel>>> {
        self.inner.messenger.borrow().clone()
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.inner
            .observers
            .borrow_mut()
            .push(Rc::downgrade(observer));
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.inner
            .observers
            .borrow_mut()
            .retain(|existing| !Weak::ptr_eq(existing, &Rc::downgrade(observer)));
    }
}
