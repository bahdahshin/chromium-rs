// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/shill/shill_client_helper.h` and `.cc`.
//!
//! The helper is generic over the D-Bus transport `T` of `dbus_s2`. The C++
//! `dbus::ObjectProxy*` is an `Rc<ObjectProxy<T>>`. The `WeakPtr` of the C++ is
//! a `Weak` of the helper's shared state, and the `RefHolder` keeps a
//! reference count that calls `Release` when the last callback is gone.
//!
//! Differences from the C++:
//!
//! - The shill names that the C++ takes from `service_constants.h`
//!   (`shill::kMonitorPropertyChanged`, `shill::kCellularApnProperty` and
//!   `shill::kCellularCustomApnListProperty`) are not in the source tree. They
//!   are given as [`ShillNames`] to [`ShillClientHelper::new`] and to the two
//!   static `append` functions.
//! - Observers are shared pointers (`Rc`), and they are compared by identity.
//!   The C++ keeps raw pointers, which the caller owns.
//! - `RefHolder` releases on the thread that drops it. The port runs on one
//!   thread, which is the origin task runner of the C++ holder.
//! - The observers are called from a copy of the observer list. An observer
//!   that is removed during the calls for a signal is not called again for it.
//!   An observer that is added during those calls is not called for that signal.
//! - The `NET_LOG` messages are written with `network_log!`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::shill_property_changed_observer::ShillPropertyChangedObserver;
use chromeos_dbus_s1::dbus_callback::{
    DBusMethodCallback, ObjectPathCallback, VoidDBusMethodCallback,
};
use chromium_base::value::{Dict, List, Value};
use components_lens_s1::network_log;
use dbus_s1::message::{ErrorResponse, MessageReader, MessageWriter, MethodCall, Response, Signal};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use net_base_s6::values_util::{append_basic_type_value_data_as_variant, pop_data_as_value};

/// The names of the shill D-Bus signal and properties that the helper uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShillNames {
    /// `shill::kMonitorPropertyChanged`: the name of the signal.
    pub monitor_property_changed: &'static str,
    /// `shill::kCellularApnProperty`: the property whose dictionary is sent as
    /// string values.
    pub cellular_apn_property: &'static str,
    /// `shill::kCellularCustomApnListProperty`: the property whose list is
    /// always sent as a list of dictionaries.
    pub cellular_custom_apn_list_property: &'static str,
}

/// The callback of the PropertyChanged signal, as [`ObjectProxy::connect_to_signal`] takes it.
type SignalCallback<T> = Rc<dyn Fn(&Signal<T>)>;

/// `ShillClientHelper::ListValueCallback`.
pub type ListValueCallback = Box<dyn FnOnce(&List)>;
/// `ShillClientHelper::ErrorCallback`: the error name and the error message.
pub type ErrorCallback = Box<dyn FnOnce(&str, &str)>;
/// `ShillClientHelper::StringCallback`.
pub type StringCallback = Box<dyn FnOnce(&str)>;
/// `ShillClientHelper::BooleanCallback`.
pub type BooleanCallback = Box<dyn FnOnce(bool)>;
/// `ShillClientHelper::BytesCallback`.
pub type BytesCallback = Box<dyn FnOnce(&[u8])>;
/// `ShillClientHelper::ReleasedCallback`: receives the helper that is released.
pub type ReleasedCallback<T> = Box<dyn FnOnce(ShillClientHelper<T>)>;

/// `kInvalidResponseErrorName`.
const INVALID_RESPONSE_ERROR_NAME: &str = "";
/// `kInvalidResponseErrorMessage`.
const INVALID_RESPONSE_ERROR_MESSAGE: &str = "Invalid response.";

/// `DictionaryType` of the anonymous namespace.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DictionaryType {
    Variant,
    String,
}

/// `ShillClientHelper`: calls shill methods, and forwards its signal to the
/// observers.
pub struct ShillClientHelper<T: Transport> {
    inner: Rc<Inner<T>>,
}

struct Inner<T: Transport> {
    /// `proxy_`.
    proxy: Rc<ObjectProxy<T>>,
    names: ShillNames,
    state: RefCell<State<T>>,
}

