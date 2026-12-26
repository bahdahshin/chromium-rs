// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gdbus_connection_ref_unittest.cc`.
//!
//! The C++ tests talk to `dbus::TestService` on a real session bus. Here the
//! backend is `FakeBus`, which has the service of that test: the object
//! `/org/chromium/TestObject`, the interface `org.chromium.TestInterface` with
//! its methods, its properties and its `Test` signal, and the
//! `org.freedesktop.DBus.Peer.Ping` method of the bus.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use remoting_base_s1::loggable::Loggable;
use remoting_host_s4::linux::gvariant_ref::{
    Boxed, GVariantRef, Ignored, ObjectPath, ObjectPathCStr,
};

use super::*;

const SERVICE_NAME: &str = "org.chromium.TestService";
const SERVICE_UNIQUE_NAME: &str = ":1.42";
const CLIENT_UNIQUE_NAME: &str = ":1.7";
const OBJECT_PATH: &str = "/org/chromium/TestObject";
const TEST_INTERFACE: &str = "org.chromium.TestInterface";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const METHOD_NAMES: [&str; 4] = ["Echo", "SlowEcho", "AsyncEcho", "BrokenMethod"];

/// The method `AsyncEcho`. The C++ test calls it with `(s)` and gets `(s)` back.
struct AsyncEcho;

impl MethodSpec for AsyncEcho {
    const INTERFACE_NAME: &'static str = TEST_INTERFACE;
    const METHOD_NAME: &'static str = "AsyncEcho";
    const IN_TYPE: &'static str = "(s)";
    const OUT_TYPE: &'static str = "(s)";
}

/// The method `BrokenMethod`, which takes any arguments and always fails.
struct BrokenMethod;

impl MethodSpec for BrokenMethod {
    const INTERFACE_NAME: &'static str = TEST_INTERFACE;
    const METHOD_NAME: &'static str = "BrokenMethod";
    const IN_TYPE: &'static str = "r";
    const OUT_TYPE: &'static str = "()";
}

/// The property `Name`, which is readable and writable.
struct NameProperty;

impl PropertySpec for NameProperty {
    const INTERFACE_NAME: &'static str = TEST_INTERFACE;
    const PROPERTY_NAME: &'static str = "Name";
    const TYPE: &'static str = "s";
    const READABLE: bool = true;
    const WRITABLE: bool = true;
}

/// The property `Methods`, which is read-only.
struct MethodsProperty;

impl PropertySpec for MethodsProperty {
    const INTERFACE_NAME: &'static str = TEST_INTERFACE;
    const PROPERTY_NAME: &'static str = "Methods";
    const TYPE: &'static str = "as";
    const READABLE: bool = true;
    const WRITABLE: bool = false;
}

/// The signal `Test`, which carries one string.
struct TestSignal;

impl SignalSpec for TestSignal {
    const INTERFACE_NAME: &'static str = TEST_INTERFACE;
    const SIGNAL_NAME: &'static str = "Test";
    const TYPE: &'static str = "(s)";
}

/// `org.freedesktop.DBus.Properties.PropertiesChanged`.
struct PropertiesChanged;

impl SignalSpec for PropertiesChanged {
    const INTERFACE_NAME: &'static str = PROPERTIES_INTERFACE;
    const SIGNAL_NAME: &'static str = "PropertiesChanged";
    const TYPE: &'static str = "(sa{sv}as)";
}

/// A subscription on the fake bus.
struct Subscription {
    id: u32,
    sender: Option<String>,
    object_path: Option<String>,
    interface_name: Option<String>,
    signal_name: Option<String>,
    on_signal: Rc<dyn Fn(RawSignal)>,
}

/// An in-memory bus with one service. Calls complete before they return, and
/// signals are delivered before the call that emits them returns. The wrapper
/// posts the results to its task queue, so the tests run the queue to see them.
struct FakeBus {
    service_name: RefCell<String>,
    subscriptions: RefCell<Vec<Subscription>>,
    next_subscription_id: Cell<u32>,
}

impl FakeBus {
    fn new() -> Self {
        Self {
            service_name: RefCell::new("TestService".to_string()),
            subscriptions: RefCell::new(Vec::new()),
            next_subscription_id: Cell::new(1),
        }
    }

