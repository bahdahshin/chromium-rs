// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/properties/dbus_properties.h` and `.cc`.
//!
//! [`DbusProperties`] serves the `org.freedesktop.DBus.Properties` interface
//! of one exported object: `GetAll`, `Get` and `Set`, and it emits the
//! `PropertiesChanged` signal when a property changes.
//!
//! The method handlers and the on-exported callback hold a [`Weak`] pointer to
//! the shared state, as the C++ code binds a `WeakPtr`. When the
//! [`DbusProperties`] is dropped, the handlers are cancelled and do nothing.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use dbus_s1::exported_object::{
    ExportBus, ExportedObject, MethodCallCallback, OnExportedCallback, ResponseSender,
};
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{ErrorResponse, MessageReader, MessageWriter, MethodCall, Response, Signal};

use crate::success_barrier_callback::success_barrier_callback;
use crate::types::DBusType;
use crate::variant::Variant;

/// `DBUS_INTERFACE_PROPERTIES` from `dbus/dbus-shared.h`.
pub const DBUS_INTERFACE_PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// `DBUS_ERROR_INVALID_ARGS` from `dbus/dbus-protocol.h`.
const DBUS_ERROR_INVALID_ARGS: &str = "org.freedesktop.DBus.Error.InvalidArgs";
/// `DBUS_ERROR_UNKNOWN_INTERFACE` from `dbus/dbus-protocol.h`.
const DBUS_ERROR_UNKNOWN_INTERFACE: &str = "org.freedesktop.DBus.Error.UnknownInterface";
/// `DBUS_ERROR_UNKNOWN_PROPERTY` from `dbus/dbus-protocol.h`.
const DBUS_ERROR_UNKNOWN_PROPERTY: &str = "org.freedesktop.DBus.Error.UnknownProperty";

/// The method names of the properties interface.
const METHOD_PROPERTIES_GET_ALL: &str = "GetAll";
const METHOD_PROPERTIES_GET: &str = "Get";
const METHOD_PROPERTIES_SET: &str = "Set";

/// The signal name of the properties interface.
const SIGNAL_PROPERTIES_CHANGED: &str = "PropertiesChanged";

/// The state that the handlers of one [`DbusProperties`] share.
struct State<L: LibDbus + 'static, B: ExportBus<L> + 'static> {
    initialized: bool,
    exported_object: Rc<ExportedObject<L, B>>,
    barrier: Rc<dyn Fn(bool)>,
    /// From interface name to a map from property name to property value.
    properties: BTreeMap<String, BTreeMap<String, Variant>>,
}

type Handler<L, B> = fn(&RefCell<State<L, B>>, &MethodCall<L>, ResponseSender<L>);

/// Serves the properties of one exported object.
///
/// `dbus_properties.h` `DbusProperties` in C++. The exported object is shared
/// through an `Rc`, and the C++ raw pointer to it becomes an owned handle.
pub struct DbusProperties<L: LibDbus + 'static, B: ExportBus<L> + 'static> {
    state: Rc<RefCell<State<L, B>>>,
}

impl<L: LibDbus + 'static, B: ExportBus<L> + 'static> DbusProperties<L, B> {
    /// Registers method handlers for the properties interface. The handlers
    /// are not removed until the bus is shut down.
    ///
    /// `callback` runs with true once all three methods are exported, or with
    /// false at the first method that fails to export.
    pub fn new(
        exported_object: Rc<ExportedObject<L, B>>,
        callback: impl FnOnce(bool) + 'static,
    ) -> Self {
        let methods: [(&str, Handler<L, B>); 3] = [
            (METHOD_PROPERTIES_GET_ALL, on_get_all_properties::<L, B>),
            (METHOD_PROPERTIES_GET, on_get_property::<L, B>),
            (METHOD_PROPERTIES_SET, on_set_property::<L, B>),
        ];
        let state = Rc::new(RefCell::new(State {
            initialized: false,
            exported_object: Rc::clone(&exported_object),
            barrier: Rc::new(success_barrier_callback(methods.len(), callback)),
            properties: BTreeMap::new(),
        }));
        for (name, handler) in methods {
            let weak_for_run = Rc::downgrade(&state);
            let weak_for_cancel = Rc::downgrade(&state);
            let run = MethodCallCallback::with_cancellation(
                move |method_call: &MethodCall<L>, response_sender: ResponseSender<L>| {
                    if let Some(state) = weak_for_run.upgrade() {
                        handler(&state, method_call, response_sender);
                    }
                },
                move || weak_for_cancel.strong_count() == 0,
            );
            let on_exported = on_exported_callback(Rc::downgrade(&state));
            exported_object.export_method(DBUS_INTERFACE_PROPERTIES, name, run, on_exported);
        }
        Self { state }
    }

