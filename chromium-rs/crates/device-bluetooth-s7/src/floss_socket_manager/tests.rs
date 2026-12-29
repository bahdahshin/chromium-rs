// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_socket_manager_unittest.cc`.
//!
//! The C++ test uses a mock bus, mock object proxy and mock exported object.
//! Here [`FakeBus`] is the bus: it records the method calls, answers them at
//! once, as the C++ handlers do, and keeps the exported callbacks by name. The
//! LibDbus messages are the in-memory ones of `test_support`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dbus_s1::exported_object::{MethodCallCallback, OnExportedCallback, ResponseSender};
use dbus_s1::message::{
    ErrorResponse, MessageReader, MessageType, MessageWriter, MethodCall, Response,
};
use dbus_s1::object_path::ObjectPath;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::floss::version::get_maximal_supported_version;
use device_bluetooth_s3::exported_callback_manager::{ExportCallbackBus, ExportMethodTarget};
use device_bluetooth_s3::floss_dbus_client::{
    socket_manager, BtifStatus, DBusResult, DBusWriteAll, FlossDBusClient, FlossDeviceId,
    ResponseCallback, SOCKET_MANAGER_INTERFACE,
};

use super::{
    CallbackId, ConnectionAccepted, ConnectionStateChanged, FlossListeningSocket, FlossSocket,
    FlossSocketManager, Security, ServerSocketState, SocketId, SocketManagerBus, SocketResult,
    EXPORTED_CALLBACKS_PATH,
};
use crate::test_support::FakeLib;

/// The adapter of the test, `adapter_index_`.
const ADAPTER_INDEX: i32 = 2;

/// The psm of the connect tests.
const PSM: i32 = 42;

/// The exported callbacks of the bus: the names of the exported methods.
#[derive(Default)]
struct FakeExportedObject {
    exports: RefCell<Vec<String>>,
}

impl ExportMethodTarget<FakeLib> for FakeExportedObject {
    fn export_method(
        self: Rc<Self>,
        interface_name: &str,
        method_name: &str,
        _method_call_callback: MethodCallCallback<FakeLib>,
        _on_exported_callback: OnExportedCallback,
    ) {
        self.exports
            .borrow_mut()
            .push(format!("{interface_name}.{method_name}"));
    }
}

/// The bus of the tests. Each method call gets a reply at once.
struct FakeBus {
    exported_object: Rc<FakeExportedObject>,
    /// The paths that were unregistered.
    unregistered_paths: RefCell<Vec<String>>,
    /// The member names of the method calls, in order.
    methods: RefCell<Vec<String>>,
    /// The ids of the `UnregisterCallback` calls.
    unregister_callback_args: RefCell<Vec<CallbackId>>,
    /// `callback_id_ctr_`: the next callback id that `RegisterCallback` gives.
    callback_id_ctr: Cell<CallbackId>,
    /// `socket_id_ctr_`: the next socket id that a socket call gives.
    socket_id_ctr: Cell<SocketId>,
}

impl FakeBus {
    fn new() -> Self {
        Self {
            exported_object: Rc::new(FakeExportedObject::default()),
            unregistered_paths: RefCell::new(Vec::new()),
            methods: RefCell::new(Vec::new()),
            unregister_callback_args: RefCell::new(Vec::new()),
            callback_id_ctr: Cell::new(1),
            socket_id_ctr: Cell::new(1),
        }
    }

    /// The member name of the last method call, or an empty string.
    fn last_method(&self) -> String {
        self.methods.borrow().last().cloned().unwrap_or_default()
    }
}

impl ExportCallbackBus<FakeLib> for FakeBus {
    fn get_exported_object(
        &self,
        _object_path: &ObjectPath,
    ) -> Option<Rc<dyn ExportMethodTarget<FakeLib>>> {
        Some(self.exported_object.clone())
    }

    fn unregister_exported_object(&self, object_path: &ObjectPath) {
        self.unregistered_paths
            .borrow_mut()
            .push(object_path.value().to_string());
    }
}

