// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/cast/api_bindings/manager.h` and `.cc`.
//!
//! The C++ `Manager` is an abstract class: `AddBinding` is implemented by the
//! platform. Here the platform is the [`BindingsBackend`] type parameter, and
//! `AddBinding` forwards to it.
//!
//! The ports that the manager wraps are held by a `Weak` reference in the
//! manager, as the C++ holds a `WeakPtr`. The wrapper holds a `Weak` to the
//! manager's state, which it needs to wrap and unwrap the ports of the messages
//! that it passes on.

use crate::message_port::{MessagePort, MessagePortReceiver, Port};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

/// `Manager::MessagePortConnectedHandler`: receives the ports that the page
/// connects to a port name. A `RepeatingCallback` is an `Rc<dyn Fn>` here.
pub type MessagePortConnectedHandler = Rc<dyn Fn(Port)>;

/// The platform part of a `Manager`: `AddBinding`.
pub trait BindingsBackend {
    /// Registers the script `binding_script` for injection in the frame, under
    /// `binding_name`. Replaces a binding with the same name.
    fn add_binding(&self, binding_name: &str, binding_script: &str);
}

/// The state that the manager and its wrapped ports share.
#[derive(Default)]
pub(crate) struct ManagerState {
    port_handlers: BTreeMap<Vec<u8>, MessagePortConnectedHandler>,
    connected_ports: Vec<Weak<DisconnectableMessagePort>>,
    origin: Vec<u8>,
}

/// `cast_api_bindings::Manager`.
pub struct Manager<B: BindingsBackend> {
    backend: B,
    state: Rc<RefCell<ManagerState>>,
}

impl<B: BindingsBackend> Manager<B> {
    /// `Manager()`.
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            state: Rc::new(RefCell::new(ManagerState::default())),
        }
    }

    /// `RegisterPortHandler`. Registers `handler` for the ports that the page
    /// connects to `port_name`. A name that is already registered keeps its
    /// handler.
    pub fn register_port_handler(&self, port_name: &[u8], handler: MessagePortConnectedHandler) {
        let mut state = self.state.borrow_mut();
        let is_new = !state.port_handlers.contains_key(port_name);
        debug_assert!(is_new, "the port name is already registered");
        if is_new {
            state.port_handlers.insert(port_name.to_vec(), handler);
        }
    }

    /// `UnregisterPortHandler`. The handler is dropped after the state is no
    /// longer borrowed.
    pub fn unregister_port_handler(&self, port_name: &[u8]) {
        let removed = self.state.borrow_mut().port_handlers.remove(port_name);
        debug_assert!(removed.is_some(), "the port name was not registered");
        drop(removed);
    }

    /// `AddBinding`: forwards to the platform.
    pub fn add_binding(&self, binding_name: &str, binding_script: &str) {
        self.backend.add_binding(binding_name, binding_script);
    }

    /// `origin()`: the origin of the document that is connected to the bindings
    /// session, or empty if the origin is opaque or not yet set.
    pub fn origin(&self) -> Vec<u8> {
        self.state.borrow().origin.clone()
    }

    /// `OnPortConnected`, called by the platform when the content requests a
    /// connection to `port_name`. Returns false if the port was missing or no
    /// handler is registered for the name, and the matchmaking port is dropped.
    pub fn on_port_connected(&self, port_name: &[u8], port: Option<Port>) -> bool {
        let Some(port) = port else {
            return false;
        };
        let handler = self.state.borrow().port_handlers.get(port_name).cloned();
        let Some(handler) = handler else {
            return false;
        };
        handler(wrap_port(&self.state, port));
        true
    }

    /// `SetOrigin`, called by the platform. Disconnecting from the previous
    /// origin closes all the ports that were connected during that session.
    pub fn set_origin(&self, origin: Vec<u8>) {
        {
            let state = self.state.borrow();
            if !origin.is_empty() && origin == state.origin {
                return;
            }
        }
        let ports = {
            let mut state = self.state.borrow_mut();
            state.origin = origin;
            state.connected_ports.retain(|port| port.strong_count() > 0);
            state.connected_ports.clone()
        };
        // Each port is disconnected with the state free, since a disconnect can
        // call its receiver.
        for port in ports {
            if let Some(port) = port.upgrade() {
                port.disconnect();
            }
        }
    }
}

