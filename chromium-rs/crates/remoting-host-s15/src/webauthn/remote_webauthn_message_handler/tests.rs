// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/webauthn/remote_webauthn_message_handler_unittest.cc`.
//!
//! The C++ tests use `protocol::FakeMessagePipe` with `asynchronous = false`,
//! which is in `remoting/protocol` and is not ported in any slice. The fake
//! below is the same for that mode: the sends are recorded and their `done`
//! runs at once, and the events of the pipe are delivered at once. The mojo
//! calls are posted to a `TaskQueue`, so each `FlushForTesting()` of the C++
//! tests is a `run_until_idle()` here. The reply callbacks of the tests run as
//! soon as the handler calls them, as the bindings document says.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, Remote};
use chromium_mojom::remoting::host::mojom::webauthn_proxy::{
    WebAuthnCreateResponse, WebAuthnExceptionDetails, WebAuthnGetResponse, WebAuthnProxy,
    WebAuthnRequestCanceller,
};
use chromium_proto::remoting::proto::remote_webauthn::{
    RemoteWebAuthn, RemoteWebAuthn_CancelResponse, RemoteWebAuthn_CreateResponse,
    RemoteWebAuthn_CreateResponse_ResultOneof, RemoteWebAuthn_ExceptionDetails,
    RemoteWebAuthn_GetResponse, RemoteWebAuthn_GetResponse_ResultOneof,
    RemoteWebAuthn_IsUvpaaResponse, RemoteWebAuthn_MessageOneof,
};
use chromium_proto::wire::Message;
use remoting_base_s2::protocol::message_pipe::{MessageLite, MessagePipe, MessagePipeEventHandler};
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_host_s1::webauthn::remote_webauthn_state_change_notifier::RemoteWebAuthnStateChangeNotifier;

use super::RemoteWebAuthnMessageHandler;

/// The state of the fake pipe, shared with its wrapper that the handler owns.
#[derive(Default)]
struct FakeState {
    handler: Option<Weak<dyn MessagePipeEventHandler<CompoundBuffer>>>,
    pipe_opened: bool,
    sent_messages: Vec<Vec<u8>>,
}

/// `FakeMessagePipe`, for the synchronous mode.
#[derive(Clone, Default)]
struct FakeMessagePipe {
    state: Rc<RefCell<FakeState>>,
}

impl FakeMessagePipe {
    fn handler(&self) -> Option<Rc<dyn MessagePipeEventHandler<CompoundBuffer>>> {
        let weak = self.state.borrow().handler.clone();
        weak.and_then(|weak| weak.upgrade())
    }

    /// `Wrap()`: the pipe that the handler takes.
    fn wrap(&self) -> Box<dyn MessagePipe<CompoundBuffer>> {
        Box::new(FakeWrapper { fake: self.clone() })
    }

    /// `OpenPipe()`.
    fn open_pipe(&self) {
        {
            let mut state = self.state.borrow_mut();
            assert!(!state.pipe_opened);
            state.pipe_opened = true;
        }
        if let Some(handler) = self.handler() {
            handler.on_message_pipe_open();
        }
    }

    /// `ClosePipe()`.
    fn close_pipe(&self) {
        {
            let mut state = self.state.borrow_mut();
            assert!(state.pipe_opened);
            state.pipe_opened = false;
        }
        if let Some(handler) = self.handler() {
            handler.on_message_pipe_closed();
        }
    }

    /// `Receive()`.
    fn receive(&self, mut message: Box<CompoundBuffer>) {
        message.lock();
        if let Some(handler) = self.handler() {
            handler.on_message_received(message);
        }
    }

    /// `ReceiveProtobufMessage()`.
    fn receive_protobuf_message(&self, message: &RemoteWebAuthn) {
        let mut data = Vec::new();
        message.encode_to(&mut data);
        let mut buffer = CompoundBuffer::new();
        buffer.append_copy_of(&data);
        self.receive(Box::new(buffer));
    }

    /// `sent_messages()`, in the order they were sent.
    fn sent_messages(&self) -> Vec<Vec<u8>> {
        self.state.borrow().sent_messages.clone()
    }
}