/// A reply message that `write` fills in.
fn reply(write: impl FnOnce(&mut MessageWriter<FakeLib>)) -> Box<Response<FakeLib>> {
    let mut response = Response::<FakeLib>::create_empty();
    {
        let mut writer = MessageWriter::new(Some(&mut **response));
        write(&mut writer);
    }
    response
}

impl SocketManagerBus<FakeLib> for FakeBus {
    fn has_object_proxy(&self, _service_name: &str, _object_path: &ObjectPath) -> bool {
        true
    }

    fn call_method_with_error_response(
        &self,
        _service_name: &str,
        _object_path: &ObjectPath,
        method_call: &mut MethodCall<FakeLib>,
        _timeout_ms: i32,
        callback: Box<dyn FnOnce(Option<&Response<FakeLib>>, Option<&ErrorResponse<FakeLib>>)>,
    ) {
        let member = method_call.get_member();
        self.methods.borrow_mut().push(member.clone());
        match member.as_str() {
            socket_manager::REGISTER_CALLBACK => {
                // HandleRegisterCallback: the reply is the callback id.
                let id = self.callback_id_ctr.get();
                self.callback_id_ctr.set(id + 1);
                let response =
                    reply(|writer| FlossDBusClient::write_all_dbus_params(writer, &(id,)));
                callback(Some(&*response), None);
            }
            socket_manager::UNREGISTER_CALLBACK => {
                // One parameter, the callback id, and no more data. The C++
                // mock does not reply, so the callback is dropped here.
                let mut reader = MessageReader::new(Some(&**method_call));
                let mut args = (0u32,);
                assert!(FlossDBusClient::read_all_dbus_params(
                    &mut reader,
                    &mut args
                ));
                assert!(!reader.has_more_data());
                self.unregister_callback_args.borrow_mut().push(args.0);
            }
            socket_manager::ACCEPT | socket_manager::CLOSE => {
                // HandleReturnSuccess.
                let status = BtifStatus::SUCCESS;
                let response =
                    reply(|writer| FlossDBusClient::write_all_dbus_params(writer, &(status,)));
                callback(Some(&*response), None);
            }
            _ => {
                // HandleReturnSocketResult: every socket call gets a new id.
                let id = self.socket_id_ctr.get();
                self.socket_id_ctr.set(id + 1);
                let result = SocketResult {
                    status: BtifStatus::SUCCESS,
                    id,
                };
                let response =
                    reply(|writer| FlossDBusClient::write_all_dbus_params(writer, &(result,)));
                callback(Some(&*response), None);
            }
        }
    }
}

/// `ExpectNormalResponse`: the reply is not an error.
fn normal_response() -> ResponseSender<FakeLib> {
    Box::new(|response: Option<Box<Response<FakeLib>>>| match response {
        Some(response) => {
            assert_ne!(response.get_message_type(), MessageType::MessageError);
        }
        None => panic!("the exported method got no reply"),
    })
}

/// The state that the callbacks of a test record: `last_state_`,
/// `last_server_socket_`, `last_status_` and `last_incoming_socket_`.
#[derive(Default)]
struct Recorded {
    last_state: Option<ServerSocketState>,
    last_server_socket: FlossListeningSocket,
    last_status: BtifStatus,
    last_incoming_socket: FlossSocket,
}

/// `SockStatusCb`: an error is recorded as a failure.
fn status_callback(rec: &Rc<RefCell<Recorded>>) -> ResponseCallback<BtifStatus> {
    let rec = Rc::clone(rec);
    Box::new(move |result: DBusResult<BtifStatus>| {
        rec.borrow_mut().last_status = match result {
            Ok(status) => status,
            Err(_) => BtifStatus::FAIL,
        };
    })
}

/// `SockConnectionStateChanged`.
fn state_changed(rec: &Rc<RefCell<Recorded>>) -> ConnectionStateChanged {
    let rec = Rc::clone(rec);
    Rc::new(
        move |state: ServerSocketState, socket: FlossListeningSocket, status: BtifStatus| {
            let mut recorded = rec.borrow_mut();
            recorded.last_state = Some(state);
            recorded.last_server_socket = socket;
            recorded.last_status = status;
        },
    )
}

