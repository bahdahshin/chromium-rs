// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_socket_manager.h` and `.cc`.
//!
//! The socket manager creates and accepts RFCOMM and L2CAP sockets through the
//! Floss `SocketManager` D-Bus interface. It exports its callbacks on
//! [`EXPORTED_CALLBACKS_PATH`], and it keeps one entry per listening socket and
//! per connection that has not completed.
//!
//! The C++ class calls `dbus::Bus`. Here the calls go through
//! [`SocketManagerBus`]: the object proxy check and the method call, and the
//! exported callbacks of [`ExportCallbackBus`]. The `dbus_s2` bus does not
//! export methods, so the caller implements [`SocketManagerBus`] over the
//! `dbus_s1` exported object and its object proxies. The tests use a fake of
//! it, see `tests.rs`.
//!
//! The C++ class is a `FlossDBusClient`, so it has the `version_` member. The
//! `Init` of the C++ class is not the `FlossDBusClientInit` trait here, because
//! it needs the exporter as well as the bus: see [`FlossSocketManager::init`].
//!
//! Each C++ `WeakPtr` in a bound callback is a `Weak` here. Once the manager is
//! dropped, its reply and exported callbacks do nothing, as the C++ ones do.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::Ordering;

use components_update_client_s1::version::Version;
use dbus_s1::exported_object::{MethodCallCallback, ResponseSender};
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{ErrorResponse, MessageReader, MessageWriter, MethodCall, Response};
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s3::exported_callback_manager::ExportCallbackBus;
use device_bluetooth_s3::floss_dbus_client::{
    socket_manager, BtifStatus, DBusRead, DBusResult, DBusType, DBusTypeInfo, DBusWrite,
    DBusWriteAll, Error, FlossDBusClient, FlossDeviceId, ResponseCallback, ScopedFd,
    DBUS_TIMEOUT_MS, SOCKET_MANAGER_INTERFACE,
};

/// `FlossSocketManager::CallbackId`: the id given after `RegisterCallback`.
pub type CallbackId = u32;

/// `FlossSocketManager::SocketId`: the id given after creating a socket.
pub type SocketId = u64;

/// `FlossSocketManager::kInvalidCallbackId`. Valid callback ids are above 0.
pub const INVALID_CALLBACK_ID: CallbackId = 0;

/// `FlossSocketManager::kInvalidSocketId`. Valid socket ids are above 0.
pub const INVALID_SOCKET_ID: SocketId = 0;

/// `FlossSocketManager::kErrorInvalidCallback`.
pub const ERROR_INVALID_CALLBACK: &str = "org.chromium.Error.InvalidCallbackId";

/// `FlossSocketManager::kExportedCallbacksPath`.
pub const EXPORTED_CALLBACKS_PATH: &str = "/org/chromium/bluetooth/socket_manager/callback";

/// `FlossSocketManager::SocketType`: the socket types of the socket manager.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SocketType {
    /// `kUnknown`.
    #[default]
    Unknown = 0,
    /// `kRfcomm`.
    Rfcomm = 1,
    /// `kSco_DONOTUSE`: not supported via the socket manager API.
    ScoDoNotUse = 2,
    /// `kL2cap`.
    L2cap = 3,
    /// `kL2capLe`.
    L2capLe = 4,
}

impl SocketType {
    /// The socket type of a raw value. The C++ enum takes any value, but this
    /// enum has only the values above, so other values are not a type.
    pub fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::Unknown),
            1 => Some(Self::Rfcomm),
            2 => Some(Self::ScoDoNotUse),
            3 => Some(Self::L2cap),
            4 => Some(Self::L2capLe),
            _ => None,
        }
    }
}

/// `FlossSocketManager::ServerSocketState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerSocketState {
    /// `kReady`: the listening socket accepts connections with `accept`.
    Ready,
    /// `kClosed`: the listening socket is closed.
    Closed,
}

/// `FlossSocketManager::Security`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    /// `kInsecure`.
    Insecure,
    /// `kSecure`.
    Secure,
}

/// `FlossSocketManager::SocketFlags`: the flags that change how Floss builds a
/// socket. The values are the bits of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SocketFlags {
    /// `kSocketFlagsEncrypt`.
    Encrypt = 1 << 0,
    /// `kSocketFlagsAuth`.
    Auth = 1 << 1,
    /// `kSocketFlagsNoSdp`.
    NoSdp = 1 << 2,
    /// `kSocketFlagsAuthMitm`.
    AuthMitm = 1 << 3,
    /// `kSocketFlagsAuth16Digit`.
    Auth16Digit = 1 << 4,
}

/// `FlossSocketManager::FlossListeningSocket`: a listening socket.
#[derive(Clone, Debug, Default)]
pub struct FlossListeningSocket {
    /// `id`.
    pub id: SocketId,
    /// `type` in C++. The field is named `socket_type`, as `type` is a keyword.
    pub socket_type: SocketType,
    /// `flags`.
    pub flags: i32,
    /// `psm`.
    pub psm: Option<i32>,
    /// `channel`.
    pub channel: Option<i32>,
    /// `name`.
    pub name: Option<String>,
    /// `uuid`.
    pub uuid: Option<BluetoothUuid>,
}

