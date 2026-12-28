// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/proximity_auth/messenger_impl.{h,cc}`.
//!
//! [`MessengerImpl`] relays the Easy Unlock messages over a
//! [`ClientChannel`]. It is an observer of the channel, as in C++, through
//! [`ChannelObserver`], which holds the messenger's state weakly. The state is in
//! [`Core`], behind an `Rc`, so that the callbacks of the channel can reach it.
//! The C++ `PA_LOG` messages are not written.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromeos_ash_s16::client_channel::{ClientChannel, ClientChannelObserver};
use chromeos_ash_s3::messenger_observer::MessengerObserver;
use chromeos_ash_s5::proximity_auth::messenger::Messenger;
use chromeos_ash_s8::proximity_auth::remote_status_update::RemoteStatusUpdate;
use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, JsonOptions, Value};

/// The key name of the JSON field for the message type.
const TYPE_KEY: &str = "type";
/// The key name of the JSON field for the name of a local event.
const NAME_KEY: &str = "name";

/// The types of messages that can be sent and received.
const MESSAGE_TYPE_LOCAL_EVENT: &str = "event";
const MESSAGE_TYPE_REMOTE_STATUS_UPDATE: &str = "status_update";
const MESSAGE_TYPE_UNLOCK_REQUEST: &str = "unlock_request";
const MESSAGE_TYPE_UNLOCK_RESPONSE: &str = "unlock_response";

/// The name for an unlock event originating from the local device.
const UNLOCK_EVENT_NAME: &str = "easy_unlock";

/// `proximity_auth::MessengerObserver`, as observers are held: the messenger
/// calls the methods, which take `&mut self`, through a `RefCell`.
pub type MessengerObserverCell =
    RefCell<dyn MessengerObserver<RemoteStatusUpdate = RemoteStatusUpdate>>;

/// `MessengerImpl::PendingMessage`: a message that has not been sent yet, or that
/// waits for a response from the remote device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PendingMessage {
    /// The message, serialized as JSON.
    json_message: Vec<u8>,
    /// The message type. It is read from `json_message`, and stored for convenience.
    message_type: String,
}

impl PendingMessage {
    /// `PendingMessage(const base::DictValue& message)`.
    fn from_dict(message: &Dict) -> Self {
        Self {
            json_message: Value::Dict(message.clone()).to_json().into_bytes(),
            message_type: get_message_type(message),
        }
    }

    /// `PendingMessage(const std::string& message)`: the message is kept as it is,
    /// and its type is empty. The C++ code never calls this constructor, so it is
    /// compiled for the tests only.
    #[cfg(test)]
    fn from_json_string(message: &[u8]) -> Self {
        Self {
            json_message: message.to_vec(),
            message_type: String::new(),
        }
    }
}