/// `SockConnectionAccepted`.
fn connection_accepted(rec: &Rc<RefCell<Recorded>>) -> ConnectionAccepted {
    let rec = Rc::clone(rec);
    Rc::new(move |socket: FlossSocket| {
        rec.borrow_mut().last_incoming_socket = socket;
    })
}

/// The fixture: a manager, its bus and the recorded callbacks.
struct Fixture {
    manager: Rc<FlossSocketManager<FakeLib>>,
    bus: Rc<FakeBus>,
    /// `serial_`: the serial of the incoming method calls.
    serial: Cell<u32>,
    rec: Rc<RefCell<Recorded>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            manager: FlossSocketManager::<FakeLib>::create(),
            bus: Rc::new(FakeBus::new()),
            serial: Cell::new(1),
            rec: Rc::new(RefCell::new(Recorded::default())),
        }
    }

    /// `Init()`. The mock exports four callbacks, and the register call is
    /// the only one that is made.
    fn init(&self) {
        self.manager.init(
            self.bus.clone(),
            SOCKET_MANAGER_INTERFACE,
            ADAPTER_INDEX,
            get_maximal_supported_version(),
            Box::new(|| {}),
        );
        assert_eq!(
            vec![
                "org.chromium.bluetooth.SocketManagerCallback.OnIncomingSocketReady".to_string(),
                "org.chromium.bluetooth.SocketManagerCallback.OnIncomingSocketClosed".to_string(),
                "org.chromium.bluetooth.SocketManagerCallback.OnHandleIncomingConnection"
                    .to_string(),
                "org.chromium.bluetooth.SocketManagerCallback.OnOutgoingConnectionResult"
                    .to_string(),
            ],
            *self.bus.exported_object.exports.borrow()
        );
        assert_eq!(socket_manager::REGISTER_CALLBACK, self.bus.last_method());
    }

    /// `SetupListeningSocket()`: listens on an RFCOMM socket, so that its
    /// callbacks are kept under the socket id.
    fn setup_listening_socket(&self) {
        self.manager.listen_using_rfcomm(
            "Foo",
            &BluetoothUuid::new("F00D"),
            Security::Secure,
            status_callback(&self.rec),
            state_changed(&self.rec),
            connection_accepted(&self.rec),
        );
        assert_eq!(
            socket_manager::LISTEN_USING_RFCOMM_WITH_SERVICE_RECORD,
            self.bus.last_method()
        );
    }

    /// An incoming method call with the arguments `args`, and the next serial.
    fn incoming_call<A: DBusWriteAll>(&self, member: &str, args: &A) -> MethodCall<FakeLib> {
        let mut method_call =
            MethodCall::<FakeLib>::new(socket_manager::CALLBACK_INTERFACE, member);
        method_call.set_serial(self.serial.get());
        self.serial.set(self.serial.get() + 1);
        {
            let mut writer = MessageWriter::new(Some(&mut method_call));
            FlossDBusClient::write_all_dbus_params(&mut writer, args);
        }
        method_call
    }

    fn send_outgoing_connection_result(
        &self,
        id: SocketId,
        status: BtifStatus,
        socket: Option<FlossSocket>,
        response: ResponseSender<FakeLib>,
    ) {
        let method_call = self.incoming_call(
            socket_manager::ON_OUTGOING_CONNECTION_RESULT,
            &(id, status, socket),
        );
        self.manager
            .on_outgoing_connection_result(&method_call, response);
    }

    fn send_incoming_socket_ready(
        &self,
        server_socket: &FlossListeningSocket,
        status: BtifStatus,
        response: ResponseSender<FakeLib>,
    ) {
        let method_call = self.incoming_call(
            socket_manager::ON_INCOMING_SOCKET_READY,
            &(server_socket.clone(), status),
        );
        self.manager
            .on_incoming_socket_ready(&method_call, response);
    }

    fn send_incoming_socket_closed(
        &self,
        id: SocketId,
        status: BtifStatus,
        response: ResponseSender<FakeLib>,
    ) {
        // The C++ test sends this with the name of the ready callback. The
        // handler does not check the name, so the same name is used here.
        let method_call =
            self.incoming_call(socket_manager::ON_INCOMING_SOCKET_READY, &(id, status));
        self.manager
            .on_incoming_socket_closed(&method_call, response);
    }

    fn send_incoming_connection(
        &self,
        id: SocketId,
        socket: FlossSocket,
        response: ResponseSender<FakeLib>,
    ) {
        // As above, the C++ test uses the ready callback's name.
        let method_call =
            self.incoming_call(socket_manager::ON_INCOMING_SOCKET_READY, &(id, socket));
        self.manager
            .on_handle_incoming_connection(&method_call, response);
    }

    /// `TearDown()`: the manager is destroyed, and the callback is unregistered
    /// with the id of the last registration, and the exported object is
    /// unregistered.
    fn finish(self) {
        let expected = self.bus.callback_id_ctr.get() - 1;
        let Fixture { manager, bus, .. } = self;
        drop(manager);
        assert_eq!(vec![expected], *bus.unregister_callback_args.borrow());
        assert_eq!(
            vec![EXPORTED_CALLBACKS_PATH.to_string()],
            *bus.unregistered_paths.borrow()
        );
    }
}

