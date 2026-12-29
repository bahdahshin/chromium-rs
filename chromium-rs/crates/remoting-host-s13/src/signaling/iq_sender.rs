// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/iq_sender.{h,cc}`.
//!
//! `IqSender` sends IQ requests on a signal strategy and routes the responses
//! back to the request that they answer. Each request is an [`IqRequest`]
//! owned by the caller. Dropping it cancels its callback and removes it from
//! the sender.
//!
//! The C++ passes raw pointers between the sender, the strategy and the
//! requests. Here the requests and the sender share their state through `Rc`
//! and `Weak`. The message types are the traits [`IqMessage`] and [`IqReply`].
//! The `JingleMessage` and `JingleMessageReply` types of `components-sync-s6`
//! do not implement them in this tree, so a caller supplies the implementations.
//!
//! The callbacks run as tasks on the [`TaskQueue`] that the sender was created
//! with, as the C++ posts them to the current task runner. The C++ logs an
//! error for a reply from an invalid JID. This port does not log.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use remoting_host_s12::signal_strategy::{Listener as SignalListener, SignalStrategy, State};
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_4::signaling_id_util::normalize_signaling_id;

/// The message that an IQ request carries. `JingleMessage` in C++.
pub trait IqMessage {
    /// `message.message_id`.
    fn message_id(&self) -> &str;
    /// Sets `message.message_id`, as `SendIq` does for a message without an id.
    fn set_message_id(&mut self, message_id: String);
    /// `message.to.id()`.
    fn to_id(&self) -> &str;
}

/// The reply to an IQ request. `JingleMessageReply` in C++.
pub trait IqReply: Clone {
    /// `reply.message_id`.
    fn message_id(&self) -> &str;
    /// `reply.from.id()`.
    fn sender_id(&self) -> &str;
    /// The reply that `IqRequest::OnTimeout` makes. The implementation sets its
    /// `reply_type` to `REPLY_ERROR`, its `error_type` to `UNEXPECTED_REQUEST`
    /// and its `text` to "timeout".
    fn timeout_reply() -> Self;
}

/// The signal strategy that `IqSender` uses. Its listener is a trait object
/// of the messages and replies of the strategy.
pub trait IqSignalStrategy:
    'static
    + SignalStrategy<
        Listener = dyn SignalListener<
            JingleMessage = <Self as SignalStrategy>::JingleMessage,
            JingleMessageReply = <Self as SignalStrategy>::JingleMessageReply,
        >,
    >
where
    Self::JingleMessage: IqMessage + 'static,
    Self::JingleMessageReply: IqReply + 'static,
{
}

impl<S> IqSignalStrategy for S
where
    S: 'static
        + SignalStrategy<
            Listener = dyn SignalListener<
                JingleMessage = <S as SignalStrategy>::JingleMessage,
                JingleMessageReply = <S as SignalStrategy>::JingleMessageReply,
            >,
        >,
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
}

/// `IqSender::ReplyCallback`. Gets the request and the reply.
pub type ReplyCallback<S> =
    Box<dyn FnOnce(&IqRequest<S>, &<S as SignalStrategy>::JingleMessageReply)>;

/// The state of one request, shared between the handle and the sender.
struct RequestCore<S: IqSignalStrategy>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    sender: Weak<RefCell<SenderState<S>>>,
    task_queue: TaskQueue,
    /// `addressee_`: the JID that the request was sent to.
    addressee: String,
    /// `callback_`. Taken when it runs, as the C++ moves it.
    callback: RefCell<Option<ReplyCallback<S>>>,
    weak_self: RefCell<Weak<RequestCore<S>>>,
}