/// `GetMessageType`: the type of `message`, or an empty string when it has none.
/// It is only called on messages that the messenger builds.
fn get_message_type(message: &Dict) -> String {
    message
        .get(TYPE_KEY)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The state of the messenger, which the channel callbacks share.
struct Core<C: ClientChannel> {
    /// Authenticated end-to-end channel used to communicate with the remote device.
    channel: C,
    /// The registered observers of the messenger.
    observers: ObserverList<MessengerObserverCell>,
    /// Queue of messages to send to the remote device.
    queued_messages: RefCell<VecDeque<PendingMessage>>,
    /// The current message being sent or waiting on the remote device for a
    /// response. `None` if there is no message currently in this state.
    pending_message: RefCell<Option<PendingMessage>>,
    /// Set when the owning [`MessengerImpl`] is dropped. The callbacks check it
    /// after they call the observers, as the observers may drop the messenger.
    destroyed: Cell<bool>,
}

impl<C: ClientChannel + 'static> Core<C> {
    /// `ProcessMessageQueue`: pops the first queued message and sends it to the
    /// remote device.
    fn process_message_queue(self: &Rc<Self>) {
        let has_pending = self.pending_message.borrow().is_some();
        let has_queued = !self.queued_messages.borrow().is_empty();
        if has_pending || !has_queued {
            return;
        }
        if self.channel.is_disconnected() {
            return;
        }

        let Some(message) = self.queued_messages.borrow_mut().pop_front() else {
            return;
        };
        let payload = message.json_message.clone();
        *self.pending_message.borrow_mut() = Some(message);

        let weak = Rc::downgrade(self);
        // The result of SendMessage is not used, as in C++.
        let _started = self.channel.send_message(
            &payload,
            Box::new(move || {
                if let Some(core) = weak.upgrade() {
                    core.on_send_message_result(true);
                }
            }),
        );
    }

    /// `HandleRemoteStatusUpdateMessage`: parses the update and tells the observers.
    fn handle_remote_status_update_message(&self, message: &Dict) {
        // LOG(ERROR) when the update cannot be parsed.
        let Some(status_update) = RemoteStatusUpdate::deserialize(message) else {
            return;
        };
        self.observers.notify(|observer| {
            observer
                .borrow_mut()
                .on_remote_status_update(&status_update)
        });
    }

    /// `HandleUnlockResponseMessage`: the unlock request succeeded.
    fn handle_unlock_response_message(&self) {
        self.observers
            .notify(|observer| observer.borrow_mut().on_unlock_response(true));
    }

    /// `OnDisconnected`.
    fn on_disconnected(&self) {
        self.observers
            .notify(|observer| observer.borrow_mut().on_disconnected());
    }

    /// `HandleMessage`: parses a message received from the remote device.
    fn handle_message(self: &Rc<Self>, message: &[u8]) {
        // The decoded message should be a JSON string. An object is needed.
        let Some(Value::Dict(message_value)) = std::str::from_utf8(message)
            .ok()
            .and_then(|text| Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS))
        else {
            // LOG(ERROR): unable to parse the message as JSON.
            return;
        };

        // LOG(ERROR) when the type key is missing.
        let Some(message_type) = message_value.get(TYPE_KEY).and_then(Value::as_str) else {
            return;
        };
        let message_type = message_type.to_owned();

        // Remote status updates can be received out of the blue.
        if message_type == MESSAGE_TYPE_REMOTE_STATUS_UPDATE {
            self.handle_remote_status_update_message(&message_value);
            return;
        }

        // All other messages should only be received in response to a message that
        // the messenger sent.
        let pending_type = {
            let pending = self.pending_message.borrow();
            match pending.as_ref() {
                Some(pending) => pending.message_type.clone(),
                None => {
                    // LOG(WARNING): unexpected message received.
                    return;
                }
            }
        };

        let expected_type = if pending_type == MESSAGE_TYPE_UNLOCK_REQUEST {
            MESSAGE_TYPE_UNLOCK_RESPONSE
        } else {
            // LOG(ERROR): a response was received from an unexpected message type.
            // No other message type expects a response, so nothing is expected.
            ""
        };
        if expected_type.is_empty() || message_type != expected_type {
            // LOG(ERROR): unexpected type of the message.
            return;
        }

        // The expected type is the unlock response.
        self.handle_unlock_response_message();

        *self.pending_message.borrow_mut() = None;
        self.process_message_queue();
    }

    /// `OnSendMessageResult`: the message was sent, or it could not be sent.
    fn on_send_message_result(self: &Rc<Self>, success: bool) {
        let pending_type = {
            let pending = self.pending_message.borrow();
            match pending.as_ref() {
                Some(pending) => pending.message_type.clone(),
                None => {
                    // LOG(ERROR): unexpected message sent.
                    return;
                }
            }
        };

        // In the common case, wait for a response from the remote device. Do not
        // wait if the message could not be sent, as there will be no response.
        // Likewise, do not wait for a response to local event messages.
        if success && pending_type != MESSAGE_TYPE_LOCAL_EVENT {
            return;
        }

        // Notify observers of a failure to send the unlock request. For local
        // events, notify on success right away, as there is no response.
        if pending_type == MESSAGE_TYPE_UNLOCK_REQUEST {
            self.observers
                .notify(|observer| observer.borrow_mut().on_unlock_response(false));
        } else if pending_type == MESSAGE_TYPE_LOCAL_EVENT {
            self.observers
                .notify(|observer| observer.borrow_mut().on_unlock_event_sent(success));
        }
        // LOG(ERROR) for a message of an unknown type.

        // An observer may have dropped the messenger.
        if self.destroyed.get() {
            return;
        }

        *self.pending_message.borrow_mut() = None;
        self.process_message_queue();
    }

    /// Adds a message to the end of the queue.
    fn enqueue(&self, message: PendingMessage) {
        self.queued_messages.borrow_mut().push_back(message);
    }
}