struct State<T: Transport> {
    /// Called when the reference count drops to zero.
    released_callback: Option<ReleasedCallback<T>>,
    /// The observers and the method calls in progress.
    active_refs: i32,
    observer_list: Vec<Rc<dyn ShillPropertyChangedObserver>>,
    interfaces_to_be_monitored: Vec<String>,
}

impl<T: Transport> Drop for Inner<T> {
    fn drop(&mut self) {
        if !self.state.get_mut().observer_list.is_empty() {
            network_log!(Error, "ShillClientHelper destroyed with active observers");
        }
    }
}

/// `ShillClientHelper::RefHolder`. Holds a reference of the helper while it
/// exists. The reference is released when the holder is dropped.
pub struct RefHolder<T: Transport> {
    helper: Weak<Inner<T>>,
}

impl<T: Transport> RefHolder<T> {
    /// Takes a reference of `helper`. If the helper is already gone, the holder
    /// takes none.
    fn new(helper: Weak<Inner<T>>) -> Self {
        if let Some(inner) = helper.upgrade() {
            ShillClientHelper { inner }.add_ref();
        }
        RefHolder { helper }
    }
}

impl<T: Transport> Drop for RefHolder<T> {
    fn drop(&mut self) {
        if let Some(inner) = self.helper.upgrade() {
            ShillClientHelper { inner }.release();
        }
    }
}

/// `OnError`: passes the error name and message of the error response to the
/// error callback. Without a response, both are empty.
fn on_error<T: Transport>(error_callback: ErrorCallback, response: Option<&ErrorResponse<T>>) {
    let mut error_name = String::new();
    let mut error_message = String::new();
    if let Some(response) = response {
        let mut reader = MessageReader::new(Some(&**response));
        error_name = response.get_error_name();
        reader.pop_string(&mut error_message);
    }
    error_callback(&error_name, &error_message);
}

/// `OnBooleanMethodWithErrorResponse`.
fn on_boolean_method_with_error_response<T: Transport>(
    callback: BooleanCallback,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        on_error(error_callback, error_response);
        return;
    };
    let mut reader = MessageReader::new(Some(&**response));
    let mut result = false;
    if !reader.pop_bool(&mut result) {
        error_callback(INVALID_RESPONSE_ERROR_NAME, INVALID_RESPONSE_ERROR_MESSAGE);
        return;
    }
    callback(result);
}

/// `OnStringMethodWithErrorResponse`.
fn on_string_method_with_error_response<T: Transport>(
    callback: StringCallback,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        on_error(error_callback, error_response);
        return;
    };
    let mut reader = MessageReader::new(Some(&**response));
    let mut result = String::new();
    if !reader.pop_string(&mut result) {
        error_callback(INVALID_RESPONSE_ERROR_NAME, INVALID_RESPONSE_ERROR_MESSAGE);
        return;
    }
    callback(&result);
}

/// `OnVoidMethod`: the callback gets whether there was a response.
fn on_void_method<T: Transport>(callback: VoidDBusMethodCallback, response: Option<&Response<T>>) {
    callback(response.is_some());
}

/// `OnObjectPathMethodWithoutStatus`.
fn on_object_path_method_without_status<T: Transport>(
    callback: ObjectPathCallback,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        on_error(error_callback, error_response);
        return;
    };
    let mut reader = MessageReader::new(Some(&**response));
    let mut result = ObjectPath::new("");
    if !reader.pop_object_path(&mut result) {
        error_callback(INVALID_RESPONSE_ERROR_NAME, INVALID_RESPONSE_ERROR_MESSAGE);
        return;
    }
    callback(&result);
}

/// The error message of a failed call, from the error response's string
/// argument. Logs the failure as the C++ does.
fn log_failed_call<T: Transport>(error_response: Option<&ErrorResponse<T>>) {
    if let Some(error_response) = error_response {
        let mut reader = MessageReader::new(Some(&**error_response));
        let mut error_message = String::new();
        reader.pop_string(&mut error_message);
        network_log!(
            Error,
            "DBus call failed. Error: {} Message: {}",
            error_response.get_error_name(),
            error_message
        );
    } else {
        network_log!(Error, "DBus call failed with no error.");
    }
}

