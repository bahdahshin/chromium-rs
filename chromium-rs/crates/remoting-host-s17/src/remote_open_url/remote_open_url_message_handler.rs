// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/remote_open_url/remote_open_url_message_handler.{h,cc}`.
//!
//! [`RemoteOpenUrlMessageHandler`] is a named message pipe that carries
//! `RemoteOpenUrl` protobuf messages. It serves the mojo interface
//! `RemoteUrlOpener`: each receiver's `OpenUrl` call is sent to the client,
//! and the callback runs when the client's response arrives. The C++ class is a
//! `protocol::NamedMessagePipeHandler`, so the overridden methods are the hooks
//! of [`NamedMessagePipeHandler`].
//!
//! The C++ `mojo::ReceiverSet` gives each call the receiver that it came from,
//! which the port gets from the target: each receiver's target holds its
//! receiver ID, which is set right after the receiver is added. Calls are
//! delivered only after that, since the bindings post them to the task queue.
//!
//! The callbacks are removed from their map before they run. The C++ runs a
//! callback while it is still in the map and erases it afterwards. Nothing in
//! the handler looks the callback up while it runs, so the result is the same.
//!
//! The C++ logs warnings for the malformed and untracked messages and for a
//! client that disconnects. This port does not log.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};
use chromium_mojom::remoting::host::mojom::remote_url_opener::{OpenUrlResult, RemoteUrlOpener};
use chromium_mojom::url::mojom::url::Url;
use chromium_proto::remoting::proto::remote_open_url::{
    RemoteOpenUrl, RemoteOpenUrl_MessageOneof, RemoteOpenUrl_OpenUrlRequest,
    RemoteOpenUrl_OpenUrlResponse_Result,
};
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_base_s6::named_message_pipe_handler::{
    NamedMessagePipeHandler, NamedMessagePipeHooks,
};
use remoting_protocol_s4::message_serialization::parse_message;
use url_parse_s1::GURL;

/// `OpenUrlCallback`.
type OpenUrlCallback = Box<dyn FnOnce(OpenUrlResult)>;

/// The pipe that the hooks and the mojo targets use.
type Pipe = NamedMessagePipeHandler<Hooks>;

/// `ToMojomOpenUrlResult()`. The protobuf enum is closed, so a value that it
/// does not list is read as the default, `UNSPECIFIED`, as the generated C++
/// accessor does.
fn to_mojom_open_url_result(result: RemoteOpenUrl_OpenUrlResponse_Result) -> OpenUrlResult {
    if result == RemoteOpenUrl_OpenUrlResponse_Result::SUCCESS {
        OpenUrlResult::SUCCESS
    } else if result == RemoteOpenUrl_OpenUrlResponse_Result::FAILURE {
        OpenUrlResult::FAILURE
    } else if result == RemoteOpenUrl_OpenUrlResponse_Result::LOCAL_FALLBACK {
        OpenUrlResult::LOCAL_FALLBACK
    } else {
        OpenUrlResult::UNSPECIFIED_OPEN_URL_RESULT
    }
}

/// The state that the hooks and the mojo targets share. The fields that the
/// C++ class has as members are here.
struct State {
    /// `receivers_`. Each receiver's ID is also the ID of its request.
    receivers: ReceiverSet<dyn RemoteUrlOpener>,
    /// `callbacks_`: receiver ID => `OpenUrl` callback mapping.
    callbacks: RefCell<BTreeMap<u64, OpenUrlCallback>>,
}

impl State {
    /// `OpenUrl()`: the `RemoteUrlOpener` call of the receiver `id`. `pipe` is
    /// the pipe that carries the request.
    fn open_url(&self, pipe: &Pipe, id: u64, url: GURL, callback: OpenUrlCallback) {
        // A URL that is not valid, or whose spec is not UTF-8, fails at once.
        // The spec of a valid GURL is ASCII, so the second case does not occur.
        let spec = if url.is_valid() {
            std::str::from_utf8(url.spec()).ok()
        } else {
            None
        };
        let Some(spec) = spec else {
            callback(OpenUrlResult::FAILURE);
            self.receivers.remove(id);
            return;
        };

        debug_assert!(
            !self.callbacks.borrow().contains_key(&id),
            "The client has made more than one call to OpenUrl()."
        );
        let request = RemoteOpenUrl {
            message: Some(RemoteOpenUrl_MessageOneof::OpenUrlRequest(
                RemoteOpenUrl_OpenUrlRequest {
                    id: Some(id),
                    url: Some(spec.to_string()),
                    ..Default::default()
                },
            )),
            ..Default::default()
        };
        pipe.send(&request, Box::new(|| {}));
        self.callbacks.borrow_mut().insert(id, callback);
    }