/// The owner end of a [`FakeMessagePipe`], which the handler takes.
struct FakeWrapper {
    fake: FakeMessagePipe,
}

impl MessagePipe<CompoundBuffer> for FakeWrapper {
    fn start(&mut self, event_handler: Weak<dyn MessagePipeEventHandler<CompoundBuffer>>) {
        self.fake.state.borrow_mut().handler = Some(event_handler);
    }

    /// `Send()`: records the serialized message and runs `done` at once.
    fn send(&mut self, message: &dyn MessageLite, done: Box<dyn FnOnce()>) {
        {
            let mut state = self.fake.state.borrow_mut();
            assert!(state.pipe_opened);
            let mut data = Vec::new();
            message.serialize_to(&mut data);
            state.sent_messages.push(data);
        }
        done();
    }
}

/// The state change notifier of the tests. It counts the notifications, which
/// is what the C++ mock checks with `EXPECT_CALL`.
struct CountingNotifier {
    count: Rc<Cell<u32>>,
}

impl RemoteWebAuthnStateChangeNotifier for CountingNotifier {
    fn notify_state_change(&mut self) {
        self.count.set(self.count.get() + 1);
    }
}

/// The class `RemoteWebAuthnMessageHandlerTest`.
struct Fixture {
    queue: TaskQueue,
    fake_pipe: FakeMessagePipe,
    notify_count: Rc<Cell<u32>>,
    message_handler: Rc<RemoteWebAuthnMessageHandler>,
}

impl Fixture {
    /// `SetUp()`: the constructor, then the pipe is opened, which notifies once.
    fn new() -> Self {
        let queue = TaskQueue::default();
        let fake_pipe = FakeMessagePipe::default();
        let notify_count = Rc::new(Cell::new(0));
        // Lifetime of the handler is controlled by the fixture.
        let message_handler = RemoteWebAuthnMessageHandler::new(
            "fake name",
            fake_pipe.wrap(),
            Box::new(CountingNotifier {
                count: Rc::clone(&notify_count),
            }),
        );
        fake_pipe.open_pipe();
        assert_eq!(notify_count.get(), 1);
        Self {
            queue,
            fake_pipe,
            notify_count,
            message_handler,
        }
    }

    /// `AddReceiverAndPassRemote()`.
    fn add_receiver_and_pass_remote(&self) -> Remote<dyn WebAuthnProxy> {
        let (remote, receiver) = bindings::pipe::<dyn WebAuthnProxy>(&self.queue);
        self.message_handler.add_receiver(receiver);
        remote.bind()
    }

    /// `GetLatestSentMessage()`.
    fn latest_sent_message(&self) -> RemoteWebAuthn {
        let sent = self.fake_pipe.sent_messages();
        let data = sent.last().expect("a message was sent");
        RemoteWebAuthn::decode(data).expect("the sent message parses")
    }

    /// `FlushForTesting()` of the remote: runs the posted calls.
    fn flush(&self) {
        self.queue.run_until_idle();
    }
}

impl Drop for Fixture {
    /// `TearDown()`: closes the pipe, which notifies once more.
    fn drop(&mut self) {
        self.fake_pipe.close_pipe();
    }
}

/// Makes a `RemoteWebAuthn` with `id` and the message `message`.
fn response(id: u64, message: RemoteWebAuthn_MessageOneof) -> RemoteWebAuthn {
    RemoteWebAuthn {
        id: Some(id),
        message: Some(message),
        ..Default::default()
    }
}

/// The `request_details_json` of a create or get request.
fn request_json(request: &RemoteWebAuthn) -> Option<String> {
    match &request.message {
        Some(RemoteWebAuthn_MessageOneof::CreateRequest(create)) => {
            create.request_details_json.clone()
        }
        Some(RemoteWebAuthn_MessageOneof::GetRequest(get)) => get.request_details_json.clone(),
        _ => None,
    }
}