fn set_status(rec: &Rc<RefCell<Recorded>>, status: BtifStatus) {
    rec.borrow_mut().last_status = status;
}

fn last_status(rec: &Rc<RefCell<Recorded>>) -> BtifStatus {
    rec.borrow().last_status
}

// Tests for good path

#[test]
fn listen_on_sockets() {
    let f = Fixture::new();
    f.init();

    let l2cap_apis = [
        (
            socket_manager::LISTEN_USING_INSECURE_L2CAP_CHANNEL,
            Security::Insecure,
        ),
        (socket_manager::LISTEN_USING_L2CAP_CHANNEL, Security::Secure),
    ];
    let l2cap_le_apis = [
        (
            socket_manager::LISTEN_USING_INSECURE_L2CAP_LE_CHANNEL,
            Security::Insecure,
        ),
        (
            socket_manager::LISTEN_USING_L2CAP_LE_CHANNEL,
            Security::Secure,
        ),
    ];
    let rfcomm_apis = [
        (
            socket_manager::LISTEN_USING_INSECURE_RFCOMM_WITH_SERVICE_RECORD,
            Security::Insecure,
        ),
        (
            socket_manager::LISTEN_USING_RFCOMM_WITH_SERVICE_RECORD,
            Security::Secure,
        ),
    ];

    // Exercise all security paths.
    for (method, security) in l2cap_apis {
        set_status(&f.rec, BtifStatus::NOT_READY);
        f.manager.listen_using_l2cap(
            security,
            status_callback(&f.rec),
            state_changed(&f.rec),
            connection_accepted(&f.rec),
        );
        assert_eq!(method, f.bus.last_method());
        assert_eq!(BtifStatus::SUCCESS, last_status(&f.rec));
    }
    for (method, security) in l2cap_le_apis {
        set_status(&f.rec, BtifStatus::NOT_READY);
        f.manager.listen_using_l2cap_le(
            security,
            status_callback(&f.rec),
            state_changed(&f.rec),
            connection_accepted(&f.rec),
        );
        assert_eq!(method, f.bus.last_method());
        assert_eq!(BtifStatus::SUCCESS, last_status(&f.rec));
    }
    for (method, security) in rfcomm_apis {
        set_status(&f.rec, BtifStatus::NOT_READY);
        f.manager.listen_using_rfcomm(
            "Foo",
            &BluetoothUuid::default(),
            security,
            status_callback(&f.rec),
            state_changed(&f.rec),
            connection_accepted(&f.rec),
        );
        assert_eq!(method, f.bus.last_method());
        assert_eq!(BtifStatus::SUCCESS, last_status(&f.rec));
    }
    f.finish();
}