    /// Registers an interface whose properties can then be set. `DCHECK`s that
    /// the interface is new.
    pub fn register_interface(&self, interface: &str) {
        let mut state = self.state.borrow_mut();
        let inserted = !state.properties.contains_key(interface);
        debug_assert!(inserted, "interface {interface} is already registered");
        state.properties.entry(interface.to_string()).or_default();
    }

    /// Sets a property, and emits `PropertiesChanged` if `emit_signal` is true
    /// and the value changed (or the property is new).
    ///
    /// `DCHECK`s that the interface is registered. In a release build, nothing
    /// is set when it is not.
    pub fn set_property<T: DBusType>(
        &self,
        interface: &str,
        name: &str,
        value: T,
        emit_signal: bool,
    ) {
        let value_changed = {
            let mut state = self.state.borrow_mut();
            debug_assert!(
                state.properties.contains_key(interface),
                "interface {interface} is not registered"
            );
            let Some(properties) = state.properties.get_mut(interface) else {
                return;
            };
            let new_value = Variant::wrap(value);
            let value_changed = properties.get(name).is_none_or(|old| *old != new_value);
            properties.insert(name.to_string(), new_value);
            value_changed
        };
        if emit_signal && value_changed {
            property_updated(&self.state, interface, name, false);
        }
    }

    /// Deletes the property if it exists. Returns the deleted property value,
    /// or `None` if the property did not exist.
    pub fn delete_property(
        &self,
        interface: &str,
        property_name: &str,
        emit_signal: bool,
    ) -> Option<Variant> {
        let value = {
            let mut state = self.state.borrow_mut();
            let properties = state.properties.get_mut(interface)?;
            properties.remove(property_name)?
        };
        if emit_signal {
            property_updated(&self.state, interface, property_name, true);
        }
        Some(value)
    }
}

/// Makes the callback that the export of one method reports to. It runs
/// `barrier` with the result, once the handlers of this object are in place.
fn on_exported_callback<L: LibDbus + 'static, B: ExportBus<L> + 'static>(
    weak: Weak<RefCell<State<L, B>>>,
) -> OnExportedCallback {
    Box::new(
        move |_interface_name: &str, _method_name: &str, success: bool| {
            if let Some(state) = weak.upgrade() {
                // The borrow ends before the barrier runs, because the done
                // callback may call back into this object.
                let barrier = {
                    let mut state = state.borrow_mut();
                    state.initialized = success;
                    Rc::clone(&state.barrier)
                };
                barrier(success);
            }
        },
    )
}

/// Sends `PropertiesChanged` for one property of `interface`. Nothing is sent
/// before the object is initialized.
fn property_updated<L: LibDbus + 'static, B: ExportBus<L> + 'static>(
    state: &RefCell<State<L, B>>,
    interface: &str,
    property_name: &str,
    deleted: bool,
) {
    // org.freedesktop.DBus.Properties.PropertiesChanged(
    //     DICT<STRING,VARIANT> changed_properties,
    //     ARRAY<STRING> invalidated_properties);
    let exported_object = {
        let mut state = state.borrow_mut();
        if !state.initialized {
            return;
        }
        if !deleted {
            // `properties_[interface][property_name]` inserts the entry if
            // it is missing, as the C++ operator[] does.
            state
                .properties
                .entry(interface.to_string())
                .or_default()
                .entry(property_name.to_string())
                .or_default();
        }
        Rc::clone(&state.exported_object)
    };
    let mut signal = Signal::new(DBUS_INTERFACE_PROPERTIES, SIGNAL_PROPERTIES_CHANGED);
    {
        let mut writer = MessageWriter::new(Some(&mut *signal));
        writer.append_string(interface);

        // Changed properties.
        let mut array_writer = MessageWriter::new(None);
        writer.open_array("{sv}", &mut array_writer);
        if !deleted {
            let mut dict_entry_writer = MessageWriter::new(None);
            array_writer.open_dict_entry(&mut dict_entry_writer);
            dict_entry_writer.append_string(property_name);
            let state = state.borrow();
            if let Some(value) = state
                .properties
                .get(interface)
                .and_then(|properties| properties.get(property_name))
            {
                value.write(&mut dict_entry_writer);
            }
            array_writer.close_container(&mut dict_entry_writer);
        }
        writer.close_container(&mut array_writer);

        // Invalidated properties.
        if deleted {
            writer.append_array_of_strings(&[property_name.to_string()]);
        } else {
            writer.append_array_of_strings(&[]);
        }
    }
    exported_object.send_signal(&mut signal);
}