impl<S: IqSignalStrategy> RequestCore<S>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    /// `CallCallback`: runs the callback once, if there is one.
    fn call_callback(self: &Rc<Self>, reply: &S::JingleMessageReply) {
        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            let request = IqRequest {
                core: Rc::clone(self),
                owner: false,
            };
            callback(&request, reply);
        }
    }

    /// `OnResponse`: the callback runs later, as a task. This avoids
    /// deleting the signal strategy while it handles the message.
    fn on_response(self: &Rc<Self>, reply: S::JingleMessageReply) {
        let weak = Rc::downgrade(self);
        self.task_queue.post(move || {
            if let Some(core) = weak.upgrade() {
                core.deliver_response(&reply);
            }
        });
    }

    /// `DeliverResponse`.
    fn deliver_response(self: &Rc<Self>, reply: &S::JingleMessageReply) {
        self.call_callback(reply);
    }

    /// `OnTimeout`: calls the callback with the timeout reply.
    fn on_timeout(self: &Rc<Self>) {
        let reply = S::JingleMessageReply::timeout_reply();
        self.call_callback(&reply);
    }
}

/// `IqRequest`: an IQ request that is waiting for its reply. It is bound to
/// the thread of the sender. Dropping it cancels the callback.
pub struct IqRequest<S: IqSignalStrategy>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    core: Rc<RequestCore<S>>,
    /// True for the handle that the caller owns. The handles that the sender
    /// makes for a callback do not remove the request when dropped.
    owner: bool,
}

impl<S: IqSignalStrategy> IqRequest<S>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    /// `SetTimeout`. When the timeout expires, the callback is called with a
    /// reply whose text is "timeout".
    pub fn set_timeout(&self, timeout: TimeDelta) {
        let weak = Rc::downgrade(&self.core);
        self.core.task_queue.post_delayed(timeout, move || {
            if let Some(core) = weak.upgrade() {
                core.on_timeout();
            }
        });
    }

    /// The JID that the request was sent to.
    pub fn addressee(&self) -> &str {
        &self.core.addressee
    }

    /// True if both handles are for the same request.
    pub fn same_request(&self, other: &IqRequest<S>) -> bool {
        Rc::ptr_eq(&self.core, &other.core)
    }
}

impl<S: IqSignalStrategy> Drop for IqRequest<S>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    /// `~IqRequest`: removes the request from the sender.
    fn drop(&mut self) {
        if !self.owner {
            return;
        }
        if let Some(sender) = self.core.sender.upgrade() {
            sender.borrow_mut().remove_request(&self.core);
        }
    }
}

/// The state of the sender that the requests and the listener share.
struct SenderState<S: IqSignalStrategy>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    signal_strategy: Rc<RefCell<S>>,
    task_queue: TaskQueue,
    /// `requests_`: pending requests by message id. A request is stored only
    /// when it has a callback.
    requests: BTreeMap<String, Weak<RequestCore<S>>>,
}

impl<S: IqSignalStrategy> SenderState<S>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    /// `RemoveRequest`. Removes the first entry for `request`.
    fn remove_request(&mut self, request: &Rc<RequestCore<S>>) {
        let key = self
            .requests
            .iter()
            .find(|(_, weak)| weak.ptr_eq(&Rc::downgrade(request)))
            .map(|(key, _)| key.clone());
        if let Some(key) = key {
            self.requests.remove(&key);
        }
    }
}

/// `IqSender`. It is the listener of its signal strategy. Dropping it removes
/// the listener.
pub struct IqSender<S: IqSignalStrategy>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    state: Rc<RefCell<SenderState<S>>>,
    listener: Rc<RefCell<SenderListener<S>>>,
}

/// The listener object that the strategy calls. It is a separate type from
/// the sender, so that the strategy can hold it as a trait object.
struct SenderListener<S: IqSignalStrategy>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    state: Rc<RefCell<SenderState<S>>>,
}