#[test]
fn connect_to_sockets() {
    let f = Fixture::new();
    f.init();

    let l2cap_apis = [
        (
            socket_manager::CREATE_INSECURE_L2CAP_CHANNEL,
            Security::Insecure,
        ),
        (socket_manager::CREATE_L2CAP_CHANNEL, Security::Secure),
    ];
    let l2cap_le_apis = [
        (
            socket_manager::CREATE_INSECURE_L2CAP_LE_CHANNEL,
            Security::Insecure,
        ),
        (socket_manager::CREATE_L2CAP_LE_CHANNEL, Security::Secure),
    ];
    let rfcomm_apis = [
        (
            socket_manager::CREATE_INSECURE_RFCOMM_SOCKET_TO_SERVICE_RECORD,
            Security::Insecure,
        ),
        (
            socket_manager::CREATE_RFCOMM_SOCKET_TO_SERVICE_RECORD,
            Security::Secure,
        ),
    ];
    let remote_device = FlossDeviceId {
        address: "00:11:22:33:44:55".to_string(),
        name: "Remote device".to_string(),
    };
    let uuid = BluetoothUuid::new("f0de");

    /// What the completion callback of a connect call records.
    #[derive(Default)]
    struct Completed {
        completed: bool,
        status: BtifStatus,
        psm: i32,
        uuid: Option<BluetoothUuid>,
    }

    for (method, security) in l2cap_apis {
        let done = Rc::new(RefCell::new(Completed {
            status: BtifStatus::NOT_READY,
            psm: -1,
            ..Completed::default()
        }));
        let recorder = Rc::clone(&done);
        f.manager.connect_using_l2cap(
            &remote_device,
            PSM,
            security,
            Box::new(move |status: BtifStatus, socket: Option<FlossSocket>| {
                let mut done = recorder.borrow_mut();
                done.completed = true;
                done.status = status;
                if let Some(socket) = socket {
                    done.psm = socket.port;
                }
            }),
        );
        assert_eq!(method, f.bus.last_method());
        // The status is not updated yet: the callback runs after the
        // outgoing connection result.
        assert!(!done.borrow().completed);
        assert_eq!(BtifStatus::NOT_READY, done.borrow().status);

        let id = f.bus.socket_id_ctr.get() - 1;
        let socket = FlossSocket {
            id,
            port: PSM,
            ..FlossSocket::default()
        };
        f.send_outgoing_connection_result(id, BtifStatus::SUCCESS, Some(socket), normal_response());
        assert!(done.borrow().completed);
        assert_eq!(BtifStatus::SUCCESS, done.borrow().status);
        assert_eq!(PSM, done.borrow().psm);
    }

    for (method, security) in l2cap_le_apis {
        let done = Rc::new(RefCell::new(Completed {
            status: BtifStatus::NOT_READY,
            psm: -1,
            ..Completed::default()
        }));
        let recorder = Rc::clone(&done);
        f.manager.connect_using_l2cap_le(
            &remote_device,
            PSM,
            security,
            Box::new(move |status: BtifStatus, socket: Option<FlossSocket>| {
                let mut done = recorder.borrow_mut();
                done.completed = true;
                done.status = status;
                if let Some(socket) = socket {
                    done.psm = socket.port;
                }
            }),
        );
        assert_eq!(method, f.bus.last_method());
        assert!(!done.borrow().completed);
        assert_eq!(BtifStatus::NOT_READY, done.borrow().status);

        let id = f.bus.socket_id_ctr.get() - 1;
        let socket = FlossSocket {
            id,
            port: PSM,
            ..FlossSocket::default()
        };
        f.send_outgoing_connection_result(id, BtifStatus::SUCCESS, Some(socket), normal_response());
        assert!(done.borrow().completed);
        assert_eq!(BtifStatus::SUCCESS, done.borrow().status);
        assert_eq!(PSM, done.borrow().psm);
    }

    for (method, security) in rfcomm_apis {
        let done = Rc::new(RefCell::new(Completed {
            status: BtifStatus::NOT_READY,
            ..Completed::default()
        }));
        let recorder = Rc::clone(&done);
        f.manager.connect_using_rfcomm(
            &remote_device,
            &uuid,
            security,
            Box::new(move |status: BtifStatus, socket: Option<FlossSocket>| {
                let mut done = recorder.borrow_mut();
                done.completed = true;
                done.status = status;
                if let Some(socket) = socket {
                    done.uuid = socket.uuid;
                }
            }),
        );
        assert_eq!(method, f.bus.last_method());
        assert!(!done.borrow().completed);
        assert_eq!(BtifStatus::NOT_READY, done.borrow().status);

        let id = f.bus.socket_id_ctr.get() - 1;
        let socket = FlossSocket {
            id,
            uuid: Some(uuid.clone()),
            ..FlossSocket::default()
        };
        f.send_outgoing_connection_result(id, BtifStatus::SUCCESS, Some(socket), normal_response());
        assert!(done.borrow().completed);
        assert_eq!(BtifStatus::SUCCESS, done.borrow().status);
        let found = done.borrow().uuid.clone().unwrap_or_default();
        assert_eq!(uuid.canonical_value(), found.canonical_value());
    }
    f.finish();
}

