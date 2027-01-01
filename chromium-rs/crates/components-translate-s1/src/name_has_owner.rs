// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/name_has_owner.h` and `.cc`.

use crate::dbus_message::{
    Bus, Message, MessageReader, MessageWriter, DBUS_INTERFACE_DBUS, DBUS_PATH_DBUS,
    DBUS_SERVICE_DBUS, TIMEOUT_USE_DEFAULT,
};

/// `dbus_utils::NameHasOwnerCallback`. `None` signals an error.
pub type NameHasOwnerCallback = Box<dyn FnOnce(Option<bool>)>;

const METHOD_NAME_HAS_OWNER: &str = "NameHasOwner";

/// `dbus_utils::NameHasOwner`: checks whether the service `name` has an owner
/// on the bus, and runs `callback` with the answer. Errors are `None`.
pub fn name_has_owner(bus: &dyn Bus, name: &str, callback: NameHasOwnerCallback) {
    let proxy = bus.get_object_proxy(DBUS_SERVICE_DBUS, DBUS_PATH_DBUS);
    let mut method_call = Message::method_call(DBUS_INTERFACE_DBUS, METHOD_NAME_HAS_OWNER);
    MessageWriter::new(&mut method_call).append_string(name);
    proxy.call_method(
        &method_call,
        TIMEOUT_USE_DEFAULT,
        Box::new(move |response| on_name_has_owner_response(callback, response)),
    );
}

/// `OnNameHasOwnerResponse`: reads the boolean of the response.
fn on_name_has_owner_response(callback: NameHasOwnerCallback, response: Option<Message>) {
    let result = response.and_then(|response| {
        let mut reader = MessageReader::new(&response);
        let mut name_has_owner = false;
        reader
            .pop_bool(&mut name_has_owner)
            .then_some(name_has_owner)
    });
    callback(result);
}