/// An error that the protobuf carries: `ExceptionDetails` with `name` and
/// `message`.
fn exception(name: &str, message: &str) -> RemoteWebAuthn_ExceptionDetails {
    RemoteWebAuthn_ExceptionDetails {
        name: Some(name.to_string()),
        message: Some(message.to_string()),
        ..Default::default()
    }
}

/// Shared slot for the result of a reply callback.
type Slot<T> = Rc<RefCell<Option<T>>>;

#[test]
fn notify_web_authn_state_change() {
    let fixture = Fixture::new();

    fixture.message_handler.notify_web_authn_state_change();

    assert_eq!(fixture.notify_count.get(), 2);
}

#[test]
fn is_uvpaa() {
    let fixture = Fixture::new();
    let result: Slot<bool> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let slot = Rc::clone(&result);
    remote.call(move |proxy| {
        proxy.is_user_verifying_platform_authenticator_available(Box::new(move |available| {
            *slot.borrow_mut() = Some(available);
        }))
    });
    fixture.flush();

    let request = fixture.latest_sent_message();
    assert!(matches!(
        request.message,
        Some(RemoteWebAuthn_MessageOneof::IsUvpaaRequest(_))
    ));
    let id = request.id();

    fixture.fake_pipe.receive_protobuf_message(&response(
        id,
        RemoteWebAuthn_MessageOneof::IsUvpaaResponse(RemoteWebAuthn_IsUvpaaResponse {
            is_available: Some(true),
            ..Default::default()
        }),
    ));

    assert_eq!(*result.borrow(), Some(true));
}

/// Calls `Create()` through `remote`, and returns the result slot and the
/// canceller remote, which the test keeps.
fn start_create(
    fixture: &Fixture,
    remote: &Remote<dyn WebAuthnProxy>,
    result: &Slot<Option<WebAuthnCreateResponse>>,
) -> Remote<dyn WebAuthnRequestCanceller> {
    let (canceller_remote, canceller_receiver) =
        bindings::pipe::<dyn WebAuthnRequestCanceller>(&fixture.queue);
    let slot = Rc::clone(result);
    remote.call(move |proxy| {
        proxy.create(
            "fake request".to_string(),
            canceller_receiver,
            Box::new(move |response| {
                *slot.borrow_mut() = Some(response);
            }),
        )
    });
    fixture.flush();
    canceller_remote.bind()
}

/// Calls `Get()` through `remote`, and returns the canceller remote.
fn start_get(
    fixture: &Fixture,
    remote: &Remote<dyn WebAuthnProxy>,
    result: &Slot<Option<WebAuthnGetResponse>>,
) -> Remote<dyn WebAuthnRequestCanceller> {
    let (canceller_remote, canceller_receiver) =
        bindings::pipe::<dyn WebAuthnRequestCanceller>(&fixture.queue);
    let slot = Rc::clone(result);
    remote.call(move |proxy| {
        proxy.get(
            "fake request".to_string(),
            canceller_receiver,
            Box::new(move |response| {
                *slot.borrow_mut() = Some(response);
            }),
        )
    });
    fixture.flush();
    canceller_remote.bind()
}

/// Calls `Cancel()` through `canceller`, and records the result in the slot.
fn cancel_through(
    fixture: &Fixture,
    canceller: &Remote<dyn WebAuthnRequestCanceller>,
    result: &Slot<bool>,
) {
    let slot = Rc::clone(result);
    canceller.call(move |canceller| {
        canceller.cancel(Box::new(move |was_canceled| {
            *slot.borrow_mut() = Some(was_canceled);
        }))
    });
    fixture.flush();
}

#[test]
fn create_success() {
    let fixture = Fixture::new();
    let result: Slot<Option<WebAuthnCreateResponse>> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let _canceller = start_create(&fixture, &remote, &result);

    let request = fixture.latest_sent_message();
    assert!(matches!(
        request.message,
        Some(RemoteWebAuthn_MessageOneof::CreateRequest(_))
    ));
    assert_eq!(request_json(&request).as_deref(), Some("fake request"));

    fixture.fake_pipe.receive_protobuf_message(&response(
        request.id(),
        RemoteWebAuthn_MessageOneof::CreateResponse(RemoteWebAuthn_CreateResponse {
            result: Some(RemoteWebAuthn_CreateResponse_ResultOneof::ResponseJson(
                "fake response".to_string(),
            )),
            ..Default::default()
        }),
    ));

    assert_eq!(
        *result.borrow(),
        Some(Some(WebAuthnCreateResponse::ResponseData(
            "fake response".to_string()
        )))
    );
}