// Really basic calls to accept and close
#[test]
fn accept_and_close_connection() {
    let f = Fixture::new();
    f.init();

    set_status(&f.rec, BtifStatus::NOT_READY);
    f.manager
        .accept(f.bus.socket_id_ctr.get(), Some(42), status_callback(&f.rec));
    assert_eq!(socket_manager::ACCEPT, f.bus.last_method());
    assert_eq!(BtifStatus::SUCCESS, last_status(&f.rec));

    set_status(&f.rec, BtifStatus::NOT_READY);
    f.manager
        .close(f.bus.socket_id_ctr.get(), status_callback(&f.rec));
    assert_eq!(socket_manager::CLOSE, f.bus.last_method());
    assert_eq!(BtifStatus::SUCCESS, last_status(&f.rec));
    f.finish();
}

// Handle state changes from calling accept and close.
#[test]
fn incoming_state_changes() {
    let f = Fixture::new();
    f.init();
    f.setup_listening_socket();

    // With a bad id, callbacks will never be dispatched.
    let bad_socket = FlossListeningSocket {
        id: 123456789,
        ..FlossListeningSocket::default()
    };
    // Good id is the last socket ctr we used.
    let good_socket = FlossListeningSocket {
        id: f.bus.socket_id_ctr.get() - 1,
        name: Some("Foo".to_string()),
        uuid: Some(BluetoothUuid::new("F00D")),
        ..FlossListeningSocket::default()
    };

    // Empty out the last seen status and socket.
    set_status(&f.rec, BtifStatus::NOT_READY);
    {
        let mut recorded = f.rec.borrow_mut();
        recorded.last_server_socket = FlossListeningSocket::default();
        recorded.last_state = Some(ServerSocketState::Closed);
    }
    assert!(!f.rec.borrow().last_server_socket.is_valid());

    // Send an invalid update. Should result in no callbacks being called.
    f.send_incoming_socket_ready(&bad_socket, BtifStatus::SUCCESS, normal_response());
    assert_eq!(BtifStatus::NOT_READY, last_status(&f.rec));
    assert!(!f.rec.borrow().last_server_socket.is_valid());

    // Send a successful ready to a valid socket.
    f.send_incoming_socket_ready(&good_socket, BtifStatus::SUCCESS, normal_response());
    assert_eq!(BtifStatus::SUCCESS, last_status(&f.rec));
    assert_eq!(Some(ServerSocketState::Ready), f.rec.borrow().last_state);
    assert!(f.rec.borrow().last_server_socket.is_valid());

    // Empty out the last seen status and socket.
    set_status(&f.rec, BtifStatus::NOT_READY);
    f.rec.borrow_mut().last_server_socket = FlossListeningSocket::default();

    // Send an invalid update. Should result in no callbacks being called.
    f.send_incoming_socket_closed(bad_socket.id, BtifStatus::SUCCESS, normal_response());
    assert_eq!(BtifStatus::NOT_READY, last_status(&f.rec));
    assert!(!f.rec.borrow().last_server_socket.is_valid());

    // Send a successful close to a valid socket.
    f.send_incoming_socket_closed(good_socket.id, BtifStatus::SUCCESS, normal_response());
    assert_eq!(BtifStatus::SUCCESS, last_status(&f.rec));
    assert_eq!(good_socket.id, f.rec.borrow().last_server_socket.id);
    assert_eq!(Some(ServerSocketState::Closed), f.rec.borrow().last_state);

    // Try sending a ready to the same socket and nothing should happen.
    set_status(&f.rec, BtifStatus::NOT_READY);
    f.send_incoming_socket_ready(&good_socket, BtifStatus::SUCCESS, normal_response());
    assert_eq!(BtifStatus::NOT_READY, last_status(&f.rec));
    f.finish();
}