/// `OnValueMethod`.
fn on_value_method<T: Transport>(
    callback: DBusMethodCallback<Value>,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        log_failed_call(error_response);
        callback(None);
        return;
    };
    let mut reader = MessageReader::new(Some(&**response));
    let value = pop_data_as_value(&mut reader);
    if matches!(value, Value::Null) {
        callback(None);
        return;
    }
    callback(Some(value));
}

/// `OnDictValueMethod`.
fn on_dict_value_method<T: Transport>(
    callback: DBusMethodCallback<Dict>,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        log_failed_call(error_response);
        callback(None);
        return;
    };
    let mut reader = MessageReader::new(Some(&**response));
    match pop_data_as_value(&mut reader) {
        Value::Dict(dict) => callback(Some(dict)),
        _ => callback(None),
    }
}

/// `OnVoidMethodWithErrorResponse`.
fn on_void_method_with_error_response<T: Transport>(
    callback: Box<dyn FnOnce()>,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    if response.is_some() {
        callback();
    } else {
        on_error(error_callback, error_response);
    }
}

/// `OnDictValueMethodWithErrorResponse`.
fn on_dict_value_method_with_error_response<T: Transport>(
    callback: Box<dyn FnOnce(Dict)>,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        on_error(error_callback, error_response);
        return;
    };
    let mut reader = MessageReader::new(Some(&**response));
    match pop_data_as_value(&mut reader) {
        Value::Dict(dict) => callback(dict),
        _ => error_callback(INVALID_RESPONSE_ERROR_NAME, INVALID_RESPONSE_ERROR_MESSAGE),
    }
}

/// `OnListValueMethodWithErrorResponse`.
fn on_list_value_method_with_error_response<T: Transport>(
    callback: ListValueCallback,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        on_error(error_callback, error_response);
        return;
    };
    let mut reader = MessageReader::new(Some(&**response));
    match pop_data_as_value(&mut reader) {
        Value::List(list) => callback(&list),
        _ => error_callback(INVALID_RESPONSE_ERROR_NAME, INVALID_RESPONSE_ERROR_MESSAGE),
    }
}

/// `OnBytesMethodWithErrorResponse`.
fn on_bytes_method_with_error_response<T: Transport>(
    callback: BytesCallback,
    error_callback: ErrorCallback,
    response: Option<&Response<T>>,
    error_response: Option<&ErrorResponse<T>>,
) {
    let Some(response) = response else {
        on_error(error_callback, error_response);
        return;
    };
    let mut reader = MessageReader::new(Some(&**response));
    let mut bytes = Vec::new();
    if !reader.pop_array_of_bytes(&mut bytes) {
        error_callback(INVALID_RESPONSE_ERROR_NAME, INVALID_RESPONSE_ERROR_MESSAGE);
        return;
    }
    callback(&bytes);
}

impl<T: Transport> ShillClientHelper<T> {
    /// `ShillClientHelper(dbus::ObjectProxy* proxy)`.
    pub fn new(proxy: Rc<ObjectProxy<T>>, names: ShillNames) -> Self {
        ShillClientHelper {
            inner: Rc::new(Inner {
                proxy,
                names,
                state: RefCell::new(State {
                    released_callback: None,
                    active_refs: 0,
                    observer_list: Vec::new(),
                    interfaces_to_be_monitored: Vec::new(),
                }),
            }),
        }
    }

    /// `object_proxy()`.
    pub fn object_proxy(&self) -> &Rc<ObjectProxy<T>> {
        &self.inner.proxy
    }

    fn downgrade(&self) -> Weak<Inner<T>> {
        Rc::downgrade(&self.inner)
    }

    /// `SetReleasedCallback`. Optional, and called at most once.
    pub fn set_released_callback(&self, callback: ReleasedCallback<T>) {
        let mut state = self.inner.state.borrow_mut();
        assert!(
            state.released_callback.is_none(),
            "released callback is already set"
        );
        state.released_callback = Some(callback);
    }