/// The observer of the channel, which forwards its events to the messenger. It
/// holds the messenger's state weakly, as `ScopedObservation` does.
struct ChannelObserver<C: ClientChannel> {
    core: Weak<Core<C>>,
}

impl<C: ClientChannel + 'static> ClientChannelObserver for ChannelObserver<C> {
    fn on_disconnected(&self) {
        if let Some(core) = self.core.upgrade() {
            core.on_disconnected();
        }
    }

    fn on_message_received(&self, payload: &[u8]) {
        if let Some(core) = self.core.upgrade() {
            core.handle_message(payload);
        }
    }
}

/// `MessengerImpl`: sends and receives the Easy Unlock messages over a channel.
pub struct MessengerImpl<C: ClientChannel + 'static> {
    core: Rc<Core<C>>,
    // Keeps the observer of the channel alive. The channel holds it weakly.
    _channel_observer: Rc<dyn ClientChannelObserver>,
}

impl<C: ClientChannel + 'static> MessengerImpl<C> {
    /// Constructs a messenger that sends and receives messages over `channel`. It
    /// begins observing messages as soon as it is constructed.
    ///
    /// # Panics
    ///
    /// Debug builds panic when the channel is already disconnected, as `DCHECK` does.
    pub fn new(channel: C) -> Self {
        debug_assert!(!channel.is_disconnected());
        let core = Rc::new(Core {
            channel,
            observers: ObserverList::default(),
            queued_messages: RefCell::new(VecDeque::new()),
            pending_message: RefCell::new(None),
            destroyed: Cell::new(false),
        });
        let channel_observer: Rc<dyn ClientChannelObserver> = Rc::new(ChannelObserver {
            core: Rc::downgrade(&core),
        });
        core.channel.add_observer(&channel_observer);
        Self {
            core,
            _channel_observer: channel_observer,
        }
    }
}

impl<C: ClientChannel + 'static> Drop for MessengerImpl<C> {
    fn drop(&mut self) {
        self.core.destroyed.set(true);
    }
}

impl<C: ClientChannel + 'static> Messenger for MessengerImpl<C> {
    type Observer = MessengerObserverCell;
    type Channel = C;

    fn add_observer(&self, observer: &Rc<MessengerObserverCell>) {
        self.core.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<MessengerObserverCell>) {
        self.core.observers.remove(observer);
    }

    fn dispatch_unlock_event(&self) {
        let mut message = Dict::new();
        message.insert(
            TYPE_KEY.to_owned(),
            Value::String(MESSAGE_TYPE_LOCAL_EVENT.to_owned()),
        );
        message.insert(
            NAME_KEY.to_owned(),
            Value::String(UNLOCK_EVENT_NAME.to_owned()),
        );
        self.core.enqueue(PendingMessage::from_dict(&message));
        self.core.process_message_queue();
    }

    fn request_unlock(&self) {
        let mut message = Dict::new();
        message.insert(
            TYPE_KEY.to_owned(),
            Value::String(MESSAGE_TYPE_UNLOCK_REQUEST.to_owned()),
        );
        self.core.enqueue(PendingMessage::from_dict(&message));
        self.core.process_message_queue();
    }

    fn get_channel(&self) -> Option<&C> {
        if self.core.channel.is_disconnected() {
            return None;
        }
        Some(&self.core.channel)
    }
}

#[cfg(test)]
mod object_tests;