#[test]
fn create_failure() {
    let fixture = Fixture::new();
    let result: Slot<Option<WebAuthnCreateResponse>> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let _canceller = start_create(&fixture, &remote, &result);

    let request = fixture.latest_sent_message();
    assert!(matches!(
        request.message,
        Some(RemoteWebAuthn_MessageOneof::CreateRequest(_))
    ));
    assert_eq!(request_json(&request).as_deref(), Some("fake request"));

    fixture.fake_pipe.receive_protobuf_message(&response(
        request.id(),
        RemoteWebAuthn_MessageOneof::CreateResponse(RemoteWebAuthn_CreateResponse {
            result: Some(RemoteWebAuthn_CreateResponse_ResultOneof::Error(exception(
                "fake error",
                "fake error message",
            ))),
            ..Default::default()
        }),
    ));

    assert_eq!(
        *result.borrow(),
        Some(Some(WebAuthnCreateResponse::ErrorDetails(
            WebAuthnExceptionDetails {
                name: "fake error".to_string(),
                message: "fake error message".to_string(),
            }
        )))
    );
}

#[test]
fn create_null_response() {
    let fixture = Fixture::new();
    let result: Slot<Option<WebAuthnCreateResponse>> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let _canceller = start_create(&fixture, &remote, &result);

    let request = fixture.latest_sent_message();
    assert!(matches!(
        request.message,
        Some(RemoteWebAuthn_MessageOneof::CreateRequest(_))
    ));
    assert_eq!(request_json(&request).as_deref(), Some("fake request"));

    fixture.fake_pipe.receive_protobuf_message(&response(
        request.id(),
        RemoteWebAuthn_MessageOneof::CreateResponse(RemoteWebAuthn_CreateResponse {
            result: None,
            ..Default::default()
        }),
    ));

    // The reply is a null response, which the callback gets as `None`.
    assert_eq!(*result.borrow(), Some(None));
}

#[test]
fn get_success() {
    let fixture = Fixture::new();
    let result: Slot<Option<WebAuthnGetResponse>> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let _canceller = start_get(&fixture, &remote, &result);

    let request = fixture.latest_sent_message();
    assert!(matches!(
        request.message,
        Some(RemoteWebAuthn_MessageOneof::GetRequest(_))
    ));
    assert_eq!(request_json(&request).as_deref(), Some("fake request"));

    fixture.fake_pipe.receive_protobuf_message(&response(
        request.id(),
        RemoteWebAuthn_MessageOneof::GetResponse(RemoteWebAuthn_GetResponse {
            result: Some(RemoteWebAuthn_GetResponse_ResultOneof::ResponseJson(
                "fake response".to_string(),
            )),
            ..Default::default()
        }),
    ));

    assert_eq!(
        *result.borrow(),
        Some(Some(WebAuthnGetResponse::ResponseData(
            "fake response".to_string()
        )))
    );
}

#[test]
fn get_failure() {
    let fixture = Fixture::new();
    let result: Slot<Option<WebAuthnGetResponse>> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let _canceller = start_get(&fixture, &remote, &result);

    let request = fixture.latest_sent_message();
    assert!(matches!(
        request.message,
        Some(RemoteWebAuthn_MessageOneof::GetRequest(_))
    ));
    assert_eq!(request_json(&request).as_deref(), Some("fake request"));

    fixture.fake_pipe.receive_protobuf_message(&response(
        request.id(),
        RemoteWebAuthn_MessageOneof::GetResponse(RemoteWebAuthn_GetResponse {
            result: Some(RemoteWebAuthn_GetResponse_ResultOneof::Error(exception(
                "fake error",
                "fake error message",
            ))),
            ..Default::default()
        }),
    ));

    assert_eq!(
        *result.borrow(),
        Some(Some(WebAuthnGetResponse::ErrorDetails(
            WebAuthnExceptionDetails {
                name: "fake error".to_string(),
                message: "fake error message".to_string(),
            }
        )))
    );
}

