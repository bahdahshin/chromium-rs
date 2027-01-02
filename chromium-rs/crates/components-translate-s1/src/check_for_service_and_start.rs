// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/check_for_service_and_start.h` and `.cc`.

use std::rc::Rc;

use crate::dbus_message::{
    Bus, Message, MessageReader, MessageWriter, DBUS_INTERFACE_DBUS, DBUS_PATH_DBUS,
    DBUS_SERVICE_DBUS, DBUS_START_REPLY_ALREADY_RUNNING, DBUS_START_REPLY_SUCCESS,
    TIMEOUT_USE_DEFAULT,
};
use crate::name_has_owner::name_has_owner;

/// `dbus_utils::CheckForServiceAndStartCallback`. `None` signals an error.
pub type CheckForServiceAndStartCallback = Box<dyn FnOnce(Option<bool>)>;

const METHOD_LIST_ACTIVATABLE_NAMES: &str = "ListActivatableNames";
const METHOD_START_SERVICE_BY_NAME: &str = "StartServiceByName";

/// `dbus_utils::CheckForServiceAndStart`: checks whether the service `name` has
/// an owner, and tries to start it if it is activatable. `callback` gets false
/// if the service is not activatable or failed to start, true if it is running
/// or was started, and `None` on a D-Bus error.
pub fn check_for_service_and_start(
    bus: Rc<dyn Bus>,
    name: &str,
    callback: CheckForServiceAndStartCallback,
) {
    // Check whether the service is already running.
    let name = name.to_string();
    let bus_for_response = Rc::clone(&bus);
    name_has_owner(
        &*bus,
        &name.clone(),
        Box::new(move |name_has_owner| {
            on_name_has_owner_response(bus_for_response, name, callback, name_has_owner)
        }),
    );
}

/// `OnNameHasOwnerResponse`: a running service, or an error, is the answer.
/// Otherwise the service is started if it is activatable.
fn on_name_has_owner_response(
    bus: Rc<dyn Bus>,
    name: String,
    callback: CheckForServiceAndStartCallback,
    name_has_owner: Option<bool>,
) {
    if name_has_owner.unwrap_or(true) {
        // Error communicating with the bus, or the service is already running.
        callback(name_has_owner);
        return;
    }
    // Try to auto-start the service if it is activatable.
    list_activatable_names(bus, name, callback);
}

/// `ListActivatableNames`.
fn list_activatable_names(
    bus: Rc<dyn Bus>,
    name: String,
    callback: CheckForServiceAndStartCallback,
) {
    let proxy = bus.get_object_proxy(DBUS_SERVICE_DBUS, DBUS_PATH_DBUS);
    let method_call = Message::method_call(DBUS_INTERFACE_DBUS, METHOD_LIST_ACTIVATABLE_NAMES);
    let bus_for_response = Rc::clone(&bus);
    proxy.call_method(
        &method_call,
        TIMEOUT_USE_DEFAULT,
        Box::new(move |response| {
            on_list_activatable_names_response(bus_for_response, name, callback, response)
        }),
    );
}

/// `OnListActivatableNamesResponse`: starts the service if it is listed.
fn on_list_activatable_names_response(
    bus: Rc<dyn Bus>,
    name: String,
    callback: CheckForServiceAndStartCallback,
    response: Option<Message>,
) {
    let Some(response) = response else {
        callback(None);
        return;
    };
    let mut reader = MessageReader::new(&response);
    let mut activatable_names = Vec::new();
    if !reader.pop_array_of_strings(&mut activatable_names) {
        callback(None);
        return;
    }
    if activatable_names.contains(&name) {
        start_service_by_name(bus, name, callback);
    } else {
        // The service is not activatable.
        callback(Some(false));
    }
}

/// `StartServiceByName`, with no flags.
fn start_service_by_name(
    bus: Rc<dyn Bus>,
    name: String,
    callback: CheckForServiceAndStartCallback,
) {
    let proxy = bus.get_object_proxy(DBUS_SERVICE_DBUS, DBUS_PATH_DBUS);
    let mut method_call = Message::method_call(DBUS_INTERFACE_DBUS, METHOD_START_SERVICE_BY_NAME);
    {
        let mut writer = MessageWriter::new(&mut method_call);
        writer.append_string(&name);
        // No flags.
        writer.append_uint32(0);
    }
    // The bus is kept until the response, as the C++ binds it to the callback.
    proxy.call_method_with_error_response(
        &method_call,
        TIMEOUT_USE_DEFAULT,
        Box::new(move |response, _error| {
            on_start_service_by_name_response(bus, callback, response)
        }),
    );
}

/// `OnStartServiceByNameResponse`. The error response is not read.
fn on_start_service_by_name_response(
    _bus: Rc<dyn Bus>,
    callback: CheckForServiceAndStartCallback,
    response: Option<Message>,
) {
    let Some(response) = response else {
        callback(None);
        return;
    };
    let mut reader = MessageReader::new(&response);
    let mut start_service_reply = 0;
    let started = reader.pop_uint32(&mut start_service_reply).then_some(
        start_service_reply == DBUS_START_REPLY_SUCCESS
            || start_service_reply == DBUS_START_REPLY_ALREADY_RUNNING,
    );
    callback(started);
}