    /// Delivers a signal to every matching subscription. No borrow is held while
    /// the callbacks run.
    fn emit(
        &self,
        sender: &str,
        object_path: &str,
        interface_name: &str,
        signal_name: &str,
        arguments: GVariantRef,
    ) {
        let targets: Vec<Rc<dyn Fn(RawSignal)>> = self
            .subscriptions
            .borrow()
            .iter()
            .filter(|subscription| {
                let sender_matches = subscription.sender.as_deref().is_none_or(|filter| {
                    // The well-known name of the service is the unique name too.
                    filter == sender || (filter == SERVICE_NAME && sender == SERVICE_UNIQUE_NAME)
                });
                sender_matches
                    && subscription
                        .object_path
                        .as_deref()
                        .is_none_or(|filter| filter == object_path)
                    && subscription
                        .interface_name
                        .as_deref()
                        .is_none_or(|filter| filter == interface_name)
                    && subscription
                        .signal_name
                        .as_deref()
                        .is_none_or(|filter| filter == signal_name)
            })
            .map(|subscription| subscription.on_signal.clone())
            .collect();
        for on_signal in targets {
            on_signal(RawSignal {
                sender: sender.to_string(),
                object_path: object_path.to_string(),
                interface_name: interface_name.to_string(),
                signal_name: signal_name.to_string(),
                arguments: arguments.clone(),
            });
        }
    }

    /// Sends the `Test` signal of the service, from `object_path`.
    fn send_test_signal(&self, message: &str, object_path: &str) {
        let arguments = GVariantRef::from_value(&(message,)).expect("signal arguments");
        self.emit(
            SERVICE_UNIQUE_NAME,
            object_path,
            TEST_INTERFACE,
            "Test",
            arguments,
        );
    }

    /// Handles a method call and returns the reply, or the error message.
    fn dispatch(&self, request: &RawCall) -> Result<GVariantRef, String> {
        let to_error = |loggable: Loggable| loggable.to_log_string();
        let object_path = request.object_path.as_str();
        let reply = match (
            request.bus_name.as_deref(),
            request.interface_name.as_str(),
            request.method_name.as_str(),
        ) {
            (Some("org.freedesktop.DBus"), "org.freedesktop.DBus.Peer", "Ping") => {
                GVariantRef::from_value(&()).map_err(to_error)?
            }
            (Some(SERVICE_NAME), TEST_INTERFACE, "Echo" | "SlowEcho" | "AsyncEcho")
                if object_path == OBJECT_PATH =>
            {
                request.arguments.clone()
            }
            (Some(SERVICE_NAME), TEST_INTERFACE, "BrokenMethod") => {
                return Err("BrokenMethod always fails.".to_string());
            }
            (Some(SERVICE_NAME), PROPERTIES_INTERFACE, "Get") if object_path == OBJECT_PATH => {
                let interface = request
                    .arguments
                    .get(0)
                    .and_then(|v| v.string_view().map(str::to_string));
                let property = request
                    .arguments
                    .get(1)
                    .and_then(|v| v.string_view().map(str::to_string));
                match (interface.as_deref(), property.as_deref()) {
                    (Some(TEST_INTERFACE), Some("Name")) => {
                        let name = self.service_name.borrow().clone();
                        GVariantRef::from_value(&(Boxed { value: name },)).map_err(to_error)?
                    }
                    (Some(TEST_INTERFACE), Some("Methods")) => {
                        let methods: Vec<String> =
                            METHOD_NAMES.iter().map(|m| m.to_string()).collect();
                        GVariantRef::from_value(&(Boxed { value: methods },)).map_err(to_error)?
                    }
                    _ => return Err("Unknown property.".to_string()),
                }
            }
            (Some(SERVICE_NAME), PROPERTIES_INTERFACE, "Set") if object_path == OBJECT_PATH => {
                let interface = request
                    .arguments
                    .get(0)
                    .and_then(|v| v.string_view().map(str::to_string));
                let property = request
                    .arguments
                    .get(1)
                    .and_then(|v| v.string_view().map(str::to_string));
                let value = request
                    .arguments
                    .get(2)
                    .and_then(|variant| variant.get(0))
                    .and_then(|v| v.string_view().map(str::to_string));
                match (interface.as_deref(), property.as_deref(), value) {
                    (Some(TEST_INTERFACE), Some("Name"), Some(value)) => {
                        *self.service_name.borrow_mut() = value.clone();
                        // The service reports the change of the property.
                        let mut changed = BTreeMap::new();
                        changed.insert(
                            "Name".to_string(),
                            Boxed {
                                value: value.clone(),
                            },
                        );
                        let arguments = GVariantRef::from_value(&(
                            TEST_INTERFACE,
                            changed,
                            Vec::<String>::new(),
                        ))
                        .map_err(to_error)?;
                        self.emit(
                            SERVICE_UNIQUE_NAME,
                            OBJECT_PATH,
                            PROPERTIES_INTERFACE,
                            "PropertiesChanged",
                            arguments,
                        );
                        GVariantRef::from_value(&()).map_err(to_error)?
                    }
                    _ => return Err("Unknown property.".to_string()),
                }
            }
            _ => return Err("No such method.".to_string()),
        };
        Ok(reply)
    }
}