    /// `AddPropertyChangedObserver`. Starts the monitoring of the interfaces
    /// that were queued by [`Self::monitor_property_changed`].
    pub fn add_property_changed_observer(&self, observer: Rc<dyn ShillPropertyChangedObserver>) {
        if self
            .inner
            .state
            .borrow()
            .observer_list
            .iter()
            .any(|existing| Rc::ptr_eq(existing, &observer))
        {
            return;
        }
        self.add_ref();
        let interfaces =
            std::mem::take(&mut self.inner.state.borrow_mut().interfaces_to_be_monitored);
        for interface in &interfaces {
            self.monitor_property_changed_internal(interface);
        }
        self.inner.state.borrow_mut().observer_list.push(observer);
    }

    /// `RemovePropertyChangedObserver`.
    pub fn remove_property_changed_observer(
        &self,
        observer: &Rc<dyn ShillPropertyChangedObserver>,
    ) {
        let removed = {
            let mut state = self.inner.state.borrow_mut();
            match state
                .observer_list
                .iter()
                .position(|existing| Rc::ptr_eq(existing, observer))
            {
                Some(index) => {
                    state.observer_list.remove(index);
                    true
                }
                None => false,
            }
        };
        if removed {
            self.release();
        }
    }

    /// `MonitorPropertyChanged`. Monitoring starts now if there are observers,
    /// and otherwise when the first observer is added.
    pub fn monitor_property_changed(&self, interface_name: &str) {
        let has_observers = !self.inner.state.borrow().observer_list.is_empty();
        if has_observers {
            self.monitor_property_changed_internal(interface_name);
        } else {
            self.inner
                .state
                .borrow_mut()
                .interfaces_to_be_monitored
                .push(interface_name.to_string());
        }
    }

    /// `MonitorPropertyChangedInternal`.
    fn monitor_property_changed_internal(&self, interface_name: &str) {
        let signal_helper = self.downgrade();
        let signal_callback: SignalCallback<T> = Rc::new(move |signal: &Signal<T>| {
            if let Some(inner) = signal_helper.upgrade() {
                ShillClientHelper { inner }.on_property_changed(signal);
            }
        });
        let connected_helper = self.downgrade();
        self.inner.proxy.connect_to_signal(
            interface_name,
            self.inner.names.monitor_property_changed,
            signal_callback,
            Box::new(move |interface: &str, signal: &str, success: bool| {
                if let Some(inner) = connected_helper.upgrade() {
                    ShillClientHelper { inner }.on_signal_connected(interface, signal, success);
                }
            }),
        );
    }