#[test]
fn get_null_response() {
    let fixture = Fixture::new();
    let result: Slot<Option<WebAuthnGetResponse>> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let _canceller = start_get(&fixture, &remote, &result);

    let request = fixture.latest_sent_message();
    assert!(matches!(
        request.message,
        Some(RemoteWebAuthn_MessageOneof::GetRequest(_))
    ));
    assert_eq!(request_json(&request).as_deref(), Some("fake request"));

    fixture.fake_pipe.receive_protobuf_message(&response(
        request.id(),
        RemoteWebAuthn_MessageOneof::GetResponse(RemoteWebAuthn_GetResponse {
            result: None,
            ..Default::default()
        }),
    ));

    assert_eq!(*result.borrow(), Some(None));
}

#[test]
fn cancel_create_success() {
    let fixture = Fixture::new();
    let create_result: Slot<Option<WebAuthnCreateResponse>> = Rc::new(RefCell::new(None));
    let cancel_result: Slot<bool> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let canceller = start_create(&fixture, &remote, &create_result);

    let create_request = fixture.latest_sent_message();
    assert!(matches!(
        create_request.message,
        Some(RemoteWebAuthn_MessageOneof::CreateRequest(_))
    ));
    let create_id = create_request.id();
    cancel_through(&fixture, &canceller, &cancel_result);

    let cancel_request = fixture.latest_sent_message();
    assert!(matches!(
        cancel_request.message,
        Some(RemoteWebAuthn_MessageOneof::CancelRequest(_))
    ));
    let cancel_id = cancel_request.id();
    assert_eq!(cancel_id, create_id);

    fixture.fake_pipe.receive_protobuf_message(&response(
        cancel_id,
        RemoteWebAuthn_MessageOneof::CancelResponse(RemoteWebAuthn_CancelResponse {
            was_canceled: Some(true),
            ..Default::default()
        }),
    ));

    // The cancel is answered first, then the create request fails with the
    // abort error.
    assert_eq!(*cancel_result.borrow(), Some(true));
    assert_eq!(
        *create_result.borrow(),
        Some(Some(WebAuthnCreateResponse::ErrorDetails(
            WebAuthnExceptionDetails {
                name: "AbortError".to_string(),
                message: "Request has been canceled by the host.".to_string(),
            }
        )))
    );
}

#[test]
fn cancel_create_failure() {
    let fixture = Fixture::new();
    let create_result: Slot<Option<WebAuthnCreateResponse>> = Rc::new(RefCell::new(None));
    let cancel_result: Slot<bool> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let canceller = start_create(&fixture, &remote, &create_result);

    let create_request = fixture.latest_sent_message();
    assert!(matches!(
        create_request.message,
        Some(RemoteWebAuthn_MessageOneof::CreateRequest(_))
    ));
    let create_id = create_request.id();
    cancel_through(&fixture, &canceller, &cancel_result);

    let cancel_request = fixture.latest_sent_message();
    assert!(matches!(
        cancel_request.message,
        Some(RemoteWebAuthn_MessageOneof::CancelRequest(_))
    ));
    let cancel_id = cancel_request.id();
    assert_eq!(cancel_id, create_id);

    fixture.fake_pipe.receive_protobuf_message(&response(
        cancel_id,
        RemoteWebAuthn_MessageOneof::CancelResponse(RemoteWebAuthn_CancelResponse {
            was_canceled: Some(false),
            ..Default::default()
        }),
    ));

    assert_eq!(*cancel_result.borrow(), Some(false));
    // The create request is still pending, and it can still succeed.
    assert_eq!(*create_result.borrow(), None);

    fixture.fake_pipe.receive_protobuf_message(&response(
        create_id,
        RemoteWebAuthn_MessageOneof::CreateResponse(RemoteWebAuthn_CreateResponse {
            result: Some(RemoteWebAuthn_CreateResponse_ResultOneof::ResponseJson(
                "fake response".to_string(),
            )),
            ..Default::default()
        }),
    ));

    assert_eq!(
        *create_result.borrow(),
        Some(Some(WebAuthnCreateResponse::ResponseData(
            "fake response".to_string()
        )))
    );
}