impl FlossListeningSocket {
    /// `is_valid()`: the id is not `kInvalidSocketId`.
    pub fn is_valid(&self) -> bool {
        self.id != INVALID_SOCKET_ID
    }
}

/// `FlossSocketManager::FlossSocket`: a connecting socket, incoming or outgoing.
///
/// The C++ copy constructor is deleted because of the file descriptor. This
/// type does not implement `Clone` for the same reason.
#[derive(Default)]
pub struct FlossSocket {
    /// `id`.
    pub id: SocketId,
    /// `remote_device`.
    pub remote_device: FlossDeviceId,
    /// `type` in C++. The field is named `socket_type`, as `type` is a keyword.
    pub socket_type: SocketType,
    /// `flags`.
    pub flags: i32,
    /// `fd`: the connected socket, if there is one.
    pub fd: Option<ScopedFd>,
    /// `port`.
    pub port: i32,
    /// `uuid`.
    pub uuid: Option<BluetoothUuid>,
    /// `max_rx_size`.
    pub max_rx_size: i32,
    /// `max_tx_size`.
    pub max_tx_size: i32,
}

impl FlossSocket {
    /// `is_valid()`: the id is not `kInvalidSocketId`.
    pub fn is_valid(&self) -> bool {
        self.id != INVALID_SOCKET_ID
    }
}

/// `FlossSocketManager::SocketResult`: the reply of a socket API call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SocketResult {
    /// `status`.
    pub status: BtifStatus,
    /// `id`.
    pub id: SocketId,
}

/// `FlossSocketManager::ConnectionStateChanged`: a `RepeatingCallback`. It runs
/// once for each change of a listening socket.
pub type ConnectionStateChanged = Rc<dyn Fn(ServerSocketState, FlossListeningSocket, BtifStatus)>;

/// `FlossSocketManager::ConnectionAccepted`: a `RepeatingCallback`. It runs once
/// for each connection that a listening socket accepts.
pub type ConnectionAccepted = Rc<dyn Fn(FlossSocket)>;

/// `FlossSocketManager::ConnectionCompleted`: a `OnceCallback`. It runs once,
/// when an outgoing connection completes.
pub type ConnectionCompleted = Box<dyn FnOnce(BtifStatus, Option<FlossSocket>)>;

/// The callbacks that a listening socket keeps: `listening_sockets_to_callbacks_`.
type ListeningCallbacks = (ConnectionStateChanged, ConnectionAccepted);

/// The bus calls of the socket manager.
///
/// `has_object_proxy` and `call_method_with_error_response` are the
/// `dbus::Bus::GetObjectProxy` and `dbus::ObjectProxy::CallMethodWithErrorResponse`
/// calls. The exported callbacks are the `ExportCallbackBus` calls.
/// The reply callback of `call_method_with_error_response`.
pub type ErrorResponseCallback<L> =
    Box<dyn FnOnce(Option<&Response<L>>, Option<&ErrorResponse<L>>)>;

pub trait SocketManagerBus<L: LibDbus + 'static>: ExportCallbackBus<L> {
    /// `bus->GetObjectProxy(service_name, object_path)` is not null.
    fn has_object_proxy(&self, service_name: &str, object_path: &ObjectPath) -> bool;

    /// `object_proxy->CallMethodWithErrorResponse(method_call, timeout_ms,
    /// callback)` on the proxy of `service_name` and `object_path`.
    fn call_method_with_error_response(
        &self,
        service_name: &str,
        object_path: &ObjectPath,
        method_call: &mut MethodCall<L>,
        timeout_ms: i32,
        callback: ErrorResponseCallback<L>,
    );
}

/// `floss::FlossSocketManager`.
///
/// The manager is an `Rc`, because its callbacks hold a `Weak` pointer to it.
pub struct FlossSocketManager<L: LibDbus + 'static> {
    /// `version_`: the version of the Floss API, set by [`Self::init`].
    version: RefCell<Version>,
    /// The weak pointer to this manager, for the bound callbacks.
    self_weak: Weak<Self>,
    /// `bus_`: the bus, set by [`Self::init`]. Its owner keeps it alive.
    bus: RefCell<Option<Rc<dyn SocketManagerBus<L>>>>,
    /// `service_name_`.
    service_name: RefCell<String>,
    /// `adapter_path_`.
    adapter_path: RefCell<ObjectPath>,
    /// `callback_id_`: the id of the registered callback, or
    /// [`INVALID_CALLBACK_ID`].
    callback_id: Cell<CallbackId>,
    /// `on_ready_`: runs once the callback is registered.
    on_ready: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `listening_sockets_to_callbacks_`.
    listening_sockets_to_callbacks: RefCell<HashMap<SocketId, ListeningCallbacks>>,
    /// `connecting_sockets_to_callbacks_`.
    connecting_sockets_to_callbacks: RefCell<HashMap<SocketId, ConnectionCompleted>>,
}