/// `Manager::WrapPort`: wraps `port` in a port that the manager can disconnect.
fn wrap_port(state: &Rc<RefCell<ManagerState>>, port: Port) -> Port {
    let disconnectable = DisconnectableMessagePort::new(Rc::downgrade(state), port);
    {
        let mut state = state.borrow_mut();
        state.connected_ports.retain(|port| port.strong_count() > 0);
        state.connected_ports.push(Rc::downgrade(&disconnectable));
    }
    disconnectable
}

/// `Manager::UnwrapPort`: if `port` is a port that the manager wrapped, gives the
/// port that it wraps, or `None` if that port was already taken. Any other port
/// is given back as it is.
fn unwrap_port(state: &Rc<RefCell<ManagerState>>, port: Port) -> Option<Port> {
    let identity = port.identity();
    let found = {
        let mut state = state.borrow_mut();
        let position = state.connected_ports.iter().position(|entry| {
            entry.strong_count() > 0 && std::ptr::eq(entry.as_ptr().cast::<()>(), identity)
        });
        position.map(|index| state.connected_ports.remove(index))
    };
    match found {
        Some(entry) => match entry.upgrade() {
            Some(wrapper) => wrapper.take_port(),
            None => None,
        },
        None => Some(port),
    }
}

/// `Manager::DisconnectableMessagePort`: a port that the manager wraps around
/// the ports of the page, so that it can disconnect them on a change of origin.
struct DisconnectableMessagePort {
    /// `manager_`: the state of the manager, if it still exists.
    manager: Weak<RefCell<ManagerState>>,
    state: RefCell<DisconnectableState>,
    /// The port itself, as the receiver of the port that it wraps.
    weak_self: Weak<DisconnectableMessagePort>,
}

#[derive(Default)]
struct DisconnectableState {
    port: Option<Port>,
    receiver: Option<Weak<dyn MessagePortReceiver>>,
}

impl DisconnectableMessagePort {
    fn new(manager: Weak<RefCell<ManagerState>>, port: Port) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            manager,
            state: RefCell::new(DisconnectableState {
                port: Some(port),
                receiver: None,
            }),
            weak_self: weak.clone(),
        })
    }

    /// `GetWeakPtr`: a weak reference to this wrapper, for callbacks that must not
    /// keep it alive.
    fn get_weak_ptr(&self) -> Weak<DisconnectableMessagePort> {
        self.weak_self.clone()
    }

    /// `TakePort`: the wrapped port, unless it is gone or a receiver is set.
    fn take_port(&self) -> Option<Port> {
        let mut state = self.state.borrow_mut();
        if state.receiver.is_some() {
            return None;
        }
        state.port.take()
    }

    /// `Disconnect`: closes the wrapped port, and tells the receiver that the
    /// pipe is broken.
    fn disconnect(&self) {
        let port = self.state.borrow_mut().port.take();
        let Some(port) = port else {
            return;
        };
        port.close();
        drop(port);
        let receiver = self.state.borrow_mut().receiver.take();
        if let Some(receiver) = receiver.and_then(|receiver| receiver.upgrade()) {
            receiver.on_pipe_error();
        }
    }
}

impl MessagePort for DisconnectableMessagePort {
    fn post_message(&self, message: &[u8]) -> bool {
        let port = self.state.borrow().port.clone();
        port.is_some_and(|port| port.post_message(message))
    }

    fn post_message_with_transferables(&self, message: &[u8], ports: Vec<Port>) -> bool {
        let Some(port) = self.state.borrow().port.clone() else {
            return false;
        };
        let ports = if ports.is_empty() {
            ports
        } else {
            let Some(state) = self.manager.upgrade() else {
                return false;
            };
            let mut unwrapped = Vec::with_capacity(ports.len());
            for port in ports {
                match unwrap_port(&state, port) {
                    Some(port) => unwrapped.push(port),
                    None => return false,
                }
            }
            unwrapped
        };
        port.post_message_with_transferables(message, ports)
    }