impl GDBusConnectionBackend for FakeBus {
    fn unique_name(&self) -> Option<String> {
        Some(CLIENT_UNIQUE_NAME.to_string())
    }

    fn call(&self, request: RawCall, on_complete: RawReplyCallback) {
        let result = self
            .dispatch(&request)
            .map(|reply| (reply, GDBusFdList::default()));
        on_complete(result);
    }

    fn signal_subscribe(
        &self,
        sender: Option<&str>,
        object_path: Option<&str>,
        interface_name: Option<&str>,
        signal_name: Option<&str>,
        on_signal: Rc<dyn Fn(RawSignal)>,
    ) -> u32 {
        let id = self.next_subscription_id.get();
        self.next_subscription_id.set(id + 1);
        self.subscriptions.borrow_mut().push(Subscription {
            id,
            sender: sender.map(str::to_string),
            object_path: object_path.map(str::to_string),
            interface_name: interface_name.map(str::to_string),
            signal_name: signal_name.map(str::to_string),
            on_signal,
        });
        id
    }

    fn signal_unsubscribe(&self, subscription_id: u32) {
        // Removed under the borrow, and dropped after it ends, since dropping
        // the callback can run code.
        let removed = {
            let mut subscriptions = self.subscriptions.borrow_mut();
            let position = subscriptions
                .iter()
                .position(|subscription| subscription.id == subscription_id);
            position.map(|position| subscriptions.remove(position))
        };
        drop(removed);
    }
}

struct FakeProvider(Rc<FakeBus>);

impl GBusProvider for FakeProvider {
    fn bus_get(&self, _bus: GBusType, on_complete: BusGetCallback) {
        on_complete(Ok(self.0.clone()));
    }
}

/// The fixture of `GDBusConnectionRefTest`.
struct Fixture {
    queue: TaskQueue,
    bus: Rc<FakeBus>,
    connection: GDBusConnectionRef,
}

fn setup() -> Fixture {
    let queue = TaskQueue::default();
    let bus = Rc::new(FakeBus::new());
    let provider = FakeProvider(bus.clone());
    let created: Rc<RefCell<Option<Result<GDBusConnectionRef, Loggable>>>> =
        Rc::new(RefCell::new(None));
    let slot = created.clone();
    GDBusConnectionRef::create_for_session_bus(
        &provider,
        queue.clone(),
        Box::new(move |result| *slot.borrow_mut() = Some(result)),
    );
    queue.run_until_idle();
    let connection = created
        .borrow_mut()
        .take()
        .expect("the connection callback ran")
        .expect("the connection was created");
    Fixture {
        queue,
        bus,
        connection,
    }
}

/// The results of a callback, in the order they arrived.
type Results<T> = Rc<RefCell<Vec<T>>>;

/// Returns the results of a reply callback, and the callback itself.
fn reply_sink<T: 'static>() -> (Results<Result<T, Loggable>>, CallCallback<T>) {
    let results = Rc::new(RefCell::new(Vec::new()));
    let sink = results.clone();
    (
        results,
        Box::new(move |result| sink.borrow_mut().push(result)),
    )
}

/// Returns the results of a signal callback, and the callback itself.
fn signal_sink<T: 'static>() -> (Results<T>, SignalCallback<T>) {
    let results = Rc::new(RefCell::new(Vec::new()));
    let sink = results.clone();
    (results, Rc::new(move |value| sink.borrow_mut().push(value)))
}

fn object_path(path: &str) -> ObjectPathCStr<'_> {
    ObjectPathCStr::try_from(path).expect("a valid object path")
}

/// Calls `org.freedesktop.DBus.Peer.Ping` on the bus, as the C++ `PingBus()`.
fn ping_bus(fixture: &Fixture) {
    let (results, callback) = reply_sink::<Ignored>();
    fixture.connection.call(
        CallTarget {
            bus_name: Some("org.freedesktop.DBus"),
            object_path: object_path("/"),
            interface_name: "org.freedesktop.DBus.Peer",
            method_name: "Ping",
        },
        &(),
        callback,
        CallOptions::default(),
    );
    fixture.queue.run_until_idle();
    assert!(results.borrow()[0].is_ok());
}

