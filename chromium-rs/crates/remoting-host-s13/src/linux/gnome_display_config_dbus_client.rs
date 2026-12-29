// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gnome_display_config_dbus_client.{h,cc}`.
//!
//! The client calls `org.gnome.Mutter.DisplayConfig` on the session bus through
//! `GDBusConnectionRef`. The connection is made asynchronously. Calls made
//! before it is ready are queued and sent when it is ready.
//!
//! The C++ `GetMonitorsConfig` and the signal subscription keep a `WeakPtr` to
//! the client in their callbacks. Here the callbacks keep a `Weak` pointer to
//! the shared state of the client, and a dropped client makes them do nothing.
//! The C++ `~GnomeDisplayConfigDBusClient` cancels in-flight calls with a
//! `GCancellable`. `GDBusConnectionRef` has no cancellation, so the port
//! ignores the replies instead.
//!
//! The C++ logs messages with `HOST_LOG`, and does not log them here. The
//! text of `VariantToString` is built by [`variant_to_string`], which the tests
//! use. Nothing else reads it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use remoting_host_s4::linux::gvariant_ref::{
    GVariantRef, ObjectPath, ObjectPathCStr, TypeSignature,
};
use remoting_host_s5::linux::gnome_display_config::{GnomeDisplayConfig, LayoutMode};
use remoting_host_s9::linux::gdbus_connection_ref::{
    CallOptions, CallTarget, GBusProvider, GDBusCallFlags, GDBusConnectionRef, SignalSubscription,
};

use crate::linux::dbus_interfaces::org_gnome_mutter_display_config::{
    ApplyMonitorsConfig, GetCurrentState, MonitorsChanged,
};

/// `kDisplayConfigInterfaceName`. It is also the bus name.
const DISPLAY_CONFIG_INTERFACE_NAME: &str = "org.gnome.Mutter.DisplayConfig";
/// `kDisplayConfigObjectPath`.
const DISPLAY_CONFIG_OBJECT_PATH: &str = "/org/gnome/Mutter/DisplayConfig";
/// `G_DBUS_CALL_FLAGS_NO_AUTO_START`. The value is GIO's, and it was not
/// compared with a header in the source tree.
const NO_AUTO_START: GDBusCallFlags = GDBusCallFlags(1);

/// The `GetCurrentState` reply, as its GVariant type string.
const CURRENT_STATE_TYPE: &str = "(ua((ssss)a(siiddada{sv})a{sv})a(iiduba(ssss)a{sv})a{sv})";
/// The type of one monitor in `GetCurrentState`.
const MONITOR_TYPE: &str = "((ssss)a(siiddada{sv})a{sv})";
/// The type of one logical monitor in `GetCurrentState`.
const LOGICAL_MONITOR_TYPE: &str = "(iiduba(ssss)a{sv})";

/// `GnomeDisplayConfigDBusClient::CallbackSignature`'s callback: gets the
/// config from `GetMonitorsConfig`.
pub type Callback = Box<dyn FnOnce(GnomeDisplayConfig)>;

/// `base::RepeatingClosure`.
pub type RepeatingClosure = Rc<dyn Fn()>;

/// A subscription that was requested before the connection was ready.
struct PendingSubscription {
    callback: RepeatingClosure,
    /// Used to check that the caller still holds the subscription. If it was
    /// dropped, the pending subscription is dropped too.
    subscription: Weak<RefCell<Option<Box<SignalSubscription>>>>,
}

/// The state of the client that the callbacks share.
pub(crate) struct ClientState {
    /// The task queue of the caller (`caller_task_runner_`), set by `init`.
    task_queue: Option<TaskQueue>,
    /// The connection. It is not initialized until the bus is connected.
    dbus_connection: GDBusConnectionRef,
    /// Callbacks waiting for `GetCurrentState` (`pending_callbacks_`).
    pending_callbacks: Vec<Callback>,
    /// Subscriptions waiting for the connection (`pending_subscriptions_`).
    pending_subscriptions: VecDeque<PendingSubscription>,
}