impl<L: LibDbus + 'static> FlossSocketManager<L> {
    /// `FlossSocketManager()`. It is not initialized until [`Self::init`].
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            version: RefCell::new(Version::default()),
            self_weak: weak.clone(),
            bus: RefCell::new(None),
            service_name: RefCell::new(String::new()),
            adapter_path: RefCell::new(ObjectPath::new("")),
            callback_id: Cell::new(INVALID_CALLBACK_ID),
            on_ready: RefCell::new(None),
            listening_sockets_to_callbacks: RefCell::new(HashMap::new()),
            connecting_sockets_to_callbacks: RefCell::new(HashMap::new()),
        })
    }

    /// `FlossSocketManager::Create()`.
    pub fn create() -> Rc<Self> {
        Self::new()
    }

    /// `FlossSocketManager::GetRawFlossFlagsFromBluetoothFlags`: the flags bits
    /// for the given Bluetooth flags.
    pub fn get_raw_floss_flags_from_bluetooth_flags(
        encrypt: bool,
        auth: bool,
        auth_mitm: bool,
        auth_16_digit: bool,
        no_sdp: bool,
    ) -> i32 {
        let mut flags = 0;
        if encrypt {
            flags |= SocketFlags::Encrypt as i32;
        }
        if auth {
            flags |= SocketFlags::Auth as i32;
        }
        if auth_mitm {
            flags |= SocketFlags::AuthMitm as i32;
        }
        if auth_16_digit {
            flags |= SocketFlags::Auth16Digit as i32;
        }
        if no_sdp {
            flags |= SocketFlags::NoSdp as i32;
        }
        flags
    }

    /// `ListenUsingL2cap`: listens for connections on an L2CAP channel.
    pub fn listen_using_l2cap(
        &self,
        security_level: Security,
        callback: ResponseCallback<BtifStatus>,
        ready_cb: ConnectionStateChanged,
        new_connection_cb: ConnectionAccepted,
    ) {
        if self.callback_id.get() == INVALID_CALLBACK_ID {
            callback(Err(Error::new(ERROR_INVALID_CALLBACK, "")));
            return;
        }
        let method = match security_level {
            Security::Insecure => socket_manager::LISTEN_USING_INSECURE_L2CAP_CHANNEL,
            Security::Secure => socket_manager::LISTEN_USING_L2CAP_CHANNEL,
        };
        let on_result = self.bind_listen(callback, ready_cb, new_connection_cb);
        self.call_socket_method(on_result, method, (self.callback_id.get(),));
    }

    /// `ListenUsingL2capLe`: listens for connections on an LE L2CAP channel.
    pub fn listen_using_l2cap_le(
        &self,
        security_level: Security,
        callback: ResponseCallback<BtifStatus>,
        ready_cb: ConnectionStateChanged,
        new_connection_cb: ConnectionAccepted,
    ) {
        if self.callback_id.get() == INVALID_CALLBACK_ID {
            callback(Err(Error::new(ERROR_INVALID_CALLBACK, "")));
            return;
        }
        let method = match security_level {
            Security::Insecure => socket_manager::LISTEN_USING_INSECURE_L2CAP_LE_CHANNEL,
            Security::Secure => socket_manager::LISTEN_USING_L2CAP_LE_CHANNEL,
        };
        let on_result = self.bind_listen(callback, ready_cb, new_connection_cb);
        self.call_socket_method(on_result, method, (self.callback_id.get(),));
    }

    /// `ListenUsingRfcommAlt`: listens for connections on an RFCOMM channel with
    /// all the options of Floss.
    #[allow(clippy::too_many_arguments)]
    pub fn listen_using_rfcomm_alt(
        &self,
        name: Option<String>,
        application_uuid: Option<BluetoothUuid>,
        channel: Option<i32>,
        flags: Option<i32>,
        callback: ResponseCallback<BtifStatus>,
        ready_cb: ConnectionStateChanged,
        new_connection_cb: ConnectionAccepted,
    ) {
        if self.callback_id.get() == INVALID_CALLBACK_ID {
            callback(Err(Error::new(ERROR_INVALID_CALLBACK, "")));
            return;
        }
        let on_result = self.bind_listen(callback, ready_cb, new_connection_cb);
        self.call_socket_method(
            on_result,
            socket_manager::LISTEN_USING_RFCOMM,
            (
                self.callback_id.get(),
                channel,
                application_uuid,
                name,
                flags,
            ),
        );
    }

    /// `ListenUsingRfcomm`: listens for connections on an RFCOMM channel, and
    /// creates an SDP record with the name and UUID.
    pub fn listen_using_rfcomm(
        &self,
        name: &str,
        uuid: &BluetoothUuid,
        security_level: Security,
        callback: ResponseCallback<BtifStatus>,
        ready_cb: ConnectionStateChanged,
        new_connection_cb: ConnectionAccepted,
    ) {
        if self.callback_id.get() == INVALID_CALLBACK_ID {
            callback(Err(Error::new(ERROR_INVALID_CALLBACK, "")));
            return;
        }
        let method = match security_level {
            Security::Insecure => socket_manager::LISTEN_USING_INSECURE_RFCOMM_WITH_SERVICE_RECORD,
            Security::Secure => socket_manager::LISTEN_USING_RFCOMM_WITH_SERVICE_RECORD,
        };
        let on_result = self.bind_listen(callback, ready_cb, new_connection_cb);
        self.call_socket_method(
            on_result,
            method,
            (self.callback_id.get(), name.to_string(), uuid.clone()),
        );
    }

    /// `ConnectUsingL2cap`: connects to `psm` on `remote_device` over L2CAP.
    pub fn connect_using_l2cap(
        &self,
        remote_device: &FlossDeviceId,
        psm: i32,
        security_level: Security,
        callback: ConnectionCompleted,
    ) {
        if self.callback_id.get() == INVALID_CALLBACK_ID {
            callback(BtifStatus::FAIL, None);
            return;
        }
        let method = match security_level {
            Security::Insecure => socket_manager::CREATE_INSECURE_L2CAP_CHANNEL,
            Security::Secure => socket_manager::CREATE_L2CAP_CHANNEL,
        };
        let on_result = self.bind_connect(callback);
        self.call_socket_method(
            on_result,
            method,
            (self.callback_id.get(), remote_device.clone(), psm),
        );
    }

    /// `ConnectUsingL2capLe`: connects to `psm` on `remote_device` over an LE
    /// L2CAP channel.
    pub fn connect_using_l2cap_le(
        &self,
        remote_device: &FlossDeviceId,
        psm: i32,
        security_level: Security,
        callback: ConnectionCompleted,
    ) {
        if self.callback_id.get() == INVALID_CALLBACK_ID {
            callback(BtifStatus::FAIL, None);
            return;
        }
        let method = match security_level {
            Security::Insecure => socket_manager::CREATE_INSECURE_L2CAP_LE_CHANNEL,
            Security::Secure => socket_manager::CREATE_L2CAP_LE_CHANNEL,
        };
        let on_result = self.bind_connect(callback);
        self.call_socket_method(
            on_result,
            method,
            (self.callback_id.get(), remote_device.clone(), psm),
        );
    }

    /// `ConnectUsingRfcomm`: connects to the service with `uuid` on
    /// `remote_device` over RFCOMM.
    pub fn connect_using_rfcomm(
        &self,
        remote_device: &FlossDeviceId,
        uuid: &BluetoothUuid,
        security_level: Security,
        callback: ConnectionCompleted,
    ) {
        if self.callback_id.get() == INVALID_CALLBACK_ID {
            callback(BtifStatus::FAIL, None);
            return;
        }
        let method = match security_level {
            Security::Insecure => socket_manager::CREATE_INSECURE_RFCOMM_SOCKET_TO_SERVICE_RECORD,
            Security::Secure => socket_manager::CREATE_RFCOMM_SOCKET_TO_SERVICE_RECORD,
        };
        let on_result = self.bind_connect(callback);
        self.call_socket_method(
            on_result,
            method,
            (self.callback_id.get(), remote_device.clone(), uuid.clone()),
        );
    }

    /// `Accept`: accepts new connections on the listening socket `id`.
    pub fn accept(
        &self,
        id: SocketId,
        timeout_ms: Option<u32>,
        callback: ResponseCallback<BtifStatus>,
    ) {
        if self.callback_id.get() == INVALID_CALLBACK_ID {
            callback(Err(Error::new(ERROR_INVALID_CALLBACK, "")));
            return;
        }
        self.call_socket_method(
            callback,
            socket_manager::ACCEPT,
            (self.callback_id.get(), id, timeout_ms),
        );
    }

    /// `Close`: closes the listening socket `id`.
    pub fn close(&self, id: SocketId, callback: ResponseCallback<BtifStatus>) {
        if self.callback_id.get() == INVALID_CALLBACK_ID {
            callback(Err(Error::new(ERROR_INVALID_CALLBACK, "")));
            return;
        }
        self.call_socket_method(
            callback,
            socket_manager::CLOSE,
            (self.callback_id.get(), id),
        );
    }

    /// `Init`: initializes the manager with the adapter `adapter_index` on the
    /// `service_name` of `bus`.
    ///
    /// The C++ code exports the four callbacks and registers them with the
    /// service. `on_ready` runs when the registration reply arrives. It is set
    /// after the call, as in C++, so a reply that comes at once does not run it.
    /// Nothing is exported if the object proxy or the exported object is
    /// missing, and the `LOG(ERROR)` lines are not written. The export results
    /// are not logged either, as `HandleExported` only logs them.
    pub fn init(
        self: &Rc<Self>,
        bus: Rc<dyn SocketManagerBus<L>>,
        service_name: &str,
        adapter_index: i32,
        version: Version,
        on_ready: Box<dyn FnOnce()>,
    ) {
        *self.bus.borrow_mut() = Some(Rc::clone(&bus));
        *self.service_name.borrow_mut() = service_name.to_string();
        let adapter_path = FlossDBusClient::generate_adapter_path(adapter_index);
        *self.adapter_path.borrow_mut() = ObjectPath::new(adapter_path.value());
        *self.version.borrow_mut() = version;

        if !bus.has_object_proxy(service_name, &adapter_path) {
            return;
        }
        let callbacks_path = ObjectPath::new(EXPORTED_CALLBACKS_PATH);
        let Some(callbacks) = bus.get_exported_object(&callbacks_path) else {
            return;
        };

        // Export the callbacks for the socket manager.
        let interface = socket_manager::CALLBACK_INTERFACE;
        let weak = self.self_weak.clone();
        callbacks.clone().export_method(
            interface,
            socket_manager::ON_INCOMING_SOCKET_READY,
            MethodCallCallback::new(
                move |method_call: &MethodCall<L>, response_sender: ResponseSender<L>| {
                    if let Some(this) = weak.upgrade() {
                        this.on_incoming_socket_ready(method_call, response_sender);
                    }
                },
            ),
            Box::new(|_: &str, _: &str, _: bool| {}),
        );
        let weak = self.self_weak.clone();
        callbacks.clone().export_method(
            interface,
            socket_manager::ON_INCOMING_SOCKET_CLOSED,
            MethodCallCallback::new(
                move |method_call: &MethodCall<L>, response_sender: ResponseSender<L>| {
                    if let Some(this) = weak.upgrade() {
                        this.on_incoming_socket_closed(method_call, response_sender);
                    }
                },
            ),
            Box::new(|_: &str, _: &str, _: bool| {}),
        );
        let weak = self.self_weak.clone();
        callbacks.clone().export_method(
            interface,
            socket_manager::ON_HANDLE_INCOMING_CONNECTION,
            MethodCallCallback::new(
                move |method_call: &MethodCall<L>, response_sender: ResponseSender<L>| {
                    if let Some(this) = weak.upgrade() {
                        this.on_handle_incoming_connection(method_call, response_sender);
                    }
                },
            ),
            Box::new(|_: &str, _: &str, _: bool| {}),
        );
        let weak = self.self_weak.clone();
        callbacks.export_method(
            interface,
            socket_manager::ON_OUTGOING_CONNECTION_RESULT,
            MethodCallCallback::new(
                move |method_call: &MethodCall<L>, response_sender: ResponseSender<L>| {
                    if let Some(this) = weak.upgrade() {
                        this.on_outgoing_connection_result(method_call, response_sender);
                    }
                },
            ),
            Box::new(|_: &str, _: &str, _: bool| {}),
        );

        // Register the callbacks and keep the callback id.
        let mut register_callback =
            MethodCall::<L>::new(SOCKET_MANAGER_INTERFACE, socket_manager::REGISTER_CALLBACK);
        {
            let mut writer = MessageWriter::new(Some(&mut register_callback));
            writer.append_object_path(&callbacks_path);
        }
        let weak = self.self_weak.clone();
        bus.call_method_with_error_response(
            service_name,
            &adapter_path,
            &mut register_callback,
            DBUS_TIMEOUT_MS.load(Ordering::Relaxed),
            Box::new(
                move |response: Option<&Response<L>>, error: Option<&ErrorResponse<L>>| {
                    if let Some(this) = weak.upgrade() {
                        this.complete_register_callback(response, error);
                    }
                },
            ),
        );

        *self.on_ready.borrow_mut() = Some(on_ready);
    }

    /// `CallSocketMethod`: calls `member` on the socket manager with
    /// `callback_id_` and the other arguments. `callback` gets the reply.
    ///
    /// The C++ `CallMethod` fails with `org.chromium.Error.DBus` when there is
    /// no bus, and with "Invalid object proxy" when there is no proxy.
    fn call_socket_method<R: DBusRead + Default + 'static, A: DBusWriteAll>(
        &self,
        callback: ResponseCallback<R>,
        member: &str,
        args: A,
    ) {
        let bus = self.bus.borrow().clone();
        let Some(bus) = bus else {
            callback(Err(Error::new(
                FlossDBusClient::ERROR_DBUS,
                "DBus not initialized",
            )));
            return;
        };
        let service_name = self.service_name.borrow().clone();
        let object_path = ObjectPath::new(self.adapter_path.borrow().value());
        if !bus.has_object_proxy(&service_name, &object_path) {
            callback(Err(Error::new(
                FlossDBusClient::ERROR_DBUS,
                "Invalid object proxy",
            )));
            return;
        }

        let mut method_call = MethodCall::<L>::new(SOCKET_MANAGER_INTERFACE, member);
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            FlossDBusClient::write_all_dbus_params(&mut writer, &args);
        }
        bus.call_method_with_error_response(
            &service_name,
            &object_path,
            &mut method_call,
            DBUS_TIMEOUT_MS.load(Ordering::Relaxed),
            Box::new(
                move |response: Option<&Response<L>>, error: Option<&ErrorResponse<L>>| {
                    FlossDBusClient::default_response_with_callback::<L, R>(
                        callback, response, error,
                    );
                },
            ),
        );
    }

    /// The reply callback of a listen call: `CompleteListen`, bound to the
    /// manager. A `Weak` pointer that has expired drops the callback, as the
    /// C++ `WeakPtr` does.
    fn bind_listen(
        &self,
        callback: ResponseCallback<BtifStatus>,
        ready_cb: ConnectionStateChanged,
        new_connection_cb: ConnectionAccepted,
    ) -> ResponseCallback<SocketResult> {
        let weak = self.self_weak.clone();
        Box::new(move |result: DBusResult<SocketResult>| {
            if let Some(this) = weak.upgrade() {
                this.complete_listen(callback, ready_cb, new_connection_cb, result);
            }
        })
    }

    /// The reply callback of a connect call: `CompleteConnect`, bound to the
    /// manager.
    fn bind_connect(&self, callback: ConnectionCompleted) -> ResponseCallback<SocketResult> {
        let weak = self.self_weak.clone();
        Box::new(move |result: DBusResult<SocketResult>| {
            if let Some(this) = weak.upgrade() {
                this.complete_connect(callback, result);
            }
        })
    }

    /// `CompleteRegisterCallback`: the reply of `RegisterCallback`.
    fn complete_register_callback(
        &self,
        response: Option<&Response<L>>,
        error_response: Option<&ErrorResponse<L>>,
    ) {
        // An error is logged in C++, and nothing else happens.
        if error_response.is_some() {
            return;
        }
        let Some(response) = response else {
            return;
        };
        let mut reader = MessageReader::new(Some(&**response));
        let mut result: u32 = 0;
        if !reader.pop_uint32(&mut result) {
            // LOG(ERROR): no callback id was given.
            return;
        }

        self.callback_id.set(result);

        let on_ready = self.on_ready.borrow_mut().take();
        if let Some(on_ready) = on_ready {
            on_ready();
        }
    }

    /// `CompleteUnregisterCallback`. The C++ code logs a failure as a warning,
    /// and the log is not written here.
    fn complete_unregister_callback(&self, _result: DBusResult<bool>) {}

    /// `CompleteListen`: the reply of a listen call. A socket that is valid is
    /// kept, so that its incoming events reach its callbacks.
    fn complete_listen(
        &self,
        callback: ResponseCallback<BtifStatus>,
        ready_cb: ConnectionStateChanged,
        new_connection_cb: ConnectionAccepted,
        result: DBusResult<SocketResult>,
    ) {
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                callback(Err(error));
                return;
            }
        };

        // The C++ `insert` keeps an entry that is already there.
        if result.id != INVALID_SOCKET_ID {
            self.listening_sockets_to_callbacks
                .borrow_mut()
                .entry(result.id)
                .or_insert((ready_cb, new_connection_cb));
        }

        callback(Ok(result.status));
    }

    /// `CompleteConnect`: the reply of a connect call. A socket that is valid
    /// waits for its outgoing connection result.
    fn complete_connect(&self, callback: ConnectionCompleted, result: DBusResult<SocketResult>) {
        let result = match result {
            Ok(result) => result,
            Err(_) => {
                callback(BtifStatus::FAIL, None);
                return;
            }
        };

        if result.id != INVALID_SOCKET_ID {
            self.connecting_sockets_to_callbacks
                .borrow_mut()
                .entry(result.id)
                .or_insert(callback);
        } else {
            callback(result.status, None);
        }
    }

    /// `OnIncomingSocketReady`: the exported `IncomingSocketReady` method.
    fn on_incoming_socket_ready(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut args = (FlossListeningSocket::default(), BtifStatus::default());
        if !FlossDBusClient::read_all_dbus_params(&mut reader, &mut args) {
            response_sender(Some(
                ErrorResponse::from_method_call(
                    method_call,
                    FlossDBusClient::ERROR_INVALID_PARAMETERS,
                    "",
                )
                .into_response(),
            ));
            return;
        }
        let (socket, status) = args;

        // A known socket runs its ConnectionStateChanged callback. The map is
        // not borrowed while the callback runs.
        let state_changed = self
            .listening_sockets_to_callbacks
            .borrow()
            .get(&socket.id)
            .map(|(state_changed, _)| Rc::clone(state_changed));
        if let Some(state_changed) = state_changed {
            state_changed(ServerSocketState::Ready, socket, status);
        }

        response_sender(Some(Response::from_method_call(method_call)));
    }

    /// `OnIncomingSocketClosed`: the exported `IncomingSocketClosed` method.
    ///
    /// As in the C++ code, the entry stays in the map while its callback runs,
    /// and it is erased after the callback. The callback is cloned out of the
    /// map first, so that the map is not borrowed while it runs.
    fn on_incoming_socket_closed(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut args = (SocketId::default(), BtifStatus::default());
        if !FlossDBusClient::read_all_dbus_params(&mut reader, &mut args) {
            response_sender(Some(
                ErrorResponse::from_method_call(
                    method_call,
                    FlossDBusClient::ERROR_INVALID_PARAMETERS,
                    "",
                )
                .into_response(),
            ));
            return;
        }
        let (id, status) = args;

        let state_changed = self
            .listening_sockets_to_callbacks
            .borrow()
            .get(&id)
            .map(|(state_changed, _)| Rc::clone(state_changed));
        if let Some(state_changed) = state_changed {
            let socket = FlossListeningSocket {
                id,
                ..FlossListeningSocket::default()
            };
            state_changed(ServerSocketState::Closed, socket, status);
            self.listening_sockets_to_callbacks.borrow_mut().remove(&id);
        }

        response_sender(Some(Response::from_method_call(method_call)));
    }

    /// `OnHandleIncomingConnection`: the exported `HandleIncomingConnection`
    /// method. A new connection on a known listening socket is passed on.
    fn on_handle_incoming_connection(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut args = (SocketId::default(), FlossSocket::default());
        if !FlossDBusClient::read_all_dbus_params(&mut reader, &mut args) {
            response_sender(Some(
                ErrorResponse::from_method_call(
                    method_call,
                    FlossDBusClient::ERROR_INVALID_PARAMETERS,
                    "",
                )
                .into_response(),
            ));
            return;
        }
        let (id, socket) = args;

        let accepted = self
            .listening_sockets_to_callbacks
            .borrow()
            .get(&id)
            .map(|(_, accepted)| Rc::clone(accepted));
        if let Some(accepted) = accepted {
            accepted(socket);
        }

        response_sender(Some(Response::from_method_call(method_call)));
    }

    /// `OnOutgoingConnectionResult`: the exported `OutgoingConnectionResult`
    /// method. The pending connection with the id is completed and removed.
    ///
    /// As for [`Self::on_incoming_socket_closed`], the entry is taken out
    /// before the callback runs.
    fn on_outgoing_connection_result(
        &self,
        method_call: &MethodCall<L>,
        response_sender: ResponseSender<L>,
    ) {
        let mut reader = MessageReader::new(Some(&**method_call));
        let mut args = (
            SocketId::default(),
            BtifStatus::default(),
            Option::<FlossSocket>::None,
        );
        if !FlossDBusClient::read_all_dbus_params(&mut reader, &mut args) {
            response_sender(Some(
                ErrorResponse::from_method_call(
                    method_call,
                    FlossDBusClient::ERROR_INVALID_PARAMETERS,
                    "",
                )
                .into_response(),
            ));
            return;
        }
        let (id, status, socket) = args;

        let complete = self
            .connecting_sockets_to_callbacks
            .borrow_mut()
            .remove(&id);
        if let Some(complete) = complete {
            complete(status, socket);
        }

        response_sender(Some(Response::from_method_call(method_call)));
    }
}