#[test]
fn method_call() {
    let fixture = setup();
    let messages = ["one", "two", "three"];
    let mut results = Vec::new();
    for message in messages {
        let (sink, callback) = reply_sink::<(String,)>();
        fixture
            .connection
            .call_method::<AsyncEcho, (&str,), (String,)>(
                Some(SERVICE_NAME),
                object_path(OBJECT_PATH),
                &(message,),
                callback,
                CallOptions::default(),
            );
        results.push(sink);
    }
    fixture.queue.run_until_idle();

    for (index, sink) in results.iter().enumerate() {
        let sink = sink.borrow();
        assert!(sink[0].is_ok());
        assert_eq!(
            sink[0].as_ref().ok().map(|reply| reply.0.as_str()),
            Some(messages[index])
        );
    }
}

#[test]
fn method_call_error() {
    let fixture = setup();
    let (sink, callback) = reply_sink::<()>();
    fixture.connection.call_method::<BrokenMethod, (), ()>(
        Some(SERVICE_NAME),
        object_path(OBJECT_PATH),
        &(),
        callback,
        CallOptions::default(),
    );
    fixture.queue.run_until_idle();
    assert!(sink.borrow()[0].is_err());
}

#[test]
fn get_property() {
    let fixture = setup();
    let (name_sink, name_callback) = reply_sink::<String>();
    let (methods_sink, methods_callback) = reply_sink::<Vec<String>>();
    fixture
        .connection
        .get_property_spec::<NameProperty, String>(
            Some(SERVICE_NAME),
            object_path(OBJECT_PATH),
            name_callback,
            CallOptions::default(),
        );
    fixture
        .connection
        .get_property_spec::<MethodsProperty, Vec<String>>(
            Some(SERVICE_NAME),
            object_path(OBJECT_PATH),
            methods_callback,
            CallOptions::default(),
        );
    fixture.queue.run_until_idle();

    assert_eq!(
        name_sink.borrow()[0].as_ref().ok().map(String::as_str),
        Some("TestService")
    );
    assert_eq!(
        methods_sink.borrow()[0].as_ref().ok(),
        Some(
            &METHOD_NAMES
                .iter()
                .map(|m| m.to_string())
                .collect::<Vec<_>>()
        )
    );
}

#[test]
fn set_property() {
    // The service does not keep the value that is set, so the test listens for
    // the PropertiesChanged signal, as the C++ test does.
    let fixture = setup();
    let (changes, change_callback) = signal_sink::<GVariantRef>();
    let _subscription = fixture
        .connection
        .signal_subscribe_spec::<PropertiesChanged, GVariantRef>(
            Some(SERVICE_NAME),
            Some(object_path(OBJECT_PATH)),
            change_callback,
        );

    let (set_results, set_callback) = reply_sink::<()>();
    let value = "new value";
    fixture.connection.set_property_spec::<NameProperty, &str>(
        Some(SERVICE_NAME),
        object_path(OBJECT_PATH),
        &value,
        set_callback,
        CallOptions::default(),
    );
    fixture.queue.run_until_idle();

    assert!(set_results.borrow()[0].is_ok());
    let changes = changes.borrow();
    let change = &changes[0];
    assert_eq!(
        change
            .get(0)
            .and_then(|v| v.string_view().map(str::to_string))
            .as_deref(),
        Some(TEST_INTERFACE)
    );
    let changed_properties = change.get(1).expect("the changed properties");
    assert_eq!(
        changed_properties.look_up(&"Name"),
        Some(GVariantRef::from_value(&Boxed { value }).expect("a variant"))
    );
}

#[test]
fn signal_subscribe() {
    let fixture = setup();
    let (received, callback) = signal_sink::<(String,)>();
    let _subscription = fixture
        .connection
        .signal_subscribe_spec::<TestSignal, (String,)>(
            Some(SERVICE_NAME),
            Some(object_path(OBJECT_PATH)),
            callback,
        );
    // The subscription is only in place once the bus has handled it. The bus
    // ping stands in for the wait of the C++ test.
    ping_bus(&fixture);

    fixture.bus.send_test_signal("message1", OBJECT_PATH);
    fixture.queue.run_until_idle();
    assert_eq!(
        received.borrow().last().map(|t| t.0.as_str()),
        Some("message1")
    );

    fixture.bus.send_test_signal("message2", OBJECT_PATH);
    fixture.queue.run_until_idle();
    assert_eq!(
        received.borrow().last().map(|t| t.0.as_str()),
        Some("message2")
    );
    assert_eq!(received.borrow().len(), 2);
}