    /// `OnIncomingMessage()`: a response to an `OpenUrl` request.
    fn on_incoming_message(&self, message: &CompoundBuffer) {
        let Some(remote_open_url) = parse_message::<RemoteOpenUrl>(message) else {
            // The C++ logs a warning for a message that does not parse.
            return;
        };
        let Some(RemoteOpenUrl_MessageOneof::OpenUrlResponse(response)) = &remote_open_url.message
        else {
            // A message without an open_url_response is ignored.
            return;
        };
        let id = response.id();
        // The callback is taken out before it runs, and the borrow ends first.
        let callback = self.callbacks.borrow_mut().remove(&id);
        let Some(callback) = callback else {
            // The C++ logs a warning for an untracked ID.
            return;
        };
        callback(to_mojom_open_url_result(response.result()));
        self.receivers.remove(id);
    }

    /// `OnIpcDisconnected()`: the client closed the receiver `id` before the
    /// response came. Its callback is dropped without running.
    fn on_ipc_disconnected(&self, id: u64) {
        // The callback is dropped after the borrow ends, since dropping it may
        // run code.
        let callback = self.callbacks.borrow_mut().remove(&id);
        drop(callback);
    }

    /// `OnDisconnecting()`: tells every pending `OpenUrl` to open the URL
    /// locally, then drops all receivers.
    fn on_disconnecting(&self) {
        // The map is emptied before any callback runs, so a callback that
        // reaches the map sees it empty.
        let callbacks = std::mem::take(&mut *self.callbacks.borrow_mut());
        for (_, callback) in callbacks {
            callback(OpenUrlResult::LOCAL_FALLBACK);
        }
        self.receivers.clear();
    }
}

/// The hooks of the pipe: the derived part of the C++ class.
pub struct Hooks {
    state: Rc<State>,
}

impl NamedMessagePipeHooks for Hooks {
    /// `OnIncomingMessage()`.
    fn on_incoming_message(
        &self,
        _handler: &NamedMessagePipeHandler<Self>,
        message: Box<CompoundBuffer>,
    ) {
        self.state.on_incoming_message(&message);
    }

    /// `OnDisconnecting()`.
    fn on_disconnecting(&self, _handler: &NamedMessagePipeHandler<Self>) {
        self.state.on_disconnecting();
    }
}

/// The target of a `RemoteUrlOpener` receiver. It is the C++ handler as seen
/// from the receiver `receiver_id`, so it holds a `Weak` to the pipe.
struct OpenUrlTarget {
    pipe: Weak<Pipe>,
    /// The receiver ID, set after the receiver is added.
    receiver_id: Cell<u64>,
}

impl RemoteUrlOpener for OpenUrlTarget {
    /// `RemoteUrlOpener::OpenUrl()`. The mojom `Url` becomes a `GURL`, as the
    /// typemap of the C++ does.
    fn open_url(&self, url: Url, callback: Box<dyn FnOnce(OpenUrlResult)>) {
        let Some(pipe) = self.pipe.upgrade() else {
            // The handler is gone, so the callback is dropped.
            return;
        };
        let gurl = url_parse_s1::gurl(&url.url);
        pipe.derived()
            .state
            .open_url(&pipe, self.receiver_id.get(), gurl, callback);
    }
}

/// `RemoteOpenUrlMessageHandler`.
pub struct RemoteOpenUrlMessageHandler {
    pipe: Rc<Pipe>,
}