impl<L: LibDbus + 'static> Drop for FlossSocketManager<L> {
    /// The C++ destructor unregisters the callback and the exported object.
    /// The reply of the unregister call is bound to a `Weak` pointer that has
    /// expired here, so `complete_unregister_callback` does not run.
    fn drop(&mut self) {
        let callback_id = self.callback_id.get();
        if callback_id != INVALID_CALLBACK_ID {
            let weak = self.self_weak.clone();
            let on_result: ResponseCallback<bool> = Box::new(move |result: DBusResult<bool>| {
                if let Some(this) = weak.upgrade() {
                    this.complete_unregister_callback(result);
                }
            });
            self.call_socket_method(
                on_result,
                socket_manager::UNREGISTER_CALLBACK,
                (callback_id,),
            );
        }
        let bus = self.bus.borrow().clone();
        if let Some(bus) = bus {
            bus.unregister_exported_object(&ObjectPath::new(EXPORTED_CALLBACKS_PATH));
        }
    }
}

// The D-Bus types of the socket manager. The C++ code specializes the
// `FlossDBusClient` readers and writers for these types.

impl DBusType for SocketType {
    fn dbus_type_info() -> DBusTypeInfo {
        DBusTypeInfo {
            dbus_signature: "u".to_string(),
            type_name: "SocketType".to_string(),
        }
    }
}