/// Answers `GetAll`: every property of the interface, or an empty dictionary
/// for the properties interface itself. An unknown interface gets a null
/// response.
fn on_get_all_properties<L: LibDbus + 'static, B: ExportBus<L> + 'static>(
    state: &RefCell<State<L, B>>,
    method_call: &MethodCall<L>,
    response_sender: ResponseSender<L>,
) {
    // org.freedesktop.DBus.Properties.GetAll(in STRING interface_name,
    //                                        out DICT<STRING,VARIANT> props);
    let mut reader = MessageReader::new(Some(&**method_call));
    let mut interface = String::new();
    if !reader.pop_string(&mut interface) {
        response_sender(None);
        return;
    }
    let mut response = Response::from_method_call(method_call);
    let found = {
        let state = state.borrow();
        let mut writer = MessageWriter::new(Some(&mut **response));
        if let Some(properties) = state.properties.get(&interface) {
            let mut array_writer = MessageWriter::new(None);
            writer.open_array("{sv}", &mut array_writer);
            for (name, value) in properties {
                let mut dict_entry_writer = MessageWriter::new(None);
                array_writer.open_dict_entry(&mut dict_entry_writer);
                dict_entry_writer.append_string(name);
                value.write(&mut dict_entry_writer);
                array_writer.close_container(&mut dict_entry_writer);
            }
            writer.close_container(&mut array_writer);
            true
        } else if interface == DBUS_INTERFACE_PROPERTIES {
            // There are no properties to give for this interface.
            let mut array_writer = MessageWriter::new(None);
            writer.open_array("{sv}", &mut array_writer);
            writer.close_container(&mut array_writer);
            true
        } else {
            // The given interface is not supported, so return a null response.
            false
        }
    };
    response_sender(if found { Some(response) } else { None });
}

/// Answers `Get`: the value of one property.
fn on_get_property<L: LibDbus + 'static, B: ExportBus<L> + 'static>(
    state: &RefCell<State<L, B>>,
    method_call: &MethodCall<L>,
    response_sender: ResponseSender<L>,
) {
    // org.freedesktop.DBus.Properties.Get(in STRING interface_name,
    //                                     in STRING property_name,
    //                                     out VARIANT value);
    let mut reader = MessageReader::new(Some(&**method_call));
    let mut interface = String::new();
    let mut property_name = String::new();
    if !reader.pop_string(&mut interface) || !reader.pop_string(&mut property_name) {
        response_sender(Some(
            ErrorResponse::from_method_call(
                method_call,
                DBUS_ERROR_INVALID_ARGS,
                "Expected interface and property names",
            )
            .into_response(),
        ));
        return;
    }
    // The borrow of the state ends before the response runs.
    let outcome: Result<Box<Response<L>>, (&str, String)> = {
        let state = state.borrow();
        match state.properties.get(&interface) {
            None => Err((
                DBUS_ERROR_UNKNOWN_INTERFACE,
                format!("No such interface: {interface}"),
            )),
            Some(properties) => match properties.get(&property_name) {
                None => Err((
                    DBUS_ERROR_UNKNOWN_PROPERTY,
                    format!("No such property: {property_name}"),
                )),
                Some(value) => {
                    let mut response = Response::from_method_call(method_call);
                    let mut writer = MessageWriter::new(Some(&mut **response));
                    value.write(&mut writer);
                    Ok(response)
                }
            },
        }
    };
    match outcome {
        Ok(response) => response_sender(Some(response)),
        Err((error_name, message)) => response_sender(Some(
            ErrorResponse::from_method_call(method_call, error_name, &message).into_response(),
        )),
    }
}

/// Answers `Set`. The C++ code does not implement it yet, and its
/// `NOTIMPLEMENTED()` only logs. The reply is an empty response.
fn on_set_property<L: LibDbus + 'static, B: ExportBus<L> + 'static>(
    _state: &RefCell<State<L, B>>,
    method_call: &MethodCall<L>,
    response_sender: ResponseSender<L>,
) {
    response_sender(Some(Response::from_method_call(method_call)));
}
