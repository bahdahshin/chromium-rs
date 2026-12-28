// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/dbus/bluetooth_profile_manager_client.h` and
//! `.cc`: the client of the BlueZ profile manager, which registers profiles
//! implemented in this process.
//!
//! The constants of `bluetooth_profile_manager::` come from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. The values here are the BlueZ names of the same interface and
//! options. They are not compared with the header.
//!
//! The C++ `Create()` takes no arguments, because the metrics use the global
//! histograms and `base::Time::Now()`. Here the caller gives the histograms and
//! the clock.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};
use dbus_s1::message::{ErrorResponse, MessageReader, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::Bus;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use device_bluetooth_s1::dbus::bluez_dbus_client::BluezDBusClient;
use device_fido_s3::bluetooth_metrics_helper::{
    record_failure, record_success, REGISTER_PROFILE_METHOD, UNREGISTER_PROFILE_METHOD,
};

use super::{ErrorCallback, OnceClosure};

/// `bluetooth_profile_manager::kBluetoothProfileManagerInterface`.
pub const BLUETOOTH_PROFILE_MANAGER_INTERFACE: &str = "org.bluez.ProfileManager1";

/// `bluetooth_profile_manager::kBluetoothProfileManagerServicePath`.
pub const BLUETOOTH_PROFILE_MANAGER_SERVICE_PATH: &str = "/org/bluez";

/// `bluetooth_profile_manager::kRegisterProfile`.
pub const REGISTER_PROFILE: &str = "RegisterProfile";

/// `bluetooth_profile_manager::kUnregisterProfile`.
pub const UNREGISTER_PROFILE: &str = "UnregisterProfile";

/// `BluetoothProfileManagerClient::kNoResponseError`.
pub const NO_RESPONSE_ERROR: &str = "org.chromium.Error.NoResponse";

/// `BluetoothProfileManagerClient::ProfileRole`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileRole {
    #[default]
    Symmetric,
    Client,
    Server,
}

/// `CloneOption(option)`: a copy of an optional value.
fn clone_option<T: Clone>(option: &Option<T>) -> Option<T> {
    option.clone()
}

/// `BluetoothProfileManagerClient::Options`. An optional field is `None` when
/// the C++ `unique_ptr` is null, and the option is then not sent.
#[derive(Debug, Default, PartialEq)]
pub struct Options {
    /// Human readable name for the profile.
    pub name: Option<String>,
    /// Primary service class UUID, if it is different from the actual UUID.
    pub service: Option<String>,
    /// Role of the object within the profile.
    pub role: ProfileRole,
    /// RFCOMM channel number.
    pub channel: Option<u16>,
    /// PSM number.
    pub psm: Option<u16>,
    /// Pairing is required before connections are established.
    pub require_authentication: Option<bool>,
    /// Authorization is requested before connections are established.
    pub require_authorization: Option<bool>,
    /// Connections are forced when a remote device is connected.
    pub auto_connect: Option<bool>,
    /// Manual SDP record.
    pub service_record: Option<String>,
    /// Profile version.
    pub version: Option<u16>,
    /// Profile features.
    pub features: Option<u16>,
}

impl Clone for Options {
    /// `Options::Clone()`: a copy that shares no storage with this one.
    fn clone(&self) -> Self {
        Self {
            name: clone_option(&self.name),
            service: clone_option(&self.service),
            role: self.role,
            channel: clone_option(&self.channel),
            psm: clone_option(&self.psm),
            require_authentication: clone_option(&self.require_authentication),
            require_authorization: clone_option(&self.require_authorization),
            auto_connect: clone_option(&self.auto_connect),
            service_record: clone_option(&self.service_record),
            version: clone_option(&self.version),
            features: clone_option(&self.features),
        }
    }
}

/// `BluetoothProfileManagerClient`.
pub trait BluetoothProfileManagerClient<T: Transport>: BluezDBusClient<T> {
    /// `RegisterProfile(profile_path, uuid, options, callback, error_callback)`.
    fn register_profile(
        &self,
        profile_path: &ObjectPath,
        uuid: &str,
        options: &Options,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );

    /// `UnregisterProfile(profile_path, callback, error_callback)`.
    fn unregister_profile(
        &self,
        profile_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    );
}