/// `GnomeDisplayConfigDBusClient`.
pub struct GnomeDisplayConfigDBusClient {
    state: Rc<RefCell<ClientState>>,
}

/// A weak pointer to a client (`WeakPtr<GnomeDisplayConfigDBusClient>`).
#[derive(Clone)]
pub struct WeakGnomeDisplayConfigDBusClient {
    state: Weak<RefCell<ClientState>>,
}

impl WeakGnomeDisplayConfigDBusClient {
    /// Returns the client if it still exists.
    pub fn upgrade(&self) -> Option<GnomeDisplayConfigDBusClient> {
        self.state
            .upgrade()
            .map(|state| GnomeDisplayConfigDBusClient { state })
    }
}

/// `GnomeDisplayConfigDBusClient::Subscription`. Dropping it unsubscribes from
/// `MonitorsChanged`.
pub struct Subscription {
    signal_subscription: Rc<RefCell<Option<Box<SignalSubscription>>>>,
}

impl Default for GnomeDisplayConfigDBusClient {
    fn default() -> Self {
        Self::new()
    }
}

impl GnomeDisplayConfigDBusClient {
    /// The constructor. The connection is made by [`Self::init`].
    pub fn new() -> Self {
        let state = Rc::new(RefCell::new(ClientState {
            task_queue: None,
            dbus_connection: GDBusConnectionRef::default(),
            pending_callbacks: Vec::new(),
            pending_subscriptions: VecDeque::new(),
        }));
        Self { state }
    }

    /// `Init`: requests the session bus. The caller's task queue is `task_queue`,
    /// where the callbacks run. Call it on that queue's thread.
    pub fn init(&self, provider: &dyn GBusProvider, task_queue: TaskQueue) {
        self.state.borrow_mut().task_queue = Some(task_queue.clone());
        let weak = Rc::downgrade(&self.state);
        GDBusConnectionRef::create_for_session_bus(
            provider,
            task_queue,
            Box::new(move |result| {
                // On error the C++ logs "Failed to connect to the D-Bus session bus".
                if let (Ok(connection), Some(state)) = (result, weak.upgrade()) {
                    on_dbus_get(&state, connection);
                }
            }),
        );
    }

    /// `GetMonitorsConfig`: requests the latest config. `callback` gets it on
    /// success. If the call fails, `callback` is dropped without being called.
    pub fn get_monitors_config(&self, callback: Callback) {
        let initialized = self.state.borrow().dbus_connection.is_initialized();
        if !initialized {
            // When the connection is made, `on_dbus_get` sends the pending call.
            self.state.borrow_mut().pending_callbacks.push(callback);
            return;
        }
        let need_new_call = {
            let mut state = self.state.borrow_mut();
            let need_new_call = state.pending_callbacks.is_empty();
            state.pending_callbacks.push(callback);
            need_new_call
        };
        if need_new_call {
            call_dbus_get_current_state(&self.state);
        }
    }

    /// `ApplyMonitorsConfig`: asks GNOME to apply `config`. Nothing is sent if
    /// the parameters can't be built, or if the connection is not ready.
    pub fn apply_monitors_config(&self, config: &GnomeDisplayConfig) {
        let Ok(parameters) = config.build_monitors_config_parameters() else {
            return;
        };
        let connection = self.state.borrow().dbus_connection.clone();
        let Some(path) = object_path() else {
            return;
        };
        connection.call::<GVariantRef, GVariantRef>(
            CallTarget {
                bus_name: Some(DISPLAY_CONFIG_INTERFACE_NAME),
                object_path: path,
                interface_name: DISPLAY_CONFIG_INTERFACE_NAME,
                method_name: ApplyMonitorsConfig::METHOD_NAME,
            },
            &parameters,
            // The reply is ignored. A failure is logged in the C++.
            Box::new(|_result| {}),
            CallOptions {
                flags: NO_AUTO_START,
                timeout_msec: -1,
            },
        );
    }