    /// `CallVoidMethod`.
    pub fn call_void_method(
        &self,
        method_call: &mut MethodCall<T>,
        callback: VoidDBusMethodCallback,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                let _holder = holder;
                on_void_method(callback, response);
            }),
        );
    }

    /// `CallObjectPathMethodWithErrorCallback`.
    pub fn call_object_path_method_with_error_callback(
        &self,
        method_call: &mut MethodCall<T>,
        callback: ObjectPathCallback,
        error_callback: ErrorCallback,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(
                move |response: Option<&Response<T>>, error: Option<&ErrorResponse<T>>| {
                    let _holder = holder;
                    on_object_path_method_without_status(callback, error_callback, response, error);
                },
            ),
        );
    }

    /// `CallValueMethod`.
    pub fn call_value_method(
        &self,
        method_call: &mut MethodCall<T>,
        callback: DBusMethodCallback<Value>,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(
                move |response: Option<&Response<T>>, error: Option<&ErrorResponse<T>>| {
                    let _holder = holder;
                    on_value_method(callback, response, error);
                },
            ),
        );
    }

    /// `CallDictValueMethod`.
    pub fn call_dict_value_method(
        &self,
        method_call: &mut MethodCall<T>,
        callback: DBusMethodCallback<Dict>,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(
                move |response: Option<&Response<T>>, error: Option<&ErrorResponse<T>>| {
                    let _holder = holder;
                    on_dict_value_method(callback, response, error);
                },
            ),
        );
    }

    /// `CallVoidMethodWithErrorCallback`.
    pub fn call_void_method_with_error_callback(
        &self,
        method_call: &mut MethodCall<T>,
        callback: Box<dyn FnOnce()>,
        error_callback: ErrorCallback,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(
                move |response: Option<&Response<T>>, error: Option<&ErrorResponse<T>>| {
                    let _holder = holder;
                    on_void_method_with_error_response(callback, error_callback, response, error);
                },
            ),
        );
    }

    /// `CallBooleanMethodWithErrorCallback`.
    pub fn call_boolean_method_with_error_callback(
        &self,
        method_call: &mut MethodCall<T>,
        callback: BooleanCallback,
        error_callback: ErrorCallback,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(
                move |response: Option<&Response<T>>, error: Option<&ErrorResponse<T>>| {
                    let _holder = holder;
                    on_boolean_method_with_error_response(
                        callback,
                        error_callback,
                        response,
                        error,
                    );
                },
            ),
        );
    }

    /// `CallStringMethodWithErrorCallback`.
    pub fn call_string_method_with_error_callback(
        &self,
        method_call: &mut MethodCall<T>,
        callback: StringCallback,
        error_callback: ErrorCallback,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(
                move |response: Option<&Response<T>>, error: Option<&ErrorResponse<T>>| {
                    let _holder = holder;
                    on_string_method_with_error_response(callback, error_callback, response, error);
                },
            ),
        );
    }

    /// `CallDictValueMethodWithErrorCallback`.
    pub fn call_dict_value_method_with_error_callback(
        &self,
        method_call: &mut MethodCall<T>,
        callback: Box<dyn FnOnce(Dict)>,
        error_callback: ErrorCallback,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(
                move |response: Option<&Response<T>>, error: Option<&ErrorResponse<T>>| {
                    let _holder = holder;
                    on_dict_value_method_with_error_response(
                        callback,
                        error_callback,
                        response,
                        error,
                    );
                },
            ),
        );
    }

    /// `CallListValueMethodWithErrorCallback`.
    pub fn call_list_value_method_with_error_callback(
        &self,
        method_call: &mut MethodCall<T>,
        callback: ListValueCallback,
        error_callback: ErrorCallback,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method_with_error_response(
            method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(
                move |response: Option<&Response<T>>, error: Option<&ErrorResponse<T>>| {
                    let _holder = holder;
                    on_list_value_method_with_error_response(
                        callback,
                        error_callback,
                        response,
                        error,
                    );
                },
            ),
        );
    }

    /// `CallBytesMethodWithErrorCallback`. `timeout_ms` overrides the default
    /// D-Bus timeout when it is given.
    pub fn call_bytes_method_with_error_callback(
        &self,
        method_call: &mut MethodCall<T>,
        callback: BytesCallback,
        error_callback: ErrorCallback,
        timeout_ms: Option<i32>,
    ) {
        let holder = RefHolder::new(self.downgrade());
        self.inner.proxy.call_method_with_error_response(
            method_call,
            timeout_ms.unwrap_or(ObjectProxy::<T>::TIMEOUT_USE_DEFAULT),
            Box::new(
                move |response: Option<&Response<T>>, error: Option<&ErrorResponse<T>>| {
                    let _holder = holder;
                    on_bytes_method_with_error_response(callback, error_callback, response, error);
                },
            ),
        );
    }

    /// `AppendValueDataAsVariant`: appends `value` to `writer` as a variant.
    /// A dictionary is written as a string-to-variant dictionary `a{sv}`. A list
    /// is written as a list of strings `as`, or as a list of string
    /// dictionaries `aa{ss}`, depending on its values.
    pub fn append_value_data_as_variant(
        writer: &mut MessageWriter<T>,
        name: &str,
        value: &Value,
        names: &ShillNames,
    ) {
        append_value_data_as_variant_internal(writer, name, value, DictionaryType::Variant, names);
    }

    /// `AppendServiceProperties`: appends a string-to-variant dictionary `{sv}`.
    /// Each value is written with [`Self::append_value_data_as_variant`].
    pub fn append_service_properties(
        writer: &mut MessageWriter<T>,
        dictionary: &Dict,
        names: &ShillNames,
    ) {
        let mut array_writer: MessageWriter<T> = MessageWriter::new(None);
        writer.open_array("{sv}", &mut array_writer);
        for (name, value) in dictionary {
            let mut entry_writer: MessageWriter<T> = MessageWriter::new(None);
            array_writer.open_dict_entry(&mut entry_writer);
            entry_writer.append_string(name);
            let dictionary_type = if name == names.cellular_apn_property {
                DictionaryType::String
            } else {
                DictionaryType::Variant
            };
            append_value_data_as_variant_internal(
                &mut entry_writer,
                name,
                value,
                dictionary_type,
                names,
            );
            array_writer.close_container(&mut entry_writer);
        }
        writer.close_container(&mut array_writer);
    }

    /// `AddRef`.
    fn add_ref(&self) {
        self.inner.state.borrow_mut().active_refs += 1;
    }

    /// `Release`. When the count reaches zero, the released callback runs, and
    /// it may drop the helper.
    fn release(&self) {
        let callback = {
            let mut state = self.inner.state.borrow_mut();
            state.active_refs -= 1;
            if state.active_refs == 0 {
                state.released_callback.take()
            } else {
                None
            }
        };
        if let Some(callback) = callback {
            callback(ShillClientHelper {
                inner: Rc::clone(&self.inner),
            });
        }
    }

    /// `OnSignalConnected`.
    fn on_signal_connected(&self, interface: &str, signal: &str, success: bool) {
        if !success {
            network_log!(Error, "Connect to {} {} failed.", interface, signal);
        }
    }

    /// `OnPropertyChanged`: pops the name and the value of a PropertyChanged
    /// signal, and calls each observer.
    fn on_property_changed(&self, signal: &Signal<T>) {
        let observers = {
            let state = self.inner.state.borrow();
            if state.observer_list.is_empty() {
                return;
            }
            state.observer_list.clone()
        };
        let mut reader = MessageReader::new(Some(&**signal));
        let mut name = String::new();
        if !reader.pop_string(&mut name) {
            return;
        }
        let value = pop_data_as_value(&mut reader);
        if matches!(value, Value::Null) {
            return;
        }
        notify_observers(
            observers,
            |observer| {
                self.inner
                    .state
                    .borrow()
                    .observer_list
                    .iter()
                    .any(|existing| Rc::ptr_eq(existing, observer))
            },
            &name,
            &value,
        );
    }
}

