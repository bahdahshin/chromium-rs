// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/webauthn/remote_webauthn_message_handler.h` and
//! `.cc`.
//!
//! [`RemoteWebAuthnMessageHandler`] is a named message pipe that carries
//! `RemoteWebAuthn` protobuf messages, and it serves the mojo interfaces
//! `WebAuthnProxy` and `WebAuthnRequestCanceller` for them. The C++ class is a
//! `protocol::NamedMessagePipeHandler`. Here the pipe is
//! [`NamedMessagePipeHandler`], and the overridden methods are its hooks, which
//! [`Hooks`] implements.
//!
//! The C++ `mojo::ReceiverSet` with a request ID as its context is a
//! `ReceiverSet` of one target per request canceller, which holds the message
//! ID. The mojo implementations are small targets that hold a `Weak` to the
//! pipe, so the receivers do not keep the handler alive.
//!
//! The callbacks are removed from their maps before they run. In C++ a
//! callback runs while it is still in its map, and it is erased afterwards.
//! The map lookups that the code makes while a callback runs can therefore
//! see a different state, but only for a message ID that the C++ does not look
//! up again either.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};
use chromium_mojom::remoting::host::mojom::webauthn_proxy::{
    WebAuthnCreateResponse, WebAuthnExceptionDetails, WebAuthnGetResponse, WebAuthnProxy,
    WebAuthnRequestCanceller,
};
use chromium_proto::remoting::proto::remote_webauthn::{
    RemoteWebAuthn, RemoteWebAuthn_CancelRequest, RemoteWebAuthn_CancelResponse,
    RemoteWebAuthn_CreateRequest, RemoteWebAuthn_CreateResponse,
    RemoteWebAuthn_CreateResponse_ResultOneof, RemoteWebAuthn_ExceptionDetails,
    RemoteWebAuthn_GetRequest, RemoteWebAuthn_GetResponse, RemoteWebAuthn_GetResponse_ResultOneof,
    RemoteWebAuthn_IsUvpaaRequest, RemoteWebAuthn_IsUvpaaResponse, RemoteWebAuthn_MessageOneof,
};
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_base_s6::named_message_pipe_handler::{
    NamedMessagePipeHandler, NamedMessagePipeHooks,
};
use remoting_host_s1::webauthn::remote_webauthn_state_change_notifier::RemoteWebAuthnStateChangeNotifier;
use remoting_protocol_s4::message_serialization::parse_message;

/// `CallbackMap<IsUserVerifyingPlatformAuthenticatorAvailableCallback>`.
type IsUvpaaCallback = Box<dyn FnOnce(bool)>;
/// `CallbackMap<CreateCallback>`.
type CreateCallback = Box<dyn FnOnce(Option<WebAuthnCreateResponse>)>;
/// `CallbackMap<GetCallback>`.
type GetCallback = Box<dyn FnOnce(Option<WebAuthnGetResponse>)>;
/// `CallbackMap<CancelCallback>`.
type CancelCallback = Box<dyn FnOnce(bool)>;

/// The pipe that the hooks and the mojo targets use.
type Pipe = NamedMessagePipeHandler<Hooks>;

/// `ProtobufErrorToMojoError()`.
fn protobuf_error_to_mojo_error(
    pb_error: &RemoteWebAuthn_ExceptionDetails,
) -> WebAuthnExceptionDetails {
    WebAuthnExceptionDetails {
        name: pb_error.name().to_string(),
        message: pb_error.message().to_string(),
    }
}

/// `CreateMojoAbortError()`.
fn create_mojo_abort_error() -> WebAuthnExceptionDetails {
    WebAuthnExceptionDetails {
        name: "AbortError".to_string(),
        message: "Request has been canceled by the host.".to_string(),
    }
}

/// `FindAndRunCallback()`: removes the callback for `id` and runs it with
/// `run`. Logs nothing when there is no callback, which the C++ logs as a
/// warning.
fn find_and_run_callback<C>(map: &RefCell<BTreeMap<u64, C>>, id: u64, run: impl FnOnce(C)) {
    let callback = map.borrow_mut().remove(&id);
    if let Some(callback) = callback {
        run(callback);
    }
}