// The entry of a closed listening socket is still in the map while its
// ConnectionStateChanged callback runs, and it is erased after the callback.
#[test]
fn closed_callback_runs_while_the_entry_is_kept() {
    let f = Fixture::new();
    f.init();

    let seen: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(Vec::new()));
    let manager = Rc::downgrade(&f.manager);
    let observed = Rc::clone(&seen);
    let closed_cb: ConnectionStateChanged = Rc::new(
        move |state: ServerSocketState, socket: FlossListeningSocket, _status: BtifStatus| {
            if state == ServerSocketState::Closed {
                let kept = manager.upgrade().is_some_and(|this| {
                    this.listening_sockets_to_callbacks
                        .borrow()
                        .contains_key(&socket.id)
                });
                observed.borrow_mut().push(kept);
            }
        },
    );
    f.manager.listen_using_rfcomm(
        "Foo",
        &BluetoothUuid::new("F00D"),
        Security::Secure,
        status_callback(&f.rec),
        closed_cb,
        connection_accepted(&f.rec),
    );
    let id = f.bus.socket_id_ctr.get() - 1;

    f.send_incoming_socket_closed(id, BtifStatus::SUCCESS, normal_response());
    assert_eq!(vec![true], *seen.borrow());
    assert!(!f
        .manager
        .listening_sockets_to_callbacks
        .borrow()
        .contains_key(&id));
    f.finish();
}

// Handle incoming socket connections.
#[test]
fn incoming_connections() {
    let f = Fixture::new();
    f.init();
    f.setup_listening_socket();

    // Good id is the last socket ctr we used.
    let good_id = f.bus.socket_id_ctr.get() - 1;

    assert!(!f.rec.borrow().last_incoming_socket.is_valid());

    // With a bad id, callbacks will never be dispatched.
    f.send_incoming_connection(
        123456789,
        FlossSocket {
            id: 123456789,
            ..FlossSocket::default()
        },
        normal_response(),
    );
    assert!(!f.rec.borrow().last_incoming_socket.is_valid());

    f.send_incoming_connection(
        good_id,
        FlossSocket {
            id: good_id,
            ..FlossSocket::default()
        },
        normal_response(),
    );
    assert!(f.rec.borrow().last_incoming_socket.is_valid());
    assert_eq!(good_id, f.rec.borrow().last_incoming_socket.id);
    f.finish();
}

#[test]
fn raw_floss_flags_from_bluetooth_flags() {
    // No flag is set when none is given.
    assert_eq!(
        0,
        FlossSocketManager::<FakeLib>::get_raw_floss_flags_from_bluetooth_flags(
            false, false, false, false, false
        )
    );
    // Each flag sets its own bit.
    assert_eq!(
        1 << 0,
        FlossSocketManager::<FakeLib>::get_raw_floss_flags_from_bluetooth_flags(
            true, false, false, false, false
        )
    );
    assert_eq!(
        (1 << 1) | (1 << 3),
        FlossSocketManager::<FakeLib>::get_raw_floss_flags_from_bluetooth_flags(
            false, true, true, false, false
        )
    );
    assert_eq!(
        (1 << 4) | (1 << 2),
        FlossSocketManager::<FakeLib>::get_raw_floss_flags_from_bluetooth_flags(
            false, false, false, true, true
        )
    );
}