impl RemoteOpenUrlMessageHandler {
    /// The constructor. The pipe is started with the handler as its event
    /// handler. The handler is shared with a `Weak` by the pipe, so the caller
    /// must keep the returned `Rc`.
    pub fn new(name: &str, pipe: Box<dyn MessagePipe<CompoundBuffer>>) -> Rc<Self> {
        let state = Rc::new(State {
            receivers: ReceiverSet::default(),
            callbacks: RefCell::default(),
        });
        // The disconnect handler of the receivers. The C++ binds `this`, which
        // the handler owns, so the closure holds a `Weak` to the state.
        let weak_state = Rc::downgrade(&state);
        state.receivers.set_disconnect_handler(move |id| {
            if let Some(state) = weak_state.upgrade() {
                state.on_ipc_disconnected(id);
            }
        });
        Rc::new(Self {
            pipe: NamedMessagePipeHandler::new(name, pipe, Hooks { state }),
        })
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `connected()`: whether the pipe is open.
    pub fn connected(&self) -> bool {
        self.pipe.connected()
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

    /// `AddReceiver()`.
    pub fn add_receiver(&self, receiver: PendingReceiver<dyn RemoteUrlOpener>) {
        self.add_receiver_and_get_receiver_id(receiver);
    }

    /// `ClearReceivers()`.
    pub fn clear_receivers(&self) {
        self.pipe.derived().state.receivers.clear();
    }

    /// `AddReceiverAndGetReceiverId()`. Returns the receiver ID, or 0 if the
    /// pipe is not connected. A receiver that is not kept is closed.
    fn add_receiver_and_get_receiver_id(
        &self,
        receiver: PendingReceiver<dyn RemoteUrlOpener>,
    ) -> u64 {
        if !self.connected() {
            // The C++ logs a warning here.
            return 0;
        }
        let target = Rc::new(OpenUrlTarget {
            pipe: Rc::downgrade(&self.pipe),
            receiver_id: Cell::new(0),
        });
        let dyn_target: Rc<dyn RemoteUrlOpener> = target.clone();
        let id = self
            .pipe
            .derived()
            .state
            .receivers
            .add(dyn_target, receiver);
        target.receiver_id.set(id);
        id
    }
}

impl Drop for RemoteOpenUrlMessageHandler {
    /// The C++ destructor calls `OnDisconnecting()`, which tells the pending
    /// calls to open the URL locally.
    fn drop(&mut self) {
        self.on_disconnecting();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{self, Remote};
    use chromium_mojom::remoting::host::mojom::remote_url_opener::{
        OpenUrlResult, RemoteUrlOpener,
    };
    use chromium_mojom::url::mojom::url::Url;
    use chromium_proto::remoting::proto::remote_open_url::{
        RemoteOpenUrl, RemoteOpenUrl_MessageOneof, RemoteOpenUrl_OpenUrlResponse,
        RemoteOpenUrl_OpenUrlResponse_Result,
    };
    use chromium_proto::wire::Message;
    use remoting_base_s4::compound_buffer::CompoundBuffer;

    use super::RemoteOpenUrlMessageHandler;
    use crate::test_support::FakeMessagePipe;

    /// Records the results of the `OpenUrl` callbacks, in the order they run.
    type Results = Rc<RefCell<Vec<OpenUrlResult>>>;

    /// `RemoteOpenUrlMessageHandlerTest`: the handler, its fake pipe and the
    /// task queue that the mojo calls are posted to.
    struct Fixture {
        queue: TaskQueue,
        fake_pipe: FakeMessagePipe,
        message_handler: Rc<RemoteOpenUrlMessageHandler>,
    }

    impl Fixture {
        /// The constructor: the pipe is opened after the handler is created.
        fn new() -> Self {
            let fake_pipe = FakeMessagePipe::default();
            // Lifetime of the handler is controlled by the fixture.
            let message_handler = RemoteOpenUrlMessageHandler::new("fake name", fake_pipe.wrap());
            fake_pipe.open_pipe();
            Self {
                queue: TaskQueue::default(),
                fake_pipe,
                message_handler,
            }
        }

        /// `OpenUrl()` of the test: adds a receiver, calls `OpenUrl` on the
        /// remote, and flushes. Returns the receiver ID and the remote, which
        /// keeps the receiver open while it is alive.
        fn open_url(
            &self,
            url: &str,
            callback: Box<dyn FnOnce(OpenUrlResult)>,
        ) -> (u64, Remote<dyn RemoteUrlOpener>) {
            let (pending_remote, receiver) = bindings::pipe::<dyn RemoteUrlOpener>(&self.queue);
            let receiver_id = self
                .message_handler
                .add_receiver_and_get_receiver_id(receiver);
            let remote = pending_remote.bind();
            let url = url.to_string();
            remote.call(move |opener| {
                opener.open_url(Url { url }, callback);
            });
            self.queue.run_until_idle();
            (receiver_id, remote)
        }

        /// `FlushReceivers()`.
        fn flush_receivers(&self) {
            self.queue.run_until_idle();
        }

        /// `HasPendingCallbacks()`.
        fn has_pending_callbacks(&self) -> bool {
            !self.pipe_state().callbacks.borrow().is_empty()
        }

        fn pipe_state(&self) -> &super::State {
            self.message_handler.pipe.derived().state.as_ref()
        }

        /// The sent messages, parsed.
        fn sent_messages(&self) -> Vec<RemoteOpenUrl> {
            self.fake_pipe
                .sent_messages()
                .iter()
                .map(|data| RemoteOpenUrl::decode(data).expect("the sent message parses"))
                .collect()
        }

        /// Sends a response for `id` with `result`, as the client does.
        fn respond(&self, id: u64, result: RemoteOpenUrl_OpenUrlResponse_Result) {
            let response = RemoteOpenUrl {
                message: Some(RemoteOpenUrl_MessageOneof::OpenUrlResponse(
                    RemoteOpenUrl_OpenUrlResponse {
                        id: Some(id),
                        result: Some(result),
                        ..Default::default()
                    },
                )),
                ..Default::default()
            };
            self.fake_pipe.receive_protobuf_message(&response);
        }
    }

    impl Drop for Fixture {
        /// `~RemoteOpenUrlMessageHandlerTest()`: with the pipe still open, no
        /// receiver or callback may remain.
        fn drop(&mut self) {
            if self.fake_pipe.pipe_opened() {
                assert!(self
                    .message_handler
                    .pipe
                    .derived()
                    .state
                    .receivers
                    .is_empty());
                assert!(self.pipe_state().callbacks.borrow().is_empty());
                self.fake_pipe.close_pipe();
            }
        }
    }

    /// A callback that records its result in `results`.
    fn recording_callback(results: &Results) -> Box<dyn FnOnce(OpenUrlResult)> {
        let results = Rc::clone(results);
        Box::new(move |result| results.borrow_mut().push(result))
    }

    #[test]
    fn open_url() {
        let fixture = Fixture::new();
        let results = Results::default();
        let (receiver_id, _remote) =
            fixture.open_url("http://google.com/", recording_callback(&results));
        fixture.respond(receiver_id, RemoteOpenUrl_OpenUrlResponse_Result::SUCCESS);
        fixture.flush_receivers();
        assert_eq!(*results.borrow(), vec![OpenUrlResult::SUCCESS]);

        let sent = fixture.sent_messages();
        let request = sent.first().expect("a request was sent");
        let Some(RemoteOpenUrl_MessageOneof::OpenUrlRequest(request)) = &request.message else {
            panic!("the message is not an open_url_request");
        };
        assert_eq!(request.id(), receiver_id);
        assert_eq!(request.url(), "http://google.com/");
    }

    #[test]
    fn open_invalid_url_failure() {
        let fixture = Fixture::new();
        let results = Results::default();
        let (_receiver_id, _remote) = fixture.open_url("invalid_url", recording_callback(&results));
        fixture.flush_receivers();
        assert_eq!(*results.borrow(), vec![OpenUrlResult::FAILURE]);
        assert_eq!(fixture.fake_pipe.sent_messages().len(), 0);
    }

    #[test]
    fn open_multiple_urls() {
        let fixture = Fixture::new();
        let results = Results::default();
        let (receiver_id_1, _remote_1) =
            fixture.open_url("http://google.com/url1", recording_callback(&results));
        let (receiver_id_2, _remote_2) =
            fixture.open_url("http://google.com/url2", recording_callback(&results));

        fixture.respond(receiver_id_1, RemoteOpenUrl_OpenUrlResponse_Result::SUCCESS);
        fixture.respond(receiver_id_2, RemoteOpenUrl_OpenUrlResponse_Result::FAILURE);
        fixture.flush_receivers();
        assert_eq!(
            *results.borrow(),
            vec![OpenUrlResult::SUCCESS, OpenUrlResult::FAILURE]
        );

        let sent = fixture.sent_messages();
        assert_eq!(sent.len(), 2);
        for (message, (id, url)) in sent.iter().zip([
            (receiver_id_1, "http://google.com/url1"),
            (receiver_id_2, "http://google.com/url2"),
        ]) {
            let Some(RemoteOpenUrl_MessageOneof::OpenUrlRequest(request)) = &message.message else {
                panic!("the message is not an open_url_request");
            };
            assert_eq!(request.id(), id);
            assert_eq!(request.url(), url);
        }
    }

    #[test]
    fn disconnect_remote_callback_silently_dropped() {
        let fixture = Fixture::new();
        let results = Results::default();
        let (receiver_id, remote) =
            fixture.open_url("http://google.com/", recording_callback(&results));

        let sent = fixture.sent_messages();
        let request = sent.first().expect("a request was sent");
        let Some(RemoteOpenUrl_MessageOneof::OpenUrlRequest(request)) = &request.message else {
            panic!("the message is not an open_url_request");
        };
        assert_eq!(request.id(), receiver_id);
        assert_eq!(request.url(), "http://google.com/");
        assert!(fixture.has_pending_callbacks());

        drop(remote);
        fixture.flush_receivers();
        assert!(!fixture.has_pending_callbacks());
        // The callback was dropped, not run.
        assert!(results.borrow().is_empty());
    }

    #[test]
    fn disconnect_message_pipe_pending_callbacks_run_with_local_fallback() {
        let fixture = Fixture::new();
        let results = Results::default();
        let (_receiver_id, _remote) =
            fixture.open_url("http://google.com/url1", recording_callback(&results));
        fixture.fake_pipe.close_pipe();
        assert_eq!(*results.borrow(), vec![OpenUrlResult::LOCAL_FALLBACK]);
    }

    #[test]
    fn malformed_message_ignored() {
        let fixture = Fixture::new();
        let mut buffer = CompoundBuffer::new();
        buffer.append_copy_of(b"\xff\xff\xff\xff\xff");
        fixture.fake_pipe.receive(Box::new(buffer));
        assert!(fixture.sent_messages().is_empty());
    }
}