#[test]
fn cancel_get_success() {
    let fixture = Fixture::new();
    let get_result: Slot<Option<WebAuthnGetResponse>> = Rc::new(RefCell::new(None));
    let cancel_result: Slot<bool> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let canceller = start_get(&fixture, &remote, &get_result);

    let get_request = fixture.latest_sent_message();
    assert!(matches!(
        get_request.message,
        Some(RemoteWebAuthn_MessageOneof::GetRequest(_))
    ));
    let get_id = get_request.id();
    cancel_through(&fixture, &canceller, &cancel_result);

    let cancel_request = fixture.latest_sent_message();
    assert!(matches!(
        cancel_request.message,
        Some(RemoteWebAuthn_MessageOneof::CancelRequest(_))
    ));
    let cancel_id = cancel_request.id();
    assert_eq!(cancel_id, get_id);

    fixture.fake_pipe.receive_protobuf_message(&response(
        cancel_id,
        RemoteWebAuthn_MessageOneof::CancelResponse(RemoteWebAuthn_CancelResponse {
            was_canceled: Some(true),
            ..Default::default()
        }),
    ));

    assert_eq!(*cancel_result.borrow(), Some(true));
    assert_eq!(
        *get_result.borrow(),
        Some(Some(WebAuthnGetResponse::ErrorDetails(
            WebAuthnExceptionDetails {
                name: "AbortError".to_string(),
                message: "Request has been canceled by the host.".to_string(),
            }
        )))
    );
}

#[test]
fn cancel_get_failure() {
    let fixture = Fixture::new();
    let get_result: Slot<Option<WebAuthnGetResponse>> = Rc::new(RefCell::new(None));
    let cancel_result: Slot<bool> = Rc::new(RefCell::new(None));

    let remote = fixture.add_receiver_and_pass_remote();
    let canceller = start_get(&fixture, &remote, &get_result);

    let get_request = fixture.latest_sent_message();
    assert!(matches!(
        get_request.message,
        Some(RemoteWebAuthn_MessageOneof::GetRequest(_))
    ));
    let get_id = get_request.id();
    cancel_through(&fixture, &canceller, &cancel_result);

    let cancel_request = fixture.latest_sent_message();
    assert!(matches!(
        cancel_request.message,
        Some(RemoteWebAuthn_MessageOneof::CancelRequest(_))
    ));
    let cancel_id = cancel_request.id();
    assert_eq!(cancel_id, get_id);

    fixture.fake_pipe.receive_protobuf_message(&response(
        cancel_id,
        RemoteWebAuthn_MessageOneof::CancelResponse(RemoteWebAuthn_CancelResponse {
            was_canceled: Some(false),
            ..Default::default()
        }),
    ));

    assert_eq!(*cancel_result.borrow(), Some(false));
    assert_eq!(*get_result.borrow(), None);

    fixture.fake_pipe.receive_protobuf_message(&response(
        get_id,
        RemoteWebAuthn_MessageOneof::GetResponse(RemoteWebAuthn_GetResponse {
            result: Some(RemoteWebAuthn_GetResponse_ResultOneof::ResponseJson(
                "fake response".to_string(),
            )),
            ..Default::default()
        }),
    ));

    assert_eq!(
        *get_result.borrow(),
        Some(Some(WebAuthnGetResponse::ResponseData(
            "fake response".to_string()
        )))
    );
}

#[test]
fn malformed_message_ignored() {
    let fixture = Fixture::new();

    let mut buffer = CompoundBuffer::new();
    buffer.append_copy_of(b"\xff\xff\xff\xff\xff");
    fixture.fake_pipe.receive(Box::new(buffer));

    // Nothing is sent or notified for a message that does not parse.
    assert!(fixture.fake_pipe.sent_messages().is_empty());
    assert_eq!(fixture.notify_count.get(), 1);
}