impl DBusRead for SocketType {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut raw: u32 = 0;
        if !FlossDBusClient::read_dbus_param(reader, &mut raw) {
            return false;
        }
        // The C++ code casts any value. A value that is not a socket type fails
        // the read here.
        match SocketType::from_raw(raw) {
            Some(socket_type) => {
                *value = socket_type;
                true
            }
            None => false,
        }
    }
}

impl DBusWrite for SocketType {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        FlossDBusClient::write_dbus_param(writer, &(*data as u32));
    }
}

impl DBusType for FlossSocket {
    fn dbus_type_info() -> DBusTypeInfo {
        DBusTypeInfo {
            dbus_signature: "a{sv}".to_string(),
            type_name: "FlossSocket".to_string(),
        }
    }
}

/// The key names of a listening socket, `kListeningProp*`.
mod listening_key {
    pub const ID: &str = "id";
    pub const SOCK_TYPE: &str = "sock_type";
    pub const FLAGS: &str = "flags";
    pub const PSM: &str = "psm";
    pub const CHANNEL: &str = "channel";
    pub const NAME: &str = "name";
    pub const UUID: &str = "uuid";
}

/// The key names of a connecting socket, `kConnectingProp*`.
mod connecting_key {
    pub const ID: &str = "id";
    pub const REMOTE_DEVICE: &str = "remote_device";
    pub const SOCK_TYPE: &str = "sock_type";
    pub const FLAGS: &str = "flags";
    pub const FD: &str = "fd";
    pub const PORT: &str = "port";
    pub const UUID: &str = "uuid";
    pub const MAX_RX_SIZE: &str = "max_rx_size";
    pub const MAX_TX_SIZE: &str = "max_tx_size";
}