impl<S: IqSignalStrategy> IqSender<S>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    /// `IqSender(SignalStrategy*)`: adds the sender as a listener of the
    /// strategy. Callbacks run on `task_queue`.
    pub fn new(signal_strategy: Rc<RefCell<S>>, task_queue: TaskQueue) -> Self {
        let state = Rc::new(RefCell::new(SenderState {
            signal_strategy: Rc::clone(&signal_strategy),
            task_queue,
            requests: BTreeMap::new(),
        }));
        let listener = Rc::new(RefCell::new(SenderListener {
            state: Rc::clone(&state),
        }));
        let weak: std::rc::Weak<
            RefCell<
                dyn SignalListener<
                    JingleMessage = S::JingleMessage,
                    JingleMessageReply = S::JingleMessageReply,
                >,
            >,
        > = Rc::downgrade(&listener) as _;
        signal_strategy.borrow_mut().add_listener(weak);
        Self { state, listener }
    }

    /// `SendIq`. Sends `message`, and returns the request if it was sent. The
    /// request is stored only if `callback` is given. Returns `None` if the
    /// strategy could not send the message.
    pub fn send_iq(
        &self,
        mut message: S::JingleMessage,
        callback: Option<ReplyCallback<S>>,
    ) -> Option<IqRequest<S>> {
        let strategy = Rc::clone(&self.state.borrow().signal_strategy);
        if message.message_id().is_empty() {
            let id = strategy.borrow_mut().get_next_id();
            message.set_message_id(id);
        }
        let id = message.message_id().to_string();
        let to = message.to_id().to_string();
        let task_queue = self.state.borrow().task_queue.clone();
        if !strategy.borrow_mut().send_message(message) {
            return None;
        }
        let core = Rc::new(RequestCore {
            sender: Rc::downgrade(&self.state),
            task_queue,
            addressee: to,
            callback: RefCell::new(callback),
            weak_self: RefCell::new(Weak::new()),
        });
        *core.weak_self.borrow_mut() = Rc::downgrade(&core);
        if core.callback.borrow().is_some() {
            debug_assert!(!self.state.borrow().requests.contains_key(&id));
            self.state
                .borrow_mut()
                .requests
                .insert(id, Rc::downgrade(&core));
        }
        Some(IqRequest { core, owner: true })
    }
}

impl<S: IqSignalStrategy> Drop for IqSender<S>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    /// `~IqSender`: removes the sender from the strategy's listeners.
    fn drop(&mut self) {
        let strategy = Rc::clone(&self.state.borrow().signal_strategy);
        let weak: std::rc::Weak<
            RefCell<
                dyn SignalListener<
                    JingleMessage = S::JingleMessage,
                    JingleMessageReply = S::JingleMessageReply,
                >,
            >,
        > = Rc::downgrade(&self.listener) as _;
        strategy.borrow_mut().remove_listener(&weak);
    }
}