/// `BluetoothProfileManagerClientImpl`.
pub struct BluetoothProfileManagerClientImpl<T: Transport> {
    /// `object_proxy_`: set by `init`.
    object_proxy: RefCell<Option<Rc<ObjectProxy<T>>>>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    /// The weak handle to this client, for the replies.
    self_weak: Weak<Self>,
}

/// The reply callback of a method call.
type ReplyCallback<T> = Box<dyn FnOnce(Option<&Response<T>>, Option<&ErrorResponse<T>>)>;

impl<T: Transport + 'static> BluetoothProfileManagerClientImpl<T> {
    /// `BluetoothProfileManagerClientImpl()`.
    fn new(histograms: Histograms, clock: Rc<dyn Clock>) -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            object_proxy: RefCell::new(None),
            histograms,
            clock,
            self_weak: self_weak.clone(),
        })
    }

    /// The object proxy that `init` made. `None` before `init`; the caller then
    /// returns without a reply, so the reply callback is dropped.
    fn proxy(&self) -> Option<Rc<ObjectProxy<T>>> {
        let proxy = self.object_proxy.borrow().clone();
        debug_assert!(proxy.is_some());
        proxy
    }

    /// The reply of a method call. The callbacks run only while this client is
    /// alive, as the C++ `WeakPtr` in the `BindOnce` does.
    fn method_reply(
        &self,
        method_name: &'static str,
        start_time: Time,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) -> ReplyCallback<T> {
        let alive = self.self_weak.clone();
        Box::new(move |response, error_response| {
            let Some(this) = alive.upgrade() else {
                return;
            };
            this.finish_method(
                method_name,
                start_time,
                response.is_some(),
                error_response,
                callback,
                error_callback,
            );
        })
    }

    /// `OnRegisterProfile` and `OnUnregisterProfile`: records the result, then
    /// runs `callback` on success, or `OnError` on failure.
    fn finish_method(
        &self,
        method_name: &str,
        start_time: Time,
        replied: bool,
        error_response: Option<&ErrorResponse<T>>,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let clock: &dyn Clock = self.clock.as_ref();
        if replied {
            record_success(&self.histograms, clock, method_name, start_time);
            callback();
            return;
        }

        let error_name = error_response.map(|error| error.get_error_name());
        record_failure(&self.histograms, method_name, error_name.as_deref());
        Self::on_error(error_callback, error_response);
    }

    /// `OnError(error_callback, response)`: the error name and message of an
    /// error reply. Without an error reply the name is `NO_RESPONSE_ERROR`, and
    /// the message is empty.
    fn on_error(error_callback: ErrorCallback, error_response: Option<&ErrorResponse<T>>) {
        let (error_name, error_message) = match error_response {
            Some(error_response) => {
                // `ErrorResponse` derefs to `Message`, which holds the error
                // name, as the C++ `response->GetErrorName()` does.
                let message: &dbus_s1::message::Message<T> = error_response;
                let mut reader = MessageReader::new(Some(message));
                let mut error_message = String::new();
                reader.pop_string(&mut error_message);
                (message.get_error_name(), error_message)
            }
            None => (NO_RESPONSE_ERROR.to_string(), String::new()),
        };
        error_callback(&error_name, &error_message);
    }
}

/// `dbus::MessageWriter` of one option: a dictionary entry with the key `key`
/// and the value that `write_value` appends.
fn append_option<T: Transport>(
    array_writer: &mut MessageWriter<T>,
    key: &str,
    write_value: impl FnOnce(&mut MessageWriter<T>),
) {
    let mut dict_writer = MessageWriter::<T>::new(None);
    array_writer.open_dict_entry(&mut dict_writer);
    dict_writer.append_string(key);
    write_value(&mut dict_writer);
    array_writer.close_container(&mut dict_writer);
}