    /// `SubscribeMonitorsChanged`: `on_changed` runs whenever the screen layout
    /// changes, until the returned subscription is dropped.
    pub fn subscribe_monitors_changed(&self, on_changed: RepeatingClosure) -> Subscription {
        let slot = Rc::new(RefCell::new(None));
        let subscription = Subscription {
            signal_subscription: Rc::clone(&slot),
        };
        let pending = PendingSubscription {
            callback: on_changed,
            subscription: Rc::downgrade(&slot),
        };
        let initialized = self.state.borrow().dbus_connection.is_initialized();
        if !initialized {
            self.state
                .borrow_mut()
                .pending_subscriptions
                .push_back(pending);
            return subscription;
        }
        let need_new_call = {
            let mut state = self.state.borrow_mut();
            let need_new_call = state.pending_subscriptions.is_empty();
            state.pending_subscriptions.push_back(pending);
            need_new_call
        };
        if need_new_call {
            subscribe_dbus_monitors_changed(&self.state);
        }
        subscription
    }

    /// `FakeDisplayConfigForTest`: handles `config` as if `GetCurrentState`
    /// had returned it. `config` must have the type of `GetCurrentState`'s reply.
    pub fn fake_display_config_for_test(&self, config: GVariantRef) {
        on_display_config_current_state(&self.state, config);
    }

    /// `GetWeakPtr`.
    pub fn get_weak_ptr(&self) -> WeakGnomeDisplayConfigDBusClient {
        WeakGnomeDisplayConfigDBusClient {
            state: Rc::downgrade(&self.state),
        }
    }

    /// The task queue of the caller, or `None` before `init`.
    pub fn task_queue(&self) -> Option<TaskQueue> {
        self.state.borrow().task_queue.clone()
    }
}

impl Subscription {
    /// True while the connection is subscribed to the signal. False before the
    /// connection is ready.
    pub fn is_subscribed(&self) -> bool {
        self.signal_subscription.borrow().is_some()
    }
}

/// The object path as a validated C string.
fn object_path() -> Option<ObjectPathCStr<'static>> {
    ObjectPathCStr::try_from(DISPLAY_CONFIG_OBJECT_PATH).ok()
}

/// `OnDBusGet`: the connection is ready. Sends the pending calls and
/// subscriptions.
fn on_dbus_get(state: &Rc<RefCell<ClientState>>, connection: GDBusConnectionRef) {
    state.borrow_mut().dbus_connection = connection;
    // The C++ logs "Got session D-Bus".
    let has_callbacks = !state.borrow().pending_callbacks.is_empty();
    if has_callbacks {
        call_dbus_get_current_state(state);
    }
    let has_subscriptions = !state.borrow().pending_subscriptions.is_empty();
    if has_subscriptions {
        subscribe_dbus_monitors_changed(state);
    }
}

/// `CallDBusGetCurrentState`: starts the `GetCurrentState` call.
fn call_dbus_get_current_state(state: &Rc<RefCell<ClientState>>) {
    let connection = state.borrow().dbus_connection.clone();
    let Some(path) = object_path() else {
        return;
    };
    let weak = Rc::downgrade(state);
    connection.call::<(), GVariantRef>(
        CallTarget {
            bus_name: Some(DISPLAY_CONFIG_INTERFACE_NAME),
            object_path: path,
            interface_name: DISPLAY_CONFIG_INTERFACE_NAME,
            method_name: GetCurrentState::METHOD_NAME,
        },
        &(),
        Box::new(move |result| {
            let Some(state) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(config) => on_display_config_current_state(&state, config),
                Err(_) => on_display_config_current_state_error(&state),
            }
        }),
        CallOptions {
            flags: NO_AUTO_START,
            timeout_msec: -1,
        },
    );
}