impl<S: IqSignalStrategy> SignalListener for SenderListener<S>
where
    S::JingleMessage: IqMessage + 'static,
    S::JingleMessageReply: IqReply + 'static,
{
    type JingleMessage = S::JingleMessage;
    type JingleMessageReply = S::JingleMessageReply;

    /// `OnSignalingStateChanged`: does nothing.
    fn on_signaling_state_changed(&mut self, _state: State) {}

    /// `OnSignalingReply`. Returns true if the reply answers a pending request
    /// that was sent to the same JID.
    fn on_signaling_reply(
        &mut self,
        _sender_address: &SignalingAddress,
        message: &S::JingleMessageReply,
    ) -> bool {
        let mut state = self.state.borrow_mut();
        let Some(weak) = state.requests.get(message.message_id()).cloned() else {
            return false;
        };
        let Some(core) = weak.upgrade() else {
            return false;
        };
        if normalize_signaling_id(&core.addressee) != normalize_signaling_id(message.sender_id()) {
            // The C++ logs an error for a reply from an invalid JID.
            return false;
        }
        state.requests.remove(message.message_id());
        drop(state);
        core.on_response(message.clone());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A message for the fake strategy.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct FakeMessage {
        message_id: String,
        to: String,
    }

    impl IqMessage for FakeMessage {
        fn message_id(&self) -> &str {
            &self.message_id
        }
        fn set_message_id(&mut self, message_id: String) {
            self.message_id = message_id;
        }
        fn to_id(&self) -> &str {
            &self.to
        }
    }

    /// `JingleMessageReply::ReplyType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ReplyType {
        Result,
        Error,
    }

    /// `JingleMessageReply::ErrorType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ErrorType {
        UnexpectedRequest,
    }

    /// A reply for the fake strategy.
    #[derive(Clone, Debug, PartialEq)]
    struct FakeReply {
        reply_type: ReplyType,
        error_type: Option<ErrorType>,
        message_id: String,
        from: String,
        text: String,
    }

    impl IqReply for FakeReply {
        fn message_id(&self) -> &str {
            &self.message_id
        }
        fn sender_id(&self) -> &str {
            &self.from
        }
        fn timeout_reply() -> Self {
            FakeReply {
                reply_type: ReplyType::Error,
                error_type: Some(ErrorType::UnexpectedRequest),
                message_id: String::new(),
                from: String::new(),
                text: "timeout".to_string(),
            }
        }
    }

    type Listener = dyn SignalListener<JingleMessage = FakeMessage, JingleMessageReply = FakeReply>;

    /// A signal strategy that records what it sends.
    struct FakeStrategy {
        listeners: Vec<Weak<RefCell<Listener>>>,
        sent: Vec<FakeMessage>,
        next_id: Cell<u32>,
        send_result: bool,
        local_address: SignalingAddress,
    }

    impl FakeStrategy {
        fn new() -> Self {
            Self {
                local_address: address("local_user@domain.com"),
                listeners: Vec::new(),
                sent: Vec::new(),
                next_id: Cell::new(1),
                send_result: true,
            }
        }
    }

    impl SignalStrategy for FakeStrategy {
        type JingleMessage = FakeMessage;
        type JingleMessageReply = FakeReply;
        type Listener = Listener;

        fn connect(&mut self) {}
        fn disconnect(&mut self) {}
        fn get_state(&self) -> State {
            State::Connected
        }
        fn get_error(&self) -> remoting_host_s12::signal_strategy::Error {
            remoting_host_s12::signal_strategy::Error::Ok
        }
        fn get_local_address(&self) -> &SignalingAddress {
            &self.local_address
        }
        fn add_listener(&mut self, listener: Weak<RefCell<Self::Listener>>) {
            self.listeners.push(listener);
        }
        fn remove_listener(&mut self, listener: &Weak<RefCell<Self::Listener>>) {
            self.listeners.retain(|l| !l.ptr_eq(listener));
        }
        fn send_message(&mut self, message: FakeMessage) -> bool {
            if self.send_result {
                self.sent.push(message);
            }
            self.send_result
        }
        fn send_reply(&mut self, _message: FakeReply) -> bool {
            false
        }
        fn get_next_id(&mut self) -> String {
            let id = self.next_id.get();
            self.next_id.set(id + 1);
            format!("id{id}")
        }
    }

    const STANZA_ID: &str = "123";
    const REMOTE_USER: &str = "remote_user@domain.com";
    const UPPER_CASE_REMOTE_USER: &str = "REMOTE_USER@domain.com";

    fn address(id: &str) -> SignalingAddress {
        SignalingAddress::from_id(id)
    }

    /// One call of a reply callback: the identity of the request, its addressee
    /// and the reply.
    struct Entry {
        request: usize,
        addressee: String,
        reply: FakeReply,
    }

    type Log = Rc<RefCell<Vec<Entry>>>;

    fn recording_callback(log: &Log) -> ReplyCallback<FakeStrategy> {
        let log = Rc::clone(log);
        Box::new(move |request, reply| {
            log.borrow_mut().push(Entry {
                request: Rc::as_ptr(&request.core) as usize,
                addressee: request.addressee().to_string(),
                reply: reply.clone(),
            });
        })
    }

    fn identity(request: &IqRequest<FakeStrategy>) -> usize {
        Rc::as_ptr(&request.core) as usize
    }

    struct Fixture {
        strategy: Rc<RefCell<FakeStrategy>>,
        task_queue: TaskQueue,
        sender: IqSender<FakeStrategy>,
        log: Log,
    }

    fn fixture() -> Fixture {
        let strategy = Rc::new(RefCell::new(FakeStrategy::new()));
        let task_queue = TaskQueue::default();
        let sender = IqSender::new(Rc::clone(&strategy), task_queue.clone());
        assert_eq!(strategy.borrow().listeners.len(), 1);
        Fixture {
            strategy,
            task_queue,
            sender,
            log: Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn send_test_message(f: &Fixture) -> Option<IqRequest<FakeStrategy>> {
        let message = FakeMessage {
            message_id: STANZA_ID.to_string(),
            to: REMOTE_USER.to_string(),
        };
        let request = f
            .sender
            .send_iq(message.clone(), Some(recording_callback(&f.log)));
        assert_eq!(f.strategy.borrow().sent, vec![message]);
        request
    }

    fn deliver_response(f: &Fixture, from: &str) -> (bool, FakeReply) {
        let reply = FakeReply {
            reply_type: ReplyType::Result,
            error_type: None,
            message_id: STANZA_ID.to_string(),
            from: from.to_string(),
            text: String::new(),
        };
        let listener = f.strategy.borrow().listeners[0].upgrade();
        let handled = match listener {
            Some(listener) => listener
                .borrow_mut()
                .on_signaling_reply(&address(from), &reply),
            None => false,
        };
        (handled, reply)
    }

    #[test]
    fn send_iq_delivers_the_response() {
        let f = fixture();
        let request = send_test_message(&f).expect("request");
        let (handled, expected) = deliver_response(&f, REMOTE_USER);
        assert!(handled);
        f.task_queue.run_until_idle();
        let log = f.log.borrow();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].request, identity(&request));
        assert_eq!(log[0].addressee, REMOTE_USER);
        assert_eq!(log[0].reply, expected);
    }

    #[test]
    fn timeout_calls_back_with_timeout_reply() {
        let f = fixture();
        let request = send_test_message(&f).expect("request");
        request.set_timeout(TimeDelta::from_millis(2));
        f.task_queue.fast_forward_by(TimeDelta::from_millis(2));
        let log = f.log.borrow();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].request, identity(&request));
        assert_eq!(log[0].reply.reply_type, ReplyType::Error);
        assert_eq!(log[0].reply.error_type, Some(ErrorType::UnexpectedRequest));
        assert_eq!(log[0].reply.text, "timeout");
    }

    #[test]
    fn reply_from_upper_case_jid_is_normalized() {
        let f = fixture();
        let request = send_test_message(&f).expect("request");
        let (handled, expected) = deliver_response(&f, UPPER_CASE_REMOTE_USER);
        assert!(handled);
        f.task_queue.run_until_idle();
        let log = f.log.borrow();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].request, identity(&request));
        assert_eq!(log[0].reply, expected);
    }

    #[test]
    fn reply_from_other_jid_is_not_handled() {
        let f = fixture();
        let _request = send_test_message(&f);
        let (handled, _) = deliver_response(&f, "different_user@domain.com");
        assert!(!handled);
        f.task_queue.run_until_idle();
        assert!(f.log.borrow().is_empty());
    }

    #[test]
    fn dropping_the_request_cancels_its_callback() {
        let f = fixture();
        let request = send_test_message(&f);
        drop(request);
        let (handled, _) = deliver_response(&f, REMOTE_USER);
        assert!(!handled);
        f.task_queue.run_until_idle();
        assert!(f.log.borrow().is_empty());
    }

    #[test]
    fn failed_send_returns_no_request() {
        let f = fixture();
        f.strategy.borrow_mut().send_result = false;
        let message = FakeMessage {
            message_id: STANZA_ID.to_string(),
            to: REMOTE_USER.to_string(),
        };
        let request = f.sender.send_iq(message, Some(recording_callback(&f.log)));
        assert!(request.is_none());
        assert!(f.strategy.borrow().sent.is_empty());
    }

    #[test]
    fn empty_message_id_is_assigned_by_the_strategy() {
        let f = fixture();
        let message = FakeMessage {
            message_id: String::new(),
            to: REMOTE_USER.to_string(),
        };
        let _request = f.sender.send_iq(message, None);
        assert_eq!(f.strategy.borrow().sent[0].message_id, "id1");
    }

    #[test]
    fn dropping_the_sender_removes_the_listener() {
        let f = fixture();
        let Fixture {
            strategy, sender, ..
        } = f;
        drop(sender);
        assert!(strategy.borrow().listeners.is_empty());
    }
}