/// Calls each observer of `observers` with the property `name`, as the C++
/// `ObserverList` loop does. An observer for which `is_registered` is false
/// (removed by an earlier call of this loop) is skipped. `is_registered` is
/// called with no borrow of the state held during the observer's call.
fn notify_observers<F>(
    observers: Vec<Rc<dyn ShillPropertyChangedObserver>>,
    is_registered: F,
    name: &str,
    value: &Value,
) where
    F: Fn(&Rc<dyn ShillPropertyChangedObserver>) -> bool,
{
    for observer in observers {
        if is_registered(&observer) {
            observer.on_property_changed(name, value);
        }
    }
}

/// `AppendStringDictionary`: appends a string-to-string dictionary `a{ss}`.
/// A value that is not a string is written as the empty string.
fn append_string_dictionary<T: Transport>(dictionary: &Dict, writer: &mut MessageWriter<T>) {
    let mut array_writer: MessageWriter<T> = MessageWriter::new(None);
    writer.open_array("{ss}", &mut array_writer);
    for (key, value) in dictionary {
        let mut entry_writer: MessageWriter<T> = MessageWriter::new(None);
        array_writer.open_dict_entry(&mut entry_writer);
        entry_writer.append_string(key);
        let value_string = match value {
            Value::String(text) => text.as_str(),
            _ => {
                network_log!(Error, "Dictionary value not a string: {}", key);
                ""
            }
        };
        entry_writer.append_string(value_string);
        array_writer.close_container(&mut entry_writer);
    }
    writer.close_container(&mut array_writer);
}