/// The key names of a socket result, `kResultProp*`.
mod result_key {
    pub const STATUS: &str = "status";
    pub const ID: &str = "id";
}

/// Reads the `a{sv}` dictionary of a socket and calls `read_field` for each
/// entry. `read_field` gets the key and the variant reader, and returns the key
/// that it read, with the result of reading it, or `None` for a key it does not
/// know.
///
/// As in the C++ code, a key that is known is read at each occurrence, and a
/// key that is not known is skipped. A key that is missing makes the read fail.
fn read_socket_dict<L: LibDbus>(
    reader: &mut MessageReader<L>,
    keys: &[&'static str],
    mut read_field: impl FnMut(&str, &mut MessageReader<L>) -> Option<(&'static str, bool)>,
) -> bool {
    let mut array = MessageReader::<L>::new(None);
    if !reader.pop_array(&mut array) {
        return false;
    }

    let mut required: HashMap<&'static str, bool> = keys.iter().map(|key| (*key, false)).collect();
    let mut dict = MessageReader::<L>::new(None);
    while array.pop_dict_entry(&mut dict) {
        let mut key = String::new();
        dict.pop_string(&mut key);
        if let Some((name, found)) = read_field(&key, &mut dict) {
            required.insert(name, found);
        }
    }

    // Make sure all required keys were correctly parsed.
    required.values().all(|found| *found)
}

impl DBusRead for FlossListeningSocket {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        use listening_key as k;
        let keys = [
            k::ID,
            k::SOCK_TYPE,
            k::FLAGS,
            k::PSM,
            k::CHANNEL,
            k::NAME,
            k::UUID,
        ];
        read_socket_dict(reader, &keys, |key, dict| match key {
            k::ID => Some((
                k::ID,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.id),
            )),
            k::SOCK_TYPE => Some((
                k::SOCK_TYPE,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.socket_type),
            )),
            k::FLAGS => Some((
                k::FLAGS,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.flags),
            )),
            k::PSM => Some((
                k::PSM,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.psm),
            )),
            k::CHANNEL => Some((
                k::CHANNEL,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.channel),
            )),
            k::NAME => Some((
                k::NAME,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.name),
            )),
            k::UUID => Some((
                k::UUID,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.uuid),
            )),
            _ => None,
        })
    }
}