    fn set_receiver(&self, receiver: Weak<dyn MessagePortReceiver>) {
        let port = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.receiver.is_none(), "the receiver is set only once");
            state.receiver = Some(receiver);
            state.port.clone()
        };
        if let Some(port) = port {
            let me: Weak<dyn MessagePortReceiver> = self.get_weak_ptr();
            port.set_receiver(me);
        }
    }

    fn close(&self) {
        let port = self.state.borrow_mut().port.take();
        if let Some(port) = port {
            port.close();
            drop(port);
        }
    }

    fn can_post_message(&self) -> bool {
        let port = self.state.borrow().port.clone();
        port.is_some_and(|port| port.can_post_message())
    }
}

impl MessagePortReceiver for DisconnectableMessagePort {
    fn on_message(&self, message: &[u8], ports: Vec<Port>) -> bool {
        let receiver = self
            .state
            .borrow()
            .receiver
            .clone()
            .and_then(|r| r.upgrade());
        let Some(receiver) = receiver else {
            return false;
        };
        let ports = if ports.is_empty() {
            ports
        } else {
            let Some(state) = self.manager.upgrade() else {
                return false;
            };
            ports
                .into_iter()
                .map(|port| wrap_port(&state, port))
                .collect()
        };
        receiver.on_message(message, ports)
    }

    fn on_pipe_error(&self) {
        let port = self.state.borrow_mut().port.take();
        drop(port);
        let receiver = self.state.borrow_mut().receiver.take();
        if let Some(receiver) = receiver.and_then(|receiver| receiver.upgrade()) {
            receiver.on_pipe_error();
        }
    }
}

#[cfg(test)]
mod tests {
    //! Port of `components/cast/api_bindings/manager_unittest.cc`. The
    //! `FakeManager` of the C++ is a `Manager` with a recording backend, and the
    //! platform ports are the in-memory pair of `message_port::test_support`.

    use super::*;
    use crate::message_port::test_support::{create_pair, TestMessagePortReceiver};
    use crate::scoped_api_binding::{Delegate, ScopedApiBinding};
    use chromium_base::task::TaskQueue;
    use std::cell::Cell;

    const TEST_PORT_NAME: &[u8] = b"cast.__platform__.cryptokeys";
    const TEST_BINDING_ID: &str = "cryptokeys";
    const TEST_BINDING_SCRIPT: &str = "// test script";

    #[derive(Default)]
    struct RecordingBackend {
        bindings: RefCell<Vec<(String, String)>>,
    }

    impl BindingsBackend for RecordingBackend {
        fn add_binding(&self, binding_name: &str, binding_script: &str) {
            self.bindings
                .borrow_mut()
                .push((binding_name.to_owned(), binding_script.to_owned()));
        }
    }

    #[derive(Default)]
    struct FakeDelegate {
        connected: Cell<u32>,
        disconnected: Cell<u32>,
        received: RefCell<Vec<Vec<u8>>>,
        on_disconnected_hook: RefCell<Option<Box<dyn FnOnce()>>>,
    }

    impl Delegate for FakeDelegate {
        fn get_port_name(&self) -> &[u8] {
            TEST_PORT_NAME
        }

        fn on_connected(&self) {
            self.connected.set(self.connected.get() + 1);
        }

        fn on_message(&self, message: &[u8]) -> bool {
            self.received.borrow_mut().push(message.to_vec());
            true
        }

        fn on_disconnected(&self) {
            self.disconnected.set(self.disconnected.get() + 1);
            let hook = self.on_disconnected_hook.borrow_mut().take();
            if let Some(hook) = hook {
                hook();
            }
        }
    }

    /// `ChildErrorReceiver`: counts the pipe errors of a child port.
    #[derive(Default)]
    struct ChildErrorReceiver {
        pipe_errors: Cell<u32>,
    }

    impl MessagePortReceiver for ChildErrorReceiver {
        fn on_message(&self, _message: &[u8], _ports: Vec<Port>) -> bool {
            true
        }