/// `SubscribeDBusMonitorsChanged`: subscribes all the pending subscriptions.
fn subscribe_dbus_monitors_changed(state: &Rc<RefCell<ClientState>>) {
    let connection = state.borrow().dbus_connection.clone();
    let Some(path) = object_path() else {
        return;
    };
    loop {
        let Some(pending) = state.borrow_mut().pending_subscriptions.pop_front() else {
            break;
        };
        let Some(slot) = pending.subscription.upgrade() else {
            // The caller dropped the subscription, so it is discarded.
            continue;
        };
        let callback = pending.callback;
        let subscription = connection.signal_subscribe_spec::<MonitorsChanged, GVariantRef>(
            Some(DISPLAY_CONFIG_INTERFACE_NAME),
            Some(path),
            Rc::new(move |_arguments: GVariantRef| callback()),
        );
        *slot.borrow_mut() = Some(subscription);
    }
}

/// `OnDisplayConfigCurrentState`: parses the `GetCurrentState` reply and runs
/// the pending callbacks with the config.
fn on_display_config_current_state(state: &Rc<RefCell<ClientState>>, config: GVariantRef) {
    if config.get_type().as_str() != CURRENT_STATE_TYPE {
        // The C++ logs "config has incorrect type", and drops the callbacks.
        let dropped = std::mem::take(&mut state.borrow_mut().pending_callbacks);
        drop(dropped);
        return;
    }
    let Some(display_config) = parse_current_state(&config) else {
        let dropped = std::mem::take(&mut state.borrow_mut().pending_callbacks);
        drop(dropped);
        return;
    };
    let callbacks = std::mem::take(&mut state.borrow_mut().pending_callbacks);
    for callback in callbacks {
        callback(display_config.clone());
    }
}

/// The value of a variant, as `g_variant_lookup()` gives it. A value that is
/// not a variant is returned as it is.
fn unbox_variant(value: &GVariantRef) -> GVariantRef {
    if value.get_type().as_str() == "v" {
        value.get(0).unwrap_or_else(|| value.clone())
    } else {
        value.clone()
    }
}

/// Converts a `GetCurrentState` reply to a config. The type must already be
/// checked. Returns `None` if a child can't be read.
fn parse_current_state(config: &GVariantRef) -> Option<GnomeDisplayConfig> {
    let serial = config.get(0)?.into_value::<u32>().ok()?;
    let monitors = config.get(1)?;
    let logical_monitors = config.get(2)?;
    let properties = config.get(3)?;

    let mut display_config = GnomeDisplayConfig {
        serial,
        ..GnomeDisplayConfig::default()
    };
    for monitor in monitors.children() {
        if monitor.get_type().as_str() == MONITOR_TYPE {
            display_config.add_monitor_from_variant(&monitor);
        }
    }
    for logical_monitor in logical_monitors.children() {
        if logical_monitor.get_type().as_str() == LOGICAL_MONITOR_TYPE {
            display_config.add_logical_monitor_from_variant(&logical_monitor);
        }
    }
    display_config.global_scale_required = properties
        .look_up(&"global-scale-required")
        .and_then(|value| unbox_variant(&value).into_value::<bool>().ok())
        .unwrap_or(false);
    if let Some(mode) = properties
        .look_up(&"layout-mode")
        .and_then(|value| unbox_variant(&value).into_value::<u32>().ok())
    {
        // The C++ stores the value in its `LayoutMode` as it is. This port has
        // only the two modes below, so other values keep the current mode.
        match mode {
            1 => display_config.layout_mode = LayoutMode::Logical,
            2 => display_config.layout_mode = LayoutMode::Physical,
            _ => {}
        }
    }
    Some(display_config)
}

/// `OnDisplayConfigCurrentStateError`: drops the pending callbacks, so that
/// the next `get_monitors_config` sends a new call.
fn on_display_config_current_state_error(state: &Rc<RefCell<ClientState>>) {
    let dropped = std::mem::take(&mut state.borrow_mut().pending_callbacks);
    drop(dropped);
}