/// Appends the options as the `a{sv}` argument of `RegisterProfile`, in the
/// order of the C++ code. Each option that is not set is left out.
fn append_options<T: Transport>(array_writer: &mut MessageWriter<T>, options: &Options) {
    if let Some(name) = &options.name {
        append_option(array_writer, "Name", |writer| {
            writer.append_variant_of_string(name)
        });
    }
    if let Some(service) = &options.service {
        append_option(array_writer, "Service", |writer| {
            writer.append_variant_of_string(service)
        });
    }
    if options.role != ProfileRole::Symmetric {
        append_option(array_writer, "Role", |writer| match options.role {
            ProfileRole::Client => writer.append_variant_of_string("client"),
            ProfileRole::Server => writer.append_variant_of_string("server"),
            ProfileRole::Symmetric => writer.append_variant_of_string(""),
        });
    }
    if let Some(channel) = options.channel {
        append_option(array_writer, "Channel", |writer| {
            writer.append_variant_of_uint16(channel)
        });
    }
    if let Some(psm) = options.psm {
        append_option(array_writer, "PSM", |writer| {
            writer.append_variant_of_uint16(psm)
        });
    }
    if let Some(require_authentication) = options.require_authentication {
        append_option(array_writer, "RequireAuthentication", |writer| {
            writer.append_variant_of_bool(require_authentication)
        });
    }
    if let Some(require_authorization) = options.require_authorization {
        append_option(array_writer, "RequireAuthorization", |writer| {
            writer.append_variant_of_bool(require_authorization)
        });
    }
    if let Some(auto_connect) = options.auto_connect {
        append_option(array_writer, "AutoConnect", |writer| {
            writer.append_variant_of_bool(auto_connect)
        });
    }
    if let Some(service_record) = &options.service_record {
        append_option(array_writer, "ServiceRecord", |writer| {
            writer.append_variant_of_string(service_record)
        });
    }
    if let Some(version) = options.version {
        append_option(array_writer, "Version", |writer| {
            writer.append_variant_of_uint16(version)
        });
    }
    if let Some(features) = options.features {
        append_option(array_writer, "Features", |writer| {
            writer.append_variant_of_uint16(features)
        });
    }
}

impl<T: Transport + 'static> BluezDBusClient<T> for BluetoothProfileManagerClientImpl<T> {
    /// `Init(bus, bluetooth_service_name)`: the object proxy of the profile
    /// manager.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str) {
        let object_proxy = bus.get_object_proxy(
            bluetooth_service_name,
            &ObjectPath::new(BLUETOOTH_PROFILE_MANAGER_SERVICE_PATH),
        );
        *self.object_proxy.borrow_mut() = Some(object_proxy);
    }
}

impl<T: Transport + 'static> BluetoothProfileManagerClient<T>
    for BluetoothProfileManagerClientImpl<T>
{
    fn register_profile(
        &self,
        profile_path: &ObjectPath,
        uuid: &str,
        options: &Options,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(BLUETOOTH_PROFILE_MANAGER_INTERFACE, REGISTER_PROFILE);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(profile_path);
            writer.append_string(uuid);

            let mut array_writer = MessageWriter::<T>::new(None);
            writer.open_array("{sv}", &mut array_writer);
            append_options(&mut array_writer, options);
            writer.close_container(&mut array_writer);
        }

        let Some(object_proxy) = self.proxy() else {
            return;
        };
        let reply = self.method_reply(
            REGISTER_PROFILE_METHOD,
            self.clock.now(),
            callback,
            error_callback,
        );
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }

    fn unregister_profile(
        &self,
        profile_path: &ObjectPath,
        callback: OnceClosure,
        error_callback: ErrorCallback,
    ) {
        let mut method_call =
            MethodCall::<T>::new(BLUETOOTH_PROFILE_MANAGER_INTERFACE, UNREGISTER_PROFILE);
        {
            let mut writer = MessageWriter::new(Some(&mut *method_call));
            writer.append_object_path(profile_path);
        }

        let Some(object_proxy) = self.proxy() else {
            return;
        };
        let reply = self.method_reply(
            UNREGISTER_PROFILE_METHOD,
            self.clock.now(),
            callback,
            error_callback,
        );
        object_proxy.call_method_with_error_response(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            reply,
        );
    }
}

/// `BluetoothProfileManagerClient::Create()`. The metrics go to `histograms`,
/// and the start of each call is read from `clock`.
pub fn create<T: Transport + 'static>(
    histograms: Histograms,
    clock: Rc<dyn Clock>,
) -> Rc<dyn BluetoothProfileManagerClient<T>> {
    BluetoothProfileManagerClientImpl::<T>::new(histograms, clock)
}