        fn on_pipe_error(&self) {
            self.pipe_errors.set(self.pipe_errors.get() + 1);
        }
    }

    /// `MultiPortReceiver`: takes the first port of a message as its child port.
    #[derive(Default)]
    struct MultiPortReceiver {
        child_port: RefCell<Option<Port>>,
        child_receiver: Rc<ChildErrorReceiver>,
        parent_pipe_errors: Cell<u32>,
    }

    impl MessagePortReceiver for MultiPortReceiver {
        fn on_message(&self, _message: &[u8], ports: Vec<Port>) -> bool {
            if let Some(child) = ports.into_iter().next() {
                let receiver: Rc<dyn MessagePortReceiver> = self.child_receiver.clone();
                child.set_receiver(Rc::downgrade(&receiver));
                *self.child_port.borrow_mut() = Some(child);
            }
            true
        }

        fn on_pipe_error(&self) {
            self.parent_pipe_errors
                .set(self.parent_pipe_errors.get() + 1);
        }
    }

    struct Fixture {
        queue: TaskQueue,
        manager: Rc<Manager<RecordingBackend>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                manager: Rc::new(Manager::new(RecordingBackend::default())),
            }
        }

        fn connect(&self, port_name: &[u8], port: Port) -> bool {
            self.manager.on_port_connected(port_name, Some(port))
        }
    }

    fn weak_receiver<T: MessagePortReceiver + 'static>(
        receiver: &Rc<T>,
    ) -> Weak<dyn MessagePortReceiver> {
        let shared: Rc<dyn MessagePortReceiver> = receiver.clone();
        Rc::downgrade(&shared)
    }

    fn make_binding(
        manager: &Rc<Manager<RecordingBackend>>,
        delegate: &Rc<FakeDelegate>,
    ) -> Rc<ScopedApiBinding<RecordingBackend>> {
        let shared: Rc<dyn Delegate> = delegate.clone();
        let delegate_weak: Weak<dyn Delegate> = Rc::downgrade(&shared);
        ScopedApiBinding::new(
            Rc::clone(manager),
            Some(delegate_weak),
            TEST_BINDING_ID,
            TEST_BINDING_SCRIPT,
        )
    }

    /// Returns the message and port lists received by `receiver`, after the
    /// queue runs idle.
    fn messages(queue: &TaskQueue, receiver: &TestMessagePortReceiver) -> Vec<Vec<u8>> {
        queue.run_until_idle();
        receiver
            .buffer
            .borrow()
            .iter()
            .map(|(m, _)| m.clone())
            .collect()
    }

    #[test]
    fn disconnects_connected_ports_when_origin_changes() {
        let fx = Fixture::new();
        let delegate = Rc::new(FakeDelegate::default());
        let binding = make_binding(&fx.manager, &delegate);
        fx.manager.set_origin(b"https://b.test".to_vec());
        assert_eq!(fx.manager.origin(), b"https://b.test".to_vec());

        let client_receiver = Rc::new(TestMessagePortReceiver::default());
        let (client, server) = create_pair(&fx.queue);
        client.set_receiver(weak_receiver(&client_receiver));
        assert!(fx.connect(TEST_PORT_NAME, server));
        assert_eq!(delegate.connected.get(), 1);
        assert_eq!(delegate.disconnected.get(), 0);

        assert!(client.post_message(b"ping_from_b"));
        fx.queue.run_until_idle();
        assert_eq!(delegate.received.borrow().len(), 1);
        assert_eq!(delegate.received.borrow()[0], b"ping_from_b".to_vec());

        assert!(binding.send_message(b"pong_to_b"));
        assert_eq!(
            messages(&fx.queue, &client_receiver),
            vec![b"pong_to_b".to_vec()]
        );

        // Navigating away clears the origin and disconnects active ports.
        fx.manager.set_origin(Vec::new());
        assert_eq!(fx.manager.origin(), Vec::<u8>::new());
        assert_eq!(delegate.disconnected.get(), 1);
        assert!(!binding.send_message(b"dropped_after_origin_reset"));
        fx.queue.run_until_idle();
        assert!(*client_receiver.pipe_errors.borrow() >= 1);
    }

    #[test]
    fn allows_reconnecting_new_port_after_origin_change() {
        let fx = Fixture::new();
        let delegate = Rc::new(FakeDelegate::default());
        let binding = make_binding(&fx.manager, &delegate);
        fx.manager.set_origin(b"https://b.test".to_vec());

        let old_client_receiver = Rc::new(TestMessagePortReceiver::default());
        let (old_client, old_server) = create_pair(&fx.queue);
        old_client.set_receiver(weak_receiver(&old_client_receiver));
        assert!(fx.connect(TEST_PORT_NAME, old_server));

        fx.manager.set_origin(b"https://a.test".to_vec());
        fx.queue.run_until_idle();
        assert!(*old_client_receiver.pipe_errors.borrow() >= 1);
        assert_eq!(delegate.disconnected.get(), 1);

        let new_client_receiver = Rc::new(TestMessagePortReceiver::default());
        let (new_client, new_server) = create_pair(&fx.queue);
        new_client.set_receiver(weak_receiver(&new_client_receiver));
        assert!(fx.connect(TEST_PORT_NAME, new_server));
        assert_eq!(delegate.connected.get(), 2);

        assert!(new_client.post_message(b"ping_from_a"));
        fx.queue.run_until_idle();
        assert_eq!(*delegate.received.borrow(), vec![b"ping_from_a".to_vec()]);
        drop(binding);
    }

    #[test]
    fn keeps_connected_ports_when_origin_is_unchanged() {
        let fx = Fixture::new();
        let delegate = Rc::new(FakeDelegate::default());
        let binding = make_binding(&fx.manager, &delegate);
        fx.manager.set_origin(b"https://a.test".to_vec());

        let client_receiver = Rc::new(TestMessagePortReceiver::default());
        let (client, server) = create_pair(&fx.queue);
        client.set_receiver(weak_receiver(&client_receiver));
        assert!(fx.connect(TEST_PORT_NAME, server));
        assert_eq!(delegate.connected.get(), 1);

        fx.manager.set_origin(b"https://a.test".to_vec());
        assert_eq!(delegate.disconnected.get(), 0);
        assert!(binding.send_message(b"still_connected"));
        assert_eq!(
            messages(&fx.queue, &client_receiver),
            vec![b"still_connected".to_vec()]
        );
    }

    #[test]
    fn disconnects_transferred_child_sub_ports_when_origin_changes() {
        let fx = Fixture::new();
        let multi = Rc::new(MultiPortReceiver::default());
        // The handler keeps the port it is given, as the C++ test does.
        let parent_ports: Rc<RefCell<Vec<Port>>> = Rc::new(RefCell::new(Vec::new()));
        let handler_target = Rc::clone(&multi);
        let kept_ports = Rc::clone(&parent_ports);
        fx.manager.register_port_handler(
            TEST_PORT_NAME,
            Rc::new(move |port: Port| {
                port.set_receiver(weak_receiver(&handler_target));
                kept_ports.borrow_mut().push(port);
            }),
        );
        fx.manager.set_origin(b"https://b.test".to_vec());

        let client_parent_receiver = Rc::new(TestMessagePortReceiver::default());
        let (client_parent, server_parent) = create_pair(&fx.queue);
        client_parent.set_receiver(weak_receiver(&client_parent_receiver));
        assert!(fx.connect(TEST_PORT_NAME, server_parent));

        let client_child_receiver = Rc::new(TestMessagePortReceiver::default());
        let (client_child, server_child) = create_pair(&fx.queue);
        client_child.set_receiver(weak_receiver(&client_child_receiver));
        assert!(client_parent.post_message_with_transferables(b"bind_child", vec![server_child]));
        fx.queue.run_until_idle();
        assert!(multi.child_port.borrow().is_some());

        fx.manager.set_origin(b"https://a.test".to_vec());
        assert_eq!(multi.parent_pipe_errors.get(), 1);
        assert_eq!(multi.child_receiver.pipe_errors.get(), 1);
        fx.queue.run_until_idle();
        assert!(*client_parent_receiver.pipe_errors.borrow() >= 1);
        assert!(*client_child_receiver.pipe_errors.borrow() >= 1);
        let child = multi.child_port.borrow().clone();
        assert!(child.is_some_and(|child| !child.can_post_message()));
        fx.manager.unregister_port_handler(TEST_PORT_NAME);
    }

    #[test]
    fn disconnects_ports_when_set_origin_empty_from_initial_empty_origin() {
        let fx = Fixture::new();
        let delegate = Rc::new(FakeDelegate::default());
        let _binding = make_binding(&fx.manager, &delegate);
        assert_eq!(fx.manager.origin(), Vec::<u8>::new());

        let client_receiver = Rc::new(TestMessagePortReceiver::default());
        let (client, server) = create_pair(&fx.queue);
        client.set_receiver(weak_receiver(&client_receiver));
        assert!(fx.connect(TEST_PORT_NAME, server));
        assert_eq!(delegate.connected.get(), 1);

        fx.manager.set_origin(Vec::new());
        assert_eq!(delegate.disconnected.get(), 1);
        fx.queue.run_until_idle();
        assert!(*client_receiver.pipe_errors.borrow() >= 1);
    }

    #[test]
    fn handles_pre_connect_send_message_and_peer_pipe_error() {
        let fx = Fixture::new();
        let delegate = Rc::new(FakeDelegate::default());
        let binding = make_binding(&fx.manager, &delegate);
        assert!(!binding.send_message(b"before_connect"));

        let (client, server) = create_pair(&fx.queue);
        assert!(fx.connect(TEST_PORT_NAME, server));
        client.close();
        drop(client);
        fx.queue.run_until_idle();
        assert_eq!(delegate.disconnected.get(), 1);
        assert!(!binding.send_message(b"after_peer_close"));
    }

    #[test]
    fn handles_reentrant_scoped_api_binding_destruction_during_set_origin() {
        let fx = Fixture::new();
        let delegate = Rc::new(FakeDelegate::default());
        let binding = RefCell::new(Some(make_binding(&fx.manager, &delegate)));
        let binding = Rc::new(binding);
        fx.manager.set_origin(b"https://b.test".to_vec());

        let (client, server) = create_pair(&fx.queue);
        assert!(fx.connect(TEST_PORT_NAME, server));
        let held = Rc::clone(&binding);
        *delegate.on_disconnected_hook.borrow_mut() = Some(Box::new(move || {
            held.borrow_mut().take();
        }));
        fx.manager.set_origin(b"https://a.test".to_vec());
        assert!(binding.borrow().is_none());
        assert_eq!(delegate.disconnected.get(), 1);
        drop(client);
    }

    #[test]
    fn unwraps_manager_provided_sub_port_when_forwarded_via_post_message() {
        let fx = Fixture::new();
        let receiver_server = Rc::new(TestMessagePortReceiver::default());
        let forwarder_server = Rc::new(TestMessagePortReceiver::default());
        // The handler keeps the port it is given, as the C++ test does.
        let receiver_ports: Rc<RefCell<Vec<Port>>> = Rc::new(RefCell::new(Vec::new()));
        let held_receiver = Rc::clone(&receiver_server);
        let kept_ports = Rc::clone(&receiver_ports);
        fx.manager.register_port_handler(
            TEST_PORT_NAME,
            Rc::new(move |port: Port| {
                port.set_receiver(weak_receiver(&held_receiver));
                kept_ports.borrow_mut().push(port);
            }),
        );
        let held_forwarder = Rc::clone(&forwarder_server);
        let forwarder_port: Rc<RefCell<Option<Port>>> = Rc::new(RefCell::new(None));
        let forwarder_slot = Rc::clone(&forwarder_port);
        fx.manager.register_port_handler(
            b"cast.__platform__.forwarder",
            Rc::new(move |port: Port| {
                port.set_receiver(weak_receiver(&held_forwarder));
                *forwarder_slot.borrow_mut() = Some(port);
            }),
        );
        fx.manager.set_origin(b"https://a.test".to_vec());

        let sender_client_receiver = Rc::new(TestMessagePortReceiver::default());
        let (sender_client, sender_server) = create_pair(&fx.queue);
        sender_client.set_receiver(weak_receiver(&sender_client_receiver));
        assert!(fx.connect(TEST_PORT_NAME, sender_server));

        let target_client_receiver = Rc::new(TestMessagePortReceiver::default());
        let (target_client, target_server) = create_pair(&fx.queue);
        target_client.set_receiver(weak_receiver(&target_client_receiver));
        assert!(fx.connect(b"cast.__platform__.forwarder", target_server));

        let sub_client_receiver = Rc::new(TestMessagePortReceiver::default());
        let (sub_client, sub_server) = create_pair(&fx.queue);
        sub_client.set_receiver(weak_receiver(&sub_client_receiver));
        assert!(sender_client.post_message_with_transferables(b"incoming_sub", vec![sub_server]));
        fx.queue.run_until_idle();
        let wrapped = receiver_server.buffer.borrow_mut().remove(0).1;
        assert_eq!(wrapped.len(), 1);
        let wrapped_sub = wrapped.into_iter().next().unwrap_or_else(|| unreachable!());

        let forwarder = forwarder_port.borrow().clone();
        let Some(forwarder) = forwarder else {
            panic!("the forwarder port was not connected");
        };
        assert!(forwarder.post_message_with_transferables(b"forwarded_sub", vec![wrapped_sub]));
        fx.queue.run_until_idle();
        let forwarded = target_client_receiver.buffer.borrow_mut().remove(0).1;
        assert_eq!(forwarded.len(), 1);
        let received_sub = forwarded
            .into_iter()
            .next()
            .unwrap_or_else(|| unreachable!());

        let received_sub_receiver = Rc::new(TestMessagePortReceiver::default());
        received_sub.set_receiver(weak_receiver(&received_sub_receiver));
        assert!(received_sub.post_message(b"hello_over_forwarded_sub"));
        assert_eq!(
            messages(&fx.queue, &sub_client_receiver),
            vec![b"hello_over_forwarded_sub".to_vec()]
        );
        fx.manager
            .unregister_port_handler(b"cast.__platform__.forwarder");
        fx.manager.unregister_port_handler(TEST_PORT_NAME);
    }

    #[test]
    fn rejects_forwarding_disconnected_manager_port() {
        let fx = Fixture::new();
        let held_port: Rc<RefCell<Option<Port>>> = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&held_port);
        fx.manager.register_port_handler(
            TEST_PORT_NAME,
            Rc::new(move |port: Port| {
                *slot.borrow_mut() = Some(port);
            }),
        );
        fx.manager.set_origin(b"https://b.test".to_vec());
        let (_old_client, old_server) = create_pair(&fx.queue);
        assert!(fx.connect(TEST_PORT_NAME, old_server));
        let stale_wrapper = held_port.borrow_mut().take();
        let Some(stale_wrapper) = stale_wrapper else {
            panic!("the port was not handed to the handler");
        };

        // Disconnecting leaves the wrapper in place with no inner port.
        fx.manager.set_origin(b"https://a.test".to_vec());
        let new_client_receiver = Rc::new(TestMessagePortReceiver::default());
        let (new_client, new_server) = create_pair(&fx.queue);
        new_client.set_receiver(weak_receiver(&new_client_receiver));
        assert!(fx.connect(TEST_PORT_NAME, new_server));
        let held = held_port.borrow().clone();
        let Some(held) = held else {
            panic!("the new port was not handed to the handler");
        };
        let held_port_receiver = Rc::new(TestMessagePortReceiver::default());
        held.set_receiver(weak_receiver(&held_port_receiver));
        assert!(held.can_post_message());

        assert!(!held.post_message_with_transferables(b"stale_port", vec![stale_wrapper]));
        assert!(held.post_message(b"still_working"));
        assert_eq!(
            messages(&fx.queue, &new_client_receiver),
            vec![b"still_working".to_vec()]
        );
        fx.manager.unregister_port_handler(TEST_PORT_NAME);
    }
}