/// The state that the hooks and the mojo targets share. The fields that the
/// C++ class has as members are here.
struct State {
    state_change_notifier: RefCell<Box<dyn RemoteWebAuthnStateChangeNotifier>>,
    receiver_set: ReceiverSet<dyn WebAuthnProxy>,
    /// message ID => mojo callback mappings.
    is_uvpaa_callbacks: RefCell<BTreeMap<u64, IsUvpaaCallback>>,
    create_callbacks: RefCell<BTreeMap<u64, CreateCallback>>,
    get_callbacks: RefCell<BTreeMap<u64, GetCallback>>,
    cancel_callbacks: RefCell<BTreeMap<u64, CancelCallback>>,
    /// The receiver context is the message ID associated with the request to be
    /// canceled. The target of each receiver holds that ID.
    request_cancellers: ReceiverSet<dyn WebAuthnRequestCanceller>,
    /// message ID => receiver ID of the request canceller.
    message_id_to_request_canceller: RefCell<BTreeMap<u64, u64>>,
    current_message_id: Cell<u64>,
}

impl State {
    /// `NotifyWebAuthnStateChange()`. The notifier must not call back into the
    /// handler while it runs, since the notifier is borrowed for the call.
    fn notify_web_authn_state_change(&self) {
        self.state_change_notifier
            .borrow_mut()
            .notify_state_change();
    }

    /// `AssignNextMessageId()`.
    fn assign_next_message_id(&self) -> u64 {
        let id = self.current_message_id.get();
        self.current_message_id.set(id.wrapping_add(1));
        id
    }

    /// `IsUserVerifyingPlatformAuthenticatorAvailable()`.
    fn is_user_verifying_platform_authenticator_available(
        &self,
        pipe: &Pipe,
        callback: IsUvpaaCallback,
    ) {
        let id = self.assign_next_message_id();
        self.is_uvpaa_callbacks.borrow_mut().insert(id, callback);

        let remote_webauthn = RemoteWebAuthn {
            id: Some(id),
            // This simply creates the is_uvpaa_request.
            message: Some(RemoteWebAuthn_MessageOneof::IsUvpaaRequest(
                RemoteWebAuthn_IsUvpaaRequest::default(),
            )),
            ..Default::default()
        };
        pipe.send(&remote_webauthn, Box::new(|| {}));
    }