#[test]
fn drop_subscription() {
    let fixture = setup();
    let (received, callback) = signal_sink::<(String,)>();
    let original = fixture
        .connection
        .signal_subscribe_spec::<TestSignal, (String,)>(
            Some(SERVICE_NAME),
            Some(object_path(OBJECT_PATH)),
            callback.clone(),
        );
    ping_bus(&fixture);
    fixture.bus.send_test_signal("message1", OBJECT_PATH);
    fixture.queue.run_until_idle();

    // A new subscription at the root object. The original one is dropped.
    drop(original);
    let _root_subscription = fixture
        .connection
        .signal_subscribe_spec::<TestSignal, (String,)>(
            Some(SERVICE_NAME),
            Some(object_path("/")),
            callback,
        );
    ping_bus(&fixture);

    // The next signal on the test object is ignored, but the one from the root
    // object matches the new subscription.
    fixture.bus.send_test_signal("message2", OBJECT_PATH);
    fixture.bus.send_test_signal("message3", "/");
    fixture.queue.run_until_idle();

    let messages: Vec<String> = received.borrow().iter().map(|t| t.0.clone()).collect();
    assert_eq!(messages, ["message1", "message3"]);
}

#[test]
fn subscribe_all() {
    let fixture = setup();
    let connection_name = SERVICE_UNIQUE_NAME;
    type Received = (String, ObjectPath, String, String, GVariantRef);
    let received: Results<Received> = Rc::new(RefCell::new(Vec::new()));
    let sink = received.clone();
    let callback: DetailedSignalCallback<GVariantRef> = Rc::new(
        move |sender: String,
              object_path: ObjectPath,
              interface_name: String,
              signal_name: String,
              arguments: GVariantRef| {
            sink.borrow_mut()
                .push((sender, object_path, interface_name, signal_name, arguments));
        },
    );
    let _subscription = fixture.connection.signal_subscribe_detailed::<GVariantRef>(
        Some(SERVICE_NAME),
        None,
        None,
        None,
        callback,
    );
    ping_bus(&fixture);

    fixture.bus.send_test_signal("message1", OBJECT_PATH);
    fixture.queue.run_until_idle();
    {
        let received = received.borrow();
        let (sender, path, interface, signal, arguments) = &received[0];
        assert_eq!(sender, connection_name);
        assert_eq!(path.value(), OBJECT_PATH);
        assert_eq!(interface, TEST_INTERFACE);
        assert_eq!(signal, "Test");
        assert_eq!(
            *arguments,
            GVariantRef::from_value(&("message1",)).expect("arguments")
        );
    }

    fixture.bus.send_test_signal("message2", "/");
    fixture.queue.run_until_idle();
    {
        let received = received.borrow();
        let (sender, path, interface, signal, arguments) = &received[1];
        assert_eq!(sender, connection_name);
        assert_eq!(path.value(), "/");
        assert_eq!(interface, TEST_INTERFACE);
        assert_eq!(signal, "Test");
        assert_eq!(
            *arguments,
            GVariantRef::from_value(&("message2",)).expect("arguments")
        );
    }

    let prop_value = "value3";
    fixture.connection.set_property_spec::<NameProperty, &str>(
        Some(SERVICE_NAME),
        object_path(OBJECT_PATH),
        &prop_value,
        Box::new(|_: Result<(), Loggable>| {}),
        CallOptions::default(),
    );
    fixture.queue.run_until_idle();
    {
        let received = received.borrow();
        let (sender, path, interface, signal, arguments) = &received[2];
        assert_eq!(sender, connection_name);
        assert_eq!(path.value(), OBJECT_PATH);
        assert_eq!(interface, PROPERTIES_INTERFACE);
        assert_eq!(signal, "PropertiesChanged");
        assert_eq!(arguments.get_type(), Type::new("(sa{sv}as)"));
        assert_eq!(
            arguments
                .get(1)
                .and_then(|changed| changed.look_up(&"Name")),
            Some(GVariantRef::from_value(&Boxed { value: prop_value }).expect("a variant"))
        );
    }
}