impl DBusWrite for FlossListeningSocket {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        use listening_key as k;
        let mut array = MessageWriter::<L>::new(None);
        writer.open_array("{sv}", &mut array);
        FlossDBusClient::write_dict_entry(&mut array, k::ID, &data.id);
        FlossDBusClient::write_dict_entry(&mut array, k::SOCK_TYPE, &data.socket_type);
        FlossDBusClient::write_dict_entry(&mut array, k::FLAGS, &data.flags);
        FlossDBusClient::write_dict_entry(&mut array, k::PSM, &data.psm);
        FlossDBusClient::write_dict_entry(&mut array, k::CHANNEL, &data.channel);
        FlossDBusClient::write_dict_entry(&mut array, k::NAME, &data.name);
        FlossDBusClient::write_dict_entry(&mut array, k::UUID, &data.uuid);
        writer.close_container(&mut array);
    }
}

impl DBusRead for FlossSocket {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        use connecting_key as k;
        let keys = [
            k::ID,
            k::REMOTE_DEVICE,
            k::SOCK_TYPE,
            k::FLAGS,
            k::FD,
            k::PORT,
            k::UUID,
            k::MAX_RX_SIZE,
            k::MAX_TX_SIZE,
        ];
        read_socket_dict(reader, &keys, |key, dict| match key {
            k::ID => Some((
                k::ID,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.id),
            )),
            k::REMOTE_DEVICE => Some((
                k::REMOTE_DEVICE,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.remote_device),
            )),
            k::SOCK_TYPE => Some((
                k::SOCK_TYPE,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.socket_type),
            )),
            k::FLAGS => Some((
                k::FLAGS,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.flags),
            )),
            k::FD => Some((
                k::FD,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.fd),
            )),
            k::PORT => Some((
                k::PORT,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.port),
            )),
            k::UUID => Some((
                k::UUID,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.uuid),
            )),
            k::MAX_RX_SIZE => Some((
                k::MAX_RX_SIZE,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.max_rx_size),
            )),
            k::MAX_TX_SIZE => Some((
                k::MAX_TX_SIZE,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.max_tx_size),
            )),
            _ => None,
        })
    }
}