/// `AppendValueDataAsVariantInternal`.
fn append_value_data_as_variant_internal<T: Transport>(
    writer: &mut MessageWriter<T>,
    name: &str,
    value: &Value,
    dictionary_type: DictionaryType,
    names: &ShillNames,
) {
    match value {
        Value::Dict(dict) => {
            let mut variant_writer: MessageWriter<T> = MessageWriter::new(None);
            if dictionary_type == DictionaryType::String {
                writer.open_variant("a{ss}", &mut variant_writer);
                append_string_dictionary(dict, &mut variant_writer);
            } else {
                writer.open_variant("a{sv}", &mut variant_writer);
                ShillClientHelper::<T>::append_service_properties(&mut variant_writer, dict, names);
            }
            writer.close_container(&mut variant_writer);
        }
        Value::List(list) => {
            let first_is_dict = matches!(list.first(), Some(Value::Dict(_)));
            if first_is_dict || name == names.cellular_custom_apn_list_property {
                let mut variant_writer: MessageWriter<T> = MessageWriter::new(None);
                writer.open_variant("aa{ss}", &mut variant_writer);
                let mut array_writer: MessageWriter<T> = MessageWriter::new(None);
                variant_writer.open_array("a{ss}", &mut array_writer);
                for item in list {
                    // An item that is not a dictionary is logged and left out.
                    let Value::Dict(dict) = item else {
                        network_log!(Error, "List value not a dictionary");
                        continue;
                    };
                    append_string_dictionary(dict, &mut array_writer);
                }
                variant_writer.close_container(&mut array_writer);
                writer.close_container(&mut variant_writer);
                return;
            }
            let mut variant_writer: MessageWriter<T> = MessageWriter::new(None);
            writer.open_variant("as", &mut variant_writer);
            let mut array_writer: MessageWriter<T> = MessageWriter::new(None);
            variant_writer.open_array("s", &mut array_writer);
            for inner_value in list {
                let value_string = match inner_value {
                    Value::String(text) => text.as_str(),
                    _ => {
                        network_log!(Error, "List value not a string: {:?}", value);
                        ""
                    }
                };
                array_writer.append_string(value_string);
            }
            variant_writer.close_container(&mut array_writer);
            writer.close_container(&mut variant_writer);
        }
        Value::Bool(_) | Value::Int(_) | Value::Double(_) | Value::String(_) => {
            append_basic_type_value_data_as_variant(writer, value);
        }
        Value::Null => {
            network_log!(Error, "Unexpected value type: null");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Records each call in `log`. When `remove_victim` is set, it also marks
    /// the victim as removed, as an observer that unregisters during the call.
    struct Probe {
        id: u8,
        log: Rc<RefCell<Vec<u8>>>,
        victim_removed: Option<Rc<Cell<bool>>>,
    }

    impl ShillPropertyChangedObserver for Probe {
        fn on_property_changed(&self, name: &str, value: &Value) {
            assert_eq!(name, "Strength");
            assert_eq!(value, &Value::Int(7));
            self.log.borrow_mut().push(self.id);
            if let Some(removed) = &self.victim_removed {
                removed.set(true);
            }
        }
    }

    fn observer(
        id: u8,
        log: &Rc<RefCell<Vec<u8>>>,
        victim_removed: Option<&Rc<Cell<bool>>>,
    ) -> Rc<dyn ShillPropertyChangedObserver> {
        Rc::new(Probe {
            id,
            log: Rc::clone(log),
            victim_removed: victim_removed.cloned(),
        })
    }

    #[test]
    fn notify_calls_every_registered_observer_in_order() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let observers = vec![observer(1, &log, None), observer(2, &log, None)];
        notify_observers(observers, |_| true, "Strength", &Value::Int(7));
        assert_eq!(*log.borrow(), vec![1, 2]);
    }

    #[test]
    fn notify_skips_an_observer_removed_by_an_earlier_call() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let removed = Rc::new(Cell::new(false));
        let victim = observer(2, &log, None);
        let observers = vec![observer(1, &log, Some(&removed)), Rc::clone(&victim)];
        let removed_check = Rc::clone(&removed);
        notify_observers(
            observers,
            |candidate| !(Rc::ptr_eq(candidate, &victim) && removed_check.get()),
            "Strength",
            &Value::Int(7),
        );
        assert_eq!(*log.borrow(), vec![1]);
    }
}