/// `VariantToString`: the text of a GVariant in the GVariant text format, as
/// `g_variant_print(variant, FALSE)` gives it. Booleans, int32, doubles and
/// strings in a variant are printed without their type.
///
/// This is not a full copy of `g_variant_print`. Bytes are printed in decimal,
/// and doubles in their shortest form, with `.0` for whole numbers. Other
/// types, such as handles, are printed by their type string. The text is only
/// used for log messages and for the tests, which compare the strings that
/// the tests need.
pub fn variant_to_string(value: &GVariantRef) -> String {
    let mut out = String::new();
    print_value(value, &mut out);
    out
}

/// The GVariant text of a double: integral values keep a `.0`.
fn format_double(value: f64) -> String {
    if value.is_nan() {
        "nan".to_string()
    } else if value.is_infinite() {
        if value > 0.0 { "inf" } else { "-inf" }.to_string()
    } else if value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

/// The name of a type in the GVariant text format. Basic types have names, and
/// other type strings are their own name.
fn basic_type_name(type_string: &str) -> &str {
    match type_string {
        "b" => "boolean",
        "y" => "byte",
        "n" => "int16",
        "q" => "uint16",
        "i" => "int32",
        "u" => "uint32",
        "x" => "int64",
        "t" => "uint64",
        "d" => "double",
        "s" => "string",
        "o" => "objectpath",
        "g" => "signature",
        other => other,
    }
}

/// Appends the text of a quoted GVariant string.
fn push_quoted(text: &str, out: &mut String) {
    out.push('\'');
    for c in text.chars() {
        if c == '\'' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('\'');
}

/// Appends the text of `value`, whose type string decides the format.
fn print_value(value: &GVariantRef, out: &mut String) {
    let type_string = value.get_type().as_str().to_string();
    match type_string.as_str() {
        "b" => out.push_str(if value.into_value::<bool>().unwrap_or(false) {
            "true"
        } else {
            "false"
        }),
        "y" => out.push_str(
            &value
                .into_value::<u8>()
                .map_or("?".into(), |v| v.to_string()),
        ),
        "n" => out.push_str(
            &value
                .into_value::<i16>()
                .map_or("?".into(), |v| v.to_string()),
        ),
        "q" => out.push_str(
            &value
                .into_value::<u16>()
                .map_or("?".into(), |v| v.to_string()),
        ),
        "i" => out.push_str(
            &value
                .into_value::<i32>()
                .map_or("?".into(), |v| v.to_string()),
        ),
        "u" => out.push_str(
            &value
                .into_value::<u32>()
                .map_or("?".into(), |v| v.to_string()),
        ),
        "x" => out.push_str(
            &value
                .into_value::<i64>()
                .map_or("?".into(), |v| v.to_string()),
        ),
        "t" => out.push_str(
            &value
                .into_value::<u64>()
                .map_or("?".into(), |v| v.to_string()),
        ),
        "d" => out.push_str(&value.into_value::<f64>().map_or("?".into(), format_double)),
        "s" => push_quoted(&value.into_value::<String>().unwrap_or_default(), out),
        "o" => {
            let path = value
                .into_value::<ObjectPath>()
                .map(|p| p.value().to_string());
            push_quoted(&path.unwrap_or_default(), out);
        }
        "g" => {
            let signature = value
                .into_value::<TypeSignature>()
                .map(|t| t.value().to_string());
            push_quoted(&signature.unwrap_or_default(), out);
        }
        "v" => {
            if let Some(inner) = value.get(0) {
                let inner_type = inner.get_type().as_str().to_string();
                out.push('<');
                if !matches!(inner_type.as_str(), "b" | "i" | "d" | "s") {
                    out.push_str(basic_type_name(&inner_type));
                    out.push(' ');
                }
                print_value(&inner, out);
                out.push('>');
            }
        }
        "m" => match value.get_maybe() {
            Some(child) => {
                out.push_str("just ");
                print_value(&child, out);
            }
            None => out.push_str("nothing"),
        },
        _ if type_string.starts_with('a') => {
            let is_dict = type_string.as_bytes().get(1) == Some(&b'{');
            let (open, close) = if is_dict { ('{', '}') } else { ('[', ']') };
            out.push(open);
            for (index, child) in value.children().iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                print_value(child, out);
            }
            out.push(close);
        }
        _ if type_string.starts_with('{') => {
            if let (Some(key), Some(child)) = (value.get(0), value.get(1)) {
                print_value(&key, out);
                out.push_str(": ");
                print_value(&child, out);
            }
        }
        _ if type_string.starts_with('(') => {
            let children = value.children();
            out.push('(');
            for (index, child) in children.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                print_value(child, out);
            }
            if children.len() == 1 {
                out.push(',');
            }
            out.push(')');
        }
        _ => out.push_str(&type_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use remoting_host_s3::linux::gvariant_type::Type;
    use remoting_host_s5::linux::gnome_display_config::{MonitorInfo, MonitorMode};

    fn s(text: &str) -> GVariantRef {
        GVariantRef::from_value(&text.to_string()).expect("s")
    }

    fn u(value: u32) -> GVariantRef {
        GVariantRef::from_value(&value).expect("u")
    }

    fn i(value: i32) -> GVariantRef {
        GVariantRef::from_value(&value).expect("i")
    }

    fn d(value: f64) -> GVariantRef {
        GVariantRef::from_value(&value).expect("d")
    }

    fn b(value: bool) -> GVariantRef {
        GVariantRef::from_value(&value).expect("b")
    }

    fn t(children: Vec<GVariantRef>) -> GVariantRef {
        GVariantRef::new_tuple(children)
    }

    fn arr(element_type: &str, children: Vec<GVariantRef>) -> GVariantRef {
        GVariantRef::new_array(&Type::new(element_type), children).expect("array")
    }

    /// An `a{sv}` with the given entries.
    fn vdict(entries: Vec<(&str, GVariantRef)>) -> GVariantRef {
        let children = entries
            .into_iter()
            .map(|(key, value)| {
                GVariantRef::new_dict_entry(s(key), GVariantRef::new_variant(value)).expect("entry")
            })
            .collect();
        arr("{sv}", children)
    }

    fn identity(name: &str) -> GVariantRef {
        t(vec![s(name), s("unknown"), s("unknown"), s("unknown")])
    }

    /// A mode `(siiddada{sv})`, with `is-current` set for the current one.
    fn mode(name: &str, width: i32, height: i32, scales: &[f64], current: bool) -> GVariantRef {
        let properties = if current {
            vec![("is-current", b(true))]
        } else {
            vec![]
        };
        t(vec![
            s(name),
            i(width),
            i(height),
            d(60.0),
            d(1.0),
            GVariantRef::from_value(&scales.to_vec()).expect("ad"),
            vdict(properties),
        ])
    }

    /// A monitor `((ssss)a(siiddada{sv})a{sv})`.
    fn monitor(name: &str, modes: Vec<GVariantRef>) -> GVariantRef {
        t(vec![
            identity(name),
            arr("(siiddada{sv})", modes),
            vdict(vec![]),
        ])
    }

    /// A logical monitor `(iiduba(ssss)a{sv})`.
    fn logical_monitor(x: i32, y: i32, primary: bool, name: &str) -> GVariantRef {
        t(vec![
            i(x),
            i(y),
            d(1.0),
            u(0),
            b(primary),
            arr("(ssss)", vec![identity(name)]),
            vdict(vec![]),
        ])
    }

    /// The `GetCurrentState` reply `(u a(...) a(...) a{sv})`.
    fn current_state(
        serial: u32,
        monitors: Vec<GVariantRef>,
        logical_monitors: Vec<GVariantRef>,
        properties: Vec<(&str, GVariantRef)>,
    ) -> GVariantRef {
        t(vec![
            u(serial),
            arr("((ssss)a(siiddada{sv})a{sv})", monitors),
            arr("(iiduba(ssss)a{sv})", logical_monitors),
            vdict(properties),
        ])
    }

    /// The reply of `kSingleDisplayConfig`.
    fn single_display_config() -> GVariantRef {
        current_state(
            123,
            vec![monitor(
                "DUMMY0",
                vec![
                    mode("1024x768@60", 1024, 768, &[1.0], true),
                    mode("800x600@60", 800, 600, &[1.0], false),
                ],
            )],
            vec![logical_monitor(0, 0, true, "DUMMY0")],
            vec![("global-scale-required", b(true)), ("layout-mode", u(2))],
        )
    }

    /// The reply of `kDualDisplayConfig`.
    fn dual_display_config() -> GVariantRef {
        current_state(
            124,
            vec![
                monitor(
                    "DUMMY0",
                    vec![
                        mode("800x600@60", 800, 600, &[1.0], false),
                        mode("1600x1200@60", 1600, 1200, &[1.0, 2.0], true),
                    ],
                ),
                monitor(
                    "DUMMY1",
                    vec![
                        mode("800x600@60", 800, 600, &[1.0], true),
                        mode("1600x1200@60", 1600, 1200, &[1.0, 2.0], false),
                    ],
                ),
            ],
            vec![
                logical_monitor(0, 0, true, "DUMMY0"),
                logical_monitor(1600, 500, false, "DUMMY1"),
            ],
            vec![("global-scale-required", b(true)), ("layout-mode", u(2))],
        )
    }

    /// Calls `GetMonitorsConfig` and fakes the reply, and returns the config
    /// that the callback got.
    fn config_from_reply(reply: GVariantRef) -> GnomeDisplayConfig {
        let client = GnomeDisplayConfigDBusClient::new();
        let received = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&received);
        client.get_monitors_config(Box::new(move |config| {
            *sink.borrow_mut() = Some(config);
        }));
        client.fake_display_config_for_test(reply);
        let config = received.borrow_mut().take();
        config.expect("the callback ran with the config")
    }

    #[test]
    fn current_state_type_is_the_joined_string() {
        assert_eq!(
            CURRENT_STATE_TYPE,
            "(ua((ssss)a(siiddada{sv})a{sv})a(iiduba(ssss)a{sv})a{sv})"
        );
        assert_eq!(MONITOR_TYPE, "((ssss)a(siiddada{sv})a{sv})");
        assert_eq!(LOGICAL_MONITOR_TYPE, "(iiduba(ssss)a{sv})");
    }

    #[test]
    fn object_path_is_valid() {
        assert!(object_path().is_some());
    }

    #[test]
    fn new_client_has_no_connection() {
        let client = GnomeDisplayConfigDBusClient::new();
        assert!(client.task_queue().is_none());
        assert!(!client.state.borrow().dbus_connection.is_initialized());
        let weak = client.get_weak_ptr();
        assert!(weak.upgrade().is_some());
        drop(client);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn subscription_is_not_subscribed_before_the_connection() {
        let client = GnomeDisplayConfigDBusClient::new();
        let subscription = client.subscribe_monitors_changed(Rc::new(|| {}));
        assert!(!subscription.is_subscribed());
    }

    #[test]
    fn wrong_type_drops_pending_callbacks_without_running_them() {
        let client = GnomeDisplayConfigDBusClient::new();
        let ran = Rc::new(RefCell::new(false));
        let flag = Rc::clone(&ran);
        client.get_monitors_config(Box::new(move |_| {
            *flag.borrow_mut() = true;
        }));
        client.fake_display_config_for_test(u(0));
        assert!(client.state.borrow().pending_callbacks.is_empty());
        assert!(!*ran.borrow());
    }

    /// `GetMonitorsConfigReturnsCorrectInfo`.
    #[test]
    fn get_monitors_config_returns_correct_info() {
        let config = config_from_reply(single_display_config());
        assert_eq!(config.serial, 123);
        assert!(config.global_scale_required);
        assert_eq!(config.layout_mode, LayoutMode::Physical);
        assert_eq!(config.monitors.len(), 1);
        let monitor = &config.monitors["DUMMY0"];
        assert_eq!(monitor.x, 0);
        assert_eq!(monitor.y, 0);
        assert_eq!(monitor.scale, 1.0);
        assert!(monitor.is_primary);
        assert_eq!(monitor.modes.len(), 2);
        let mode1 = &monitor.modes[0];
        assert_eq!(mode1.name, "1024x768@60");
        assert_eq!(mode1.width, 1024);
        assert_eq!(mode1.height, 768);
        assert!(mode1.is_current);
        assert_eq!(mode1.supported_scales, vec![1.0]);
        let mode2 = &monitor.modes[1];
        assert_eq!(mode2.name, "800x600@60");
        assert_eq!(mode2.width, 800);
        assert_eq!(mode2.height, 600);
        assert!(!mode2.is_current);
        assert_eq!(mode2.supported_scales, vec![1.0]);
    }

    /// `CorrectInfoForSecondMonitor`.
    #[test]
    fn correct_info_for_second_monitor() {
        let config = config_from_reply(dual_display_config());
        assert_eq!(config.serial, 124);
        assert_eq!(config.monitors.len(), 2);
        let monitor = &config.monitors["DUMMY1"];
        assert_eq!(monitor.x, 1600);
        assert_eq!(monitor.y, 500);
        assert_eq!(monitor.scale, 1.0);
        assert!(!monitor.is_primary);
        assert_eq!(monitor.modes.len(), 2);
        let mode1 = &monitor.modes[0];
        assert_eq!(mode1.name, "800x600@60");
        assert_eq!(mode1.width, 800);
        assert_eq!(mode1.height, 600);
        assert!(mode1.is_current);
        assert_eq!(mode1.supported_scales, vec![1.0]);
        let mode2 = &monitor.modes[1];
        assert_eq!(mode2.name, "1600x1200@60");
        assert_eq!(mode2.width, 1600);
        assert_eq!(mode2.height, 1200);
        assert!(!mode2.is_current);
        assert_eq!(mode2.supported_scales, vec![1.0, 2.0]);
    }

    /// `CorrectConfigBuiltForGnome`.
    #[test]
    fn correct_config_built_for_gnome() {
        let mode = MonitorMode {
            name: "800x600".to_string(),
            width: 800,
            height: 600,
            is_current: true,
            ..MonitorMode::default()
        };
        let dummy0 = MonitorInfo {
            x: 10,
            y: 20,
            scale: 1.0,
            is_primary: true,
            modes: vec![mode],
        };
        let config = GnomeDisplayConfig {
            serial: 123,
            layout_mode: LayoutMode::Physical,
            monitors: BTreeMap::from([("DUMMY0".to_string(), dummy0)]),
            ..GnomeDisplayConfig::default()
        };
        let expected_format = "(123, 2, [(10, 20, 1.0, 0, true, [('DUMMY0', '800x600', {})])], \
            {'layout-mode': <uint32 2>})";
        let parameters = config
            .build_monitors_config_parameters()
            .expect("parameters");
        assert_eq!(variant_to_string(&parameters), expected_format);
    }

    #[test]
    fn variant_to_string_prints_default_and_other_types() {
        assert_eq!(variant_to_string(&u(7)), "7");
        assert_eq!(variant_to_string(&d(2.0)), "2.0");
        assert_eq!(variant_to_string(&d(0.5)), "0.5");
        assert_eq!(variant_to_string(&s("it's")), "'it\\'s'");
        assert_eq!(variant_to_string(&t(vec![u(1)])), "(1,)");
        assert_eq!(variant_to_string(&vdict(vec![])), "{}");
        assert_eq!(
            variant_to_string(&vdict(vec![("a", b(false))])),
            "{'a': <false>}"
        );
        assert_eq!(variant_to_string(&arr("ai", vec![])), "[]");
    }
}