impl DBusWrite for FlossSocket {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        use connecting_key as k;
        let mut array = MessageWriter::<L>::new(None);
        writer.open_array("{sv}", &mut array);
        FlossDBusClient::write_dict_entry(&mut array, k::ID, &data.id);
        FlossDBusClient::write_dict_entry(&mut array, k::REMOTE_DEVICE, &data.remote_device);
        FlossDBusClient::write_dict_entry(&mut array, k::SOCK_TYPE, &data.socket_type);
        FlossDBusClient::write_dict_entry(&mut array, k::FLAGS, &data.flags);
        FlossDBusClient::write_dict_entry(&mut array, k::FD, &data.fd);
        FlossDBusClient::write_dict_entry(&mut array, k::PORT, &data.port);
        FlossDBusClient::write_dict_entry(&mut array, k::UUID, &data.uuid);
        FlossDBusClient::write_dict_entry(&mut array, k::MAX_RX_SIZE, &data.max_rx_size);
        FlossDBusClient::write_dict_entry(&mut array, k::MAX_TX_SIZE, &data.max_tx_size);
        writer.close_container(&mut array);
    }
}

impl DBusRead for SocketResult {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        use result_key as k;
        let keys = [k::STATUS, k::ID];
        read_socket_dict(reader, &keys, |key, dict| match key {
            k::STATUS => Some((
                k::STATUS,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.status),
            )),
            k::ID => Some((
                k::ID,
                FlossDBusClient::read_dbus_param_from_variant(dict, &mut value.id),
            )),
            _ => None,
        })
    }
}

impl DBusWrite for SocketResult {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        use result_key as k;
        let mut array = MessageWriter::<L>::new(None);
        writer.open_array("{sv}", &mut array);
        FlossDBusClient::write_dict_entry(&mut array, k::STATUS, &data.status.0);
        FlossDBusClient::write_dict_entry(&mut array, k::ID, &data.id);
        writer.close_container(&mut array);
    }
}

#[cfg(test)]
mod tests;