    /// `Create()`.
    fn create(
        &self,
        pipe: &Rc<Pipe>,
        request_data: String,
        request_canceller: PendingReceiver<dyn WebAuthnRequestCanceller>,
        callback: CreateCallback,
    ) {
        let id = self.assign_next_message_id();
        self.create_callbacks.borrow_mut().insert(id, callback);
        self.add_request_canceller(pipe, id, request_canceller);

        let remote_webauthn = RemoteWebAuthn {
            id: Some(id),
            message: Some(RemoteWebAuthn_MessageOneof::CreateRequest(
                RemoteWebAuthn_CreateRequest {
                    request_details_json: Some(request_data),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        pipe.send(&remote_webauthn, Box::new(|| {}));
    }

    /// `Get()`.
    fn get(
        &self,
        pipe: &Rc<Pipe>,
        request_data: String,
        request_canceller: PendingReceiver<dyn WebAuthnRequestCanceller>,
        callback: GetCallback,
    ) {
        let id = self.assign_next_message_id();
        self.get_callbacks.borrow_mut().insert(id, callback);
        self.add_request_canceller(pipe, id, request_canceller);

        let remote_webauthn = RemoteWebAuthn {
            id: Some(id),
            message: Some(RemoteWebAuthn_MessageOneof::GetRequest(
                RemoteWebAuthn_GetRequest {
                    request_details_json: Some(request_data),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        pipe.send(&remote_webauthn, Box::new(|| {}));
    }

    /// `Cancel()`, for the request with `message_id`, which is the context of
    /// the request canceller that was called.
    fn cancel(&self, pipe: &Pipe, message_id: u64, callback: CancelCallback) {
        let id = message_id;

        if !self.create_callbacks.borrow().contains_key(&id)
            && !self.get_callbacks.borrow().contains_key(&id)
        {
            // The C++ logs an error here.
            callback(false);
            self.remove_request_canceller_by_message_id(id);
            return;
        }

        self.cancel_callbacks.borrow_mut().insert(id, callback);

        let remote_webauthn = RemoteWebAuthn {
            id: Some(id),
            // This creates an empty cancel request.
            message: Some(RemoteWebAuthn_MessageOneof::CancelRequest(
                RemoteWebAuthn_CancelRequest::default(),
            )),
            ..Default::default()
        };
        pipe.send(&remote_webauthn, Box::new(|| {}));
    }

    /// `AddReceiver()`, after the check that the pipe is connected.
    fn add_receiver(&self, pipe: &Rc<Pipe>, receiver: PendingReceiver<dyn WebAuthnProxy>) {
        let target: Rc<dyn WebAuthnProxy> = Rc::new(ProxyTarget {
            pipe: Rc::downgrade(pipe),
        });
        self.receiver_set.add(target, receiver);
    }

    /// `ClearReceivers()`. The callbacks are dropped after their maps are
    /// released, since dropping one can run code.
    fn clear_receivers(&self) {
        self.receiver_set.clear();
        self.request_cancellers.clear();
        self.message_id_to_request_canceller.borrow_mut().clear();
        let is_uvpaa = std::mem::take(&mut *self.is_uvpaa_callbacks.borrow_mut());
        drop(is_uvpaa);
        let create = std::mem::take(&mut *self.create_callbacks.borrow_mut());
        drop(create);
        let get = std::mem::take(&mut *self.get_callbacks.borrow_mut());
        drop(get);
        let cancel = std::mem::take(&mut *self.cancel_callbacks.borrow_mut());
        drop(cancel);
    }

    /// `AddRequestCanceller()`.
    fn add_request_canceller(
        &self,
        pipe: &Rc<Pipe>,
        message_id: u64,
        request_canceller: PendingReceiver<dyn WebAuthnRequestCanceller>,
    ) {
        let target: Rc<dyn WebAuthnRequestCanceller> = Rc::new(RequestCancellerTarget {
            pipe: Rc::downgrade(pipe),
            message_id,
        });
        let receiver_id = self.request_cancellers.add(target, request_canceller);
        self.message_id_to_request_canceller
            .borrow_mut()
            .insert(message_id, receiver_id);
    }

    /// `RemoveRequestCancellerByMessageId()`.
    fn remove_request_canceller_by_message_id(&self, message_id: u64) {
        let receiver_id = self
            .message_id_to_request_canceller
            .borrow_mut()
            .remove(&message_id);
        if let Some(receiver_id) = receiver_id {
            self.request_cancellers.remove(receiver_id);
        }
        // Otherwise the C++ logs a warning that there is no receiver.
    }

    /// `OnRequestCancellerDisconnected()`. The C++ erases the entry for the
    /// context of the receiver that disconnected, which is looked up here by
    /// receiver ID.
    fn on_request_canceller_disconnected(&self, receiver_id: u64) {
        let mut map = self.message_id_to_request_canceller.borrow_mut();
        let message_id = map
            .iter()
            .find(|(_, id)| **id == receiver_id)
            .map(|(message_id, _)| *message_id);
        if let Some(message_id) = message_id {
            map.remove(&message_id);
        }
    }

    /// `OnIsUvpaaResponse()`.
    fn on_is_uvpaa_response(&self, id: u64, response: &RemoteWebAuthn_IsUvpaaResponse) {
        find_and_run_callback(&self.is_uvpaa_callbacks, id, |callback| {
            callback(response.is_available())
        });
    }

    /// `OnCreateResponse()`.
    fn on_create_response(&self, id: u64, response: &RemoteWebAuthn_CreateResponse) {
        // A response without a result is a null response, which is still valid
        // according to the spec.
        let mojo_response = match &response.result {
            Some(RemoteWebAuthn_CreateResponse_ResultOneof::Error(error)) => Some(
                WebAuthnCreateResponse::ErrorDetails(protobuf_error_to_mojo_error(error)),
            ),
            Some(RemoteWebAuthn_CreateResponse_ResultOneof::ResponseJson(json)) => {
                Some(WebAuthnCreateResponse::ResponseData(json.clone()))
            }
            None => None,
        };

        self.remove_request_canceller_by_message_id(id);
        find_and_run_callback(&self.create_callbacks, id, |callback| {
            callback(mojo_response)
        });
    }

    /// `OnGetResponse()`.
    fn on_get_response(&self, id: u64, response: &RemoteWebAuthn_GetResponse) {
        let mojo_response = match &response.result {
            Some(RemoteWebAuthn_GetResponse_ResultOneof::Error(error)) => Some(
                WebAuthnGetResponse::ErrorDetails(protobuf_error_to_mojo_error(error)),
            ),
            Some(RemoteWebAuthn_GetResponse_ResultOneof::ResponseJson(json)) => {
                Some(WebAuthnGetResponse::ResponseData(json.clone()))
            }
            None => None,
        };

        self.remove_request_canceller_by_message_id(id);
        find_and_run_callback(&self.get_callbacks, id, |callback| callback(mojo_response));
    }

    /// `OnCancelResponse()`.
    fn on_cancel_response(&self, id: u64, response: &RemoteWebAuthn_CancelResponse) {
        if !response.was_canceled() {
            // The C++ logs a warning here.
            find_and_run_callback(&self.cancel_callbacks, id, |callback| callback(false));
            // Don't remove request canceller here since cancelation might succeed after
            // retrying.
            return;
        }

        let cancelling_create_request = self.create_callbacks.borrow().contains_key(&id);
        let cancelling_get_request = self.get_callbacks.borrow().contains_key(&id);

        if cancelling_create_request || cancelling_get_request {
            find_and_run_callback(&self.cancel_callbacks, id, |callback| callback(true));
            if cancelling_create_request {
                find_and_run_callback(&self.create_callbacks, id, |callback| {
                    callback(Some(WebAuthnCreateResponse::ErrorDetails(
                        create_mojo_abort_error(),
                    )))
                });
            }
            if cancelling_get_request {
                // The ID should belong to only one callback list.
                debug_assert!(!cancelling_create_request);
                find_and_run_callback(&self.get_callbacks, id, |callback| {
                    callback(Some(WebAuthnGetResponse::ErrorDetails(
                        create_mojo_abort_error(),
                    )))
                });
            }
            self.remove_request_canceller_by_message_id(id);
            return;
        }

        // The C++ logs a warning that there is no cancelable request.
        find_and_run_callback(&self.cancel_callbacks, id, |callback| callback(false));
        self.remove_request_canceller_by_message_id(id);
    }
}

/// The hooks of the pipe: the derived part of the C++ class.
pub struct Hooks {
    state: Rc<State>,
}

impl NamedMessagePipeHooks for Hooks {
    /// `OnConnected()`.
    fn on_connected(&self, _handler: &NamedMessagePipeHandler<Self>) {
        self.state.notify_web_authn_state_change();
    }

    /// `OnIncomingMessage()`.
    fn on_incoming_message(
        &self,
        _handler: &NamedMessagePipeHandler<Self>,
        message: Box<CompoundBuffer>,
    ) {
        let Some(remote_webauthn) = parse_message::<RemoteWebAuthn>(&message) else {
            // The C++ logs an error here.
            return;
        };
        let Some(id) = remote_webauthn.id else {
            // The C++ logs an error here: the response has no message ID.
            return;
        };
        match &remote_webauthn.message {
            Some(RemoteWebAuthn_MessageOneof::IsUvpaaResponse(response)) => {
                self.state.on_is_uvpaa_response(id, response);
            }
            Some(RemoteWebAuthn_MessageOneof::CreateResponse(response)) => {
                self.state.on_create_response(id, response);
            }
            Some(RemoteWebAuthn_MessageOneof::GetResponse(response)) => {
                self.state.on_get_response(id, response);
            }
            Some(RemoteWebAuthn_MessageOneof::CancelResponse(response)) => {
                self.state.on_cancel_response(id, response);
            }
            // The C++ logs an error for any other message case, which includes
            // a request, which the host does not expect to receive.
            _ => {}
        }
    }

    /// `OnDisconnecting()`.
    fn on_disconnecting(&self, _handler: &NamedMessagePipeHandler<Self>) {
        // Run mojo callbacks with error/default response then clean them up.
        let is_uvpaa = std::mem::take(&mut *self.state.is_uvpaa_callbacks.borrow_mut());
        for (_, callback) in is_uvpaa {
            callback(false);
        }
        // The C++ logs the number of bound receivers here.
        self.state.receiver_set.clear();

        self.state.notify_web_authn_state_change();
    }
}

/// The target of a `WebAuthnProxy` receiver. It is the C++ handler, which the
/// receiver set points to, so it holds the pipe as a `Weak`.
struct ProxyTarget {
    pipe: Weak<Pipe>,
}

impl WebAuthnProxy for ProxyTarget {
    fn is_user_verifying_platform_authenticator_available(&self, callback: Box<dyn FnOnce(bool)>) {
        if let Some(pipe) = self.pipe.upgrade() {
            pipe.derived()
                .state
                .is_user_verifying_platform_authenticator_available(&pipe, callback);
        }
    }

    fn create(
        &self,
        request_data: String,
        request_canceller: PendingReceiver<dyn WebAuthnRequestCanceller>,
        callback: Box<dyn FnOnce(Option<WebAuthnCreateResponse>)>,
    ) {
        if let Some(pipe) = self.pipe.upgrade() {
            let state = Rc::clone(&pipe.derived().state);
            state.create(&pipe, request_data, request_canceller, callback);
        }
    }

    fn get(
        &self,
        request_data: String,
        request_canceller: PendingReceiver<dyn WebAuthnRequestCanceller>,
        callback: Box<dyn FnOnce(Option<WebAuthnGetResponse>)>,
    ) {
        if let Some(pipe) = self.pipe.upgrade() {
            let state = Rc::clone(&pipe.derived().state);
            state.get(&pipe, request_data, request_canceller, callback);
        }
    }
}

/// The target of a `WebAuthnRequestCanceller` receiver. Its context is the
/// message ID of the request that it cancels.
struct RequestCancellerTarget {
    pipe: Weak<Pipe>,
    message_id: u64,
}

impl WebAuthnRequestCanceller for RequestCancellerTarget {
    fn cancel(&self, callback: Box<dyn FnOnce(bool)>) {
        if let Some(pipe) = self.pipe.upgrade() {
            let state = Rc::clone(&pipe.derived().state);
            state.cancel(&pipe, self.message_id, callback);
        }
    }
}

/// `RemoteWebAuthnMessageHandler`: the named message pipe that carries the
/// WebAuthn requests of the remote client, and the mojo interfaces for them.
pub struct RemoteWebAuthnMessageHandler {
    pipe: Rc<Pipe>,
}

impl RemoteWebAuthnMessageHandler {
    /// Creates the handler on `pipe`, with the name `name`. The pipe is started
    /// with the handler as its event handler. The handler is shared with a
    /// `Weak` by the pipe, so the caller must keep the returned `Rc`.
    pub fn new(
        name: &str,
        pipe: Box<dyn MessagePipe<CompoundBuffer>>,
        state_change_notifier: Box<dyn RemoteWebAuthnStateChangeNotifier>,
    ) -> Rc<Self> {
        let state = Rc::new(State {
            state_change_notifier: RefCell::new(state_change_notifier),
            receiver_set: ReceiverSet::default(),
            is_uvpaa_callbacks: RefCell::default(),
            create_callbacks: RefCell::default(),
            get_callbacks: RefCell::default(),
            cancel_callbacks: RefCell::default(),
            request_cancellers: ReceiverSet::default(),
            message_id_to_request_canceller: RefCell::default(),
            current_message_id: Cell::new(0),
        });
        // The C++ receiver set of the WebAuthnProxy receivers only logs when a
        // receiver disconnects. The log is left out.
        let weak_state = Rc::downgrade(&state);
        state
            .request_cancellers
            .set_disconnect_handler(move |receiver_id| {
                if let Some(state) = weak_state.upgrade() {
                    state.on_request_canceller_disconnected(receiver_id);
                }
            });
        Rc::new(Self {
            pipe: NamedMessagePipeHandler::new(name, pipe, Hooks { state }),
        })
    }

    /// Returns a `Weak` to this handler, which is the C++ `GetWeakPtr()`.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// The pipe that carries the messages.
    pub fn pipe(&self) -> &NamedMessagePipeHandler<Hooks> {
        &self.pipe
    }

    /// `connected()`: whether the pipe is open.
    pub fn connected(&self) -> bool {
        self.pipe.connected()
    }

    /// `OnConnected()`, the hook of the pipe, which is called when the pipe is
    /// open. The pipe calls it through its hooks.
    pub fn on_connected(&self) {
        self.pipe.derived().on_connected(&self.pipe);
    }

    /// `OnIncomingMessage()`, the hook of the pipe for a received message.
    pub fn on_incoming_message(&self, message: Box<CompoundBuffer>) {
        self.pipe.derived().on_incoming_message(&self.pipe, message);
    }

    /// `OnDisconnecting()`, the hook of the pipe, which is called when the pipe
    /// closes.
    pub fn on_disconnecting(&self) {
        self.pipe.derived().on_disconnecting(&self.pipe);
    }

    /// `WebAuthnProxy::IsUserVerifyingPlatformAuthenticatorAvailable()`.
    pub fn is_user_verifying_platform_authenticator_available(
        &self,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        self.pipe
            .derived()
            .state
            .is_user_verifying_platform_authenticator_available(&self.pipe, callback);
    }

    /// `WebAuthnProxy::Create()`.
    pub fn create(
        &self,
        request_data: String,
        request_canceller: PendingReceiver<dyn WebAuthnRequestCanceller>,
        callback: Box<dyn FnOnce(Option<WebAuthnCreateResponse>)>,
    ) {
        let state = Rc::clone(&self.pipe.derived().state);
        state.create(&self.pipe, request_data, request_canceller, callback);
    }

    /// `WebAuthnProxy::Get()`.
    pub fn get(
        &self,
        request_data: String,
        request_canceller: PendingReceiver<dyn WebAuthnRequestCanceller>,
        callback: Box<dyn FnOnce(Option<WebAuthnGetResponse>)>,
    ) {
        let state = Rc::clone(&self.pipe.derived().state);
        state.get(&self.pipe, request_data, request_canceller, callback);
    }

    /// `WebAuthnRequestCanceller::Cancel()` of the request `message_id`. The C++
    /// takes the message ID from the receiver context, which the caller passes
    /// here.
    pub fn cancel(&self, message_id: u64, callback: Box<dyn FnOnce(bool)>) {
        self.pipe
            .derived()
            .state
            .cancel(&self.pipe, message_id, callback);
    }

    /// `AddReceiver()`. A receiver that is added while the pipe is not connected
    /// is dropped, which closes it.
    pub fn add_receiver(&self, receiver: PendingReceiver<dyn WebAuthnProxy>) {
        if !self.pipe.connected() {
            // The C++ logs a warning here.
            return;
        }
        let state = Rc::clone(&self.pipe.derived().state);
        state.add_receiver(&self.pipe, receiver);
    }

    /// `ClearReceivers()`.
    pub fn clear_receivers(&self) {
        self.pipe.derived().state.clear_receivers();
    }

    /// `NotifyWebAuthnStateChange()`: notifies the WebAuthn proxy extension that
    /// the availability of WebAuthn proxying may have changed.
    pub fn notify_web_authn_state_change(&self) {
        self.pipe.derived().state.notify_web_authn_state_change();
    }
}

impl Drop for RemoteWebAuthnMessageHandler {
    /// `~RemoteWebAuthnMessageHandler()`: the handler must be closed first.
    fn drop(&mut self) {
        debug_assert!(!self.pipe.connected());
    }
}

#[cfg(test)]
mod tests;
