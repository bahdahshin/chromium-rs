// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`FidoHidDevice`], ported from
//! `device/fido/hid/fido_hid_device_unittest.cc`.
//!
//! The C++ tests script a `MockFidoHidConnection` with gmock expectations, a
//! `FakeFidoHidManager` and mock time. Here the expectations are two queues of
//! steps: one for the reads and one for the writes of the connection. Each read
//! or write takes the next step of its queue, and a step that is missing fails
//! the test, as an unexpected gmock call does. The mojo calls of the HID manager
//! and the connection are posted to a [`TaskQueue`], as in C++, and the time of
//! the queue is mock time.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{self, PendingRemote, Receiver, Remote};
use chromium_mojom::services::device::public::mojom::hid as mojom;
use crypto_s1::reference::ReferencePrimitives;
use device_fido_s1::fido_constants::{
    CtapDeviceResponseCode, FidoHidDeviceCommand, DEVICE_TIMEOUT, HID_MAX_MESSAGE_SIZE,
    HID_MAX_PACKET_SIZE,
};
use device_fido_s1::fido_types::ProtocolVersion;
use device_fido_s3::fido_hid_message::FidoHidMessage;
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s6::ctap_get_assertion_request::CtapGetAssertionRequest;
use device_fido_s8::ctap2_device_operation::Ctap2DeviceOperation;
use device_fido_s8::device_operation::GenericDeviceOperation;
use device_fido_s8::fido_device::{CancelToken, FidoDevice, State};
use third_party_api::crypto::SecureRandom;

use super::{FidoHidDevice, PendingTransaction};

/// The operation of the tests: a GetAssertion on the device.
type GetAssertionOperation =
    Ctap2DeviceOperation<CtapGetAssertionRequest, AuthenticatorGetAssertionResponse>;

/// The `kChannelId` of the tests.
const CHANNEL_ID: [u8; 4] = [0x01, 0x02, 0x03, 0x04];

/// The usage page that the tests filter for: `0xf1d0`, the FIDO usage page.
const FIDO_USAGE_PAGE: u16 = 0xf1d0;

/// The longest that the mock time is moved while waiting for a task.
const WAIT_STEP: TimeDelta = TimeDelta::from_millis(1);

/// The number of steps after which a wait gives up.
const WAIT_STEPS: usize = 200_000;

/// HID_MSG(83), followed by payload length(000b), followed by response data
/// "MOCK_DATA", followed by APDU SW_NO_ERROR response code(9000).
const U2F_MOCK_RESPONSE_MESSAGE: [u8; 14] = [
    0x83, 0x00, 0x0b, 0x4d, 0x4f, 0x43, 0x4b, 0x5f, 0x44, 0x41, 0x54, 0x41, 0x90, 0x00,
];

/// HID_WINK(0x08), followed by payload length(0).
const U2F_WINK_RESPONSE_MESSAGE: [u8; 2] = [0x08, 0x00];

/// APDU encoded success response with data "MOCK_DATA" followed by a SW_NO_ERROR
/// APDU response code(9000).
const U2F_MOCK_RESPONSE_DATA: [u8; 11] = [
    0x4d, 0x4f, 0x43, 0x4b, 0x5f, 0x44, 0x41, 0x54, 0x41, 0x90, 0x00,
];

/// HID_ERROR(BF), followed by payload length(0001), followed by kInvalidCommand(01).
const HID_UNKNOWN_COMMAND_ERROR: [u8; 4] = [0xBF, 0x00, 0x01, 0x01];

/// HID_ERROR(7F), followed by payload length(0001), followed by kUnknown(7F).
const HID_UNKNOWN_TRANSPORT_ERROR: [u8; 4] = [0x7F, 0x00, 0x01, 0x7F];

/// CTAPHID_ERROR, followed by payload length(0001), followed by ERR_CHANNEL_BUSY.
const U2F_CHANNEL_BUSY_RESPONSE: [u8; 4] = [0xBF, 0x00, 0x01, 0x06];

/// CTAPHID_CBOR, followed by a one byte payload, CTAP2_ERR_KEEPALIVE_CANCEL.
const CANCEL_RESPONSE: [u8; 4] = [0x90, 0x00, 0x01, 0x2d];

/// HID_KEEP_ALIVE(bb), followed by payload length(0001), followed by the
/// status processing(01) byte.
const KEEP_ALIVE_RESPONSE_SUFFIX: [u8; 4] = [0xbb, 0x00, 0x01, 0x01];

/// 4 byte broadcast channel id(ffffffff), followed by an HID_INIT command(86),
/// followed by a fixed size payload length(11).
const INIT_RESPONSE_PREFIX: [u8; 7] = [0xff, 0xff, 0xff, 0xff, 0x86, 0x00, 0x11];

/// `kTestAuthenticatorGetInfoResponse` of `device/fido/fido_test_data.h`.
const TEST_AUTHENTICATOR_GET_INFO_RESPONSE: [u8; 94] = [
    0x00, 0xA6, 0x01, 0x82, 0x68, 0x46, 0x49, 0x44, 0x4F, 0x5F, 0x32, 0x5F, 0x30, 0x66, 0x55, 0x32,
    0x46, 0x5F, 0x56, 0x32, 0x02, 0x82, 0x63, 0x75, 0x76, 0x6D, 0x6B, 0x68, 0x6D, 0x61, 0x63, 0x2D,
    0x73, 0x65, 0x63, 0x72, 0x65, 0x74, 0x03, 0x50, 0xF8, 0xA0, 0x11, 0xF3, 0x8C, 0x0A, 0x4D, 0x15,
    0x80, 0x06, 0x17, 0x11, 0x1F, 0x9E, 0xDC, 0x7D, 0x04, 0xA5, 0x62, 0x72, 0x6B, 0xF5, 0x62, 0x75,
    0x70, 0xF5, 0x62, 0x75, 0x76, 0xF5, 0x64, 0x70, 0x6C, 0x61, 0x74, 0xF4, 0x69, 0x63, 0x6C, 0x69,
    0x65, 0x6E, 0x74, 0x50, 0x69, 0x6E, 0xF4, 0x05, 0x19, 0x04, 0xB0, 0x06, 0x81, 0x01,
];

/// The payload of an init response that says the device does not wink.
const WINK_NOT_SUPPORTED_PAYLOAD: [u8; 5] = [0x00, 0x00, 0x00, 0x00, 0x00];

/// The payload of an init response that says the device winks.
const WINK_SUPPORTED_PAYLOAD: [u8; 5] = [0x00, 0x00, 0x00, 0x00, 0x01];

/// Returns the `kMockU2fRequest` of the tests: an APDU with an empty payload.
fn mock_device_request() -> Vec<u8> {
    vec![0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00]
}

/// `InvertChannelID`: every bit of the channel ID is inverted.
fn invert_channel_id(channel_id: [u8; 4]) -> [u8; 4] {
    channel_id.map(|byte| byte ^ 0xff)
}

/// `CreateMockInitResponse`: an init reply with the nonce, the channel ID and
/// the payload, padded to one 64 byte report.
fn mock_init_response(nonce: &[u8], channel_id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut response = INIT_RESPONSE_PREFIX.to_vec();
    response.extend_from_slice(nonce);
    response.extend_from_slice(channel_id);
    response.extend_from_slice(payload);
    response.resize(64, 0);
    response
}

/// `GetKeepAliveHidMessage`: a keep alive message on the channel.
fn keep_alive_hid_message(channel_id: &[u8]) -> Vec<u8> {
    let mut response = channel_id.to_vec();
    response.extend_from_slice(&KEEP_ALIVE_RESPONSE_SUFFIX);
    response.resize(64, 0);
    response
}

/// `CreateMockResponseWithChannelId`: a report with the channel ID and the
/// buffer, padded to one 64 byte report.
fn mock_response_with_channel_id(channel_id: &[u8], buffer: &[u8]) -> Vec<u8> {
    let mut response = channel_id.to_vec();
    response.extend_from_slice(buffer);
    response.resize(64, 0);
    response
}

/// `TestHidDevice()`: a USB FIDO device with the FIDO usage page.
fn test_hid_device(guid: &str) -> mojom::HidDeviceInfo {
    let collection = mojom::HidCollectionInfo {
        usage: mojom::HidUsageAndPage {
            usage: 1,
            usage_page: FIDO_USAGE_PAGE,
        },
        ..Default::default()
    };
    mojom::HidDeviceInfo {
        guid: guid.to_string(),
        vendor_id: 0x1234,
        product_id: 0x5678,
        product_name: "Test Fido device".to_string(),
        serial_number: "123FIDO".to_string(),
        bus_type: mojom::HidBusType::kHIDBusTypeUSB,
        collections: vec![collection],
        max_input_report_size: 64,
        max_output_report_size: 64,
        ..Default::default()
    }
}

/// `TestHidDevice()` with the GUID of the tests, `A`.
fn default_hid_device() -> mojom::HidDeviceInfo {
    test_hid_device("A")
}

/// Whether a report is the HID command `cmd`: its command byte has the top
/// bit set, as the `IsCtapHidCommand` matcher of the C++ tests checks.
fn is_hid_command(buffer: &[u8], cmd: FidoHidDeviceCommand) -> bool {
    buffer.len() >= 5 && buffer[4] == 0x80 | (cmd as u8)
}

/// `FilterByUsagePage(0xf1d0)`: a device with a collection of the FIDO usage page.
fn has_fido_usage_page(device_info: &mojom::HidDeviceInfo) -> bool {
    device_info
        .collections
        .iter()
        .any(|collection| collection.usage.usage_page == FIDO_USAGE_PAGE)
}

/// A random source with bytes that are never zero, so that a nonce of zeros is
/// never the right nonce.
struct TestRandom {
    counter: Cell<u8>,
}

impl SecureRandom for TestRandom {
    fn fill(&self, out: &mut [u8]) {
        let counter = self.counter.get();
        self.counter.set(counter.wrapping_add(1));
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = 0x80 | (counter.wrapping_add(i as u8) & 0x7f);
        }
    }
}

/// A read of the connection: the callback is the reply.
type ReadCallback = Box<dyn FnOnce(bool, u8, Option<Vec<u8>>)>;
/// A write of the connection: the callback is the reply.
type WriteCallback = Box<dyn FnOnce(bool)>;
/// The next read. It replies through the callback, now or later.
type ReadStep = Box<dyn FnOnce(&ScriptedConnection, ReadCallback)>;
/// The next write. It replies through the callback, now or later.
type WriteStep = Box<dyn FnOnce(&ScriptedConnection, &[u8], WriteCallback)>;

/// `MockFidoHidConnection`: a connection that runs the steps of its scripts.
/// A read or a write without a step fails the test.
struct ScriptedConnection {
    channel_id: [u8; 4],
    nonce: RefCell<Vec<u8>>,
    reads: RefCell<VecDeque<ReadStep>>,
    writes: RefCell<VecDeque<WriteStep>>,
}

impl ScriptedConnection {
    fn new(channel_id: [u8; 4]) -> Self {
        Self {
            channel_id,
            nonce: RefCell::new(Vec::new()),
            reads: RefCell::new(VecDeque::new()),
            writes: RefCell::new(VecDeque::new()),
        }
    }

    /// `nonce()`: the nonce of the init write.
    fn nonce(&self) -> Vec<u8> {
        self.nonce.borrow().clone()
    }

    fn expect_read(&self, step: ReadStep) {
        self.reads.borrow_mut().push_back(step);
    }

    fn expect_write(&self, step: WriteStep) {
        self.writes.borrow_mut().push_back(step);
    }

    /// `ExpectWriteHidInit`: the first write, which allocates a channel.
    fn expect_write_hid_init(&self) {
        self.expect_write(Box::new(|conn, buffer, callback| {
            assert_eq!(64, buffer.len());
            assert!(is_hid_command(buffer, FidoHidDeviceCommand::Init));
            // The first 7 bytes are the channel ID, the command and the length.
            *conn.nonce.borrow_mut() = buffer[7..15].to_vec();
            callback(true);
        }));
    }

    /// `ExpectHidWriteWithCommand`: a write of the command `cmd`.
    fn expect_hid_write_with_command(&self, cmd: FidoHidDeviceCommand) {
        self.expect_write(Box::new(move |_, buffer, callback| {
            assert!(
                is_hid_command(buffer, cmd),
                "unexpected write: {buffer:02x?}"
            );
            callback(true);
        }));
    }

    /// `ExpectReadAndReplyWith`: a read that gets `response`.
    fn expect_read_and_reply_with(&self, response: Vec<u8>) {
        self.expect_read(Box::new(move |_, callback| {
            callback(true, 0, Some(response));
        }));
    }

    /// `ExpectReadAndReplyWith` for a message that is split over reads: the
    /// packets of `payload` in order.
    fn expect_read_message(&self, command_type: FidoHidDeviceCommand, payload: &[u8]) {
        let message = FidoHidMessage::create(
            u32::from_be_bytes(self.channel_id),
            command_type,
            HID_MAX_PACKET_SIZE,
            payload,
        )
        .expect("a message of this size fits in a message");
        let mut message = message;
        while message.num_packets() != 0 {
            let packet = message.pop_next_packet();
            self.expect_read_and_reply_with(packet);
        }
    }

    /// `CreateHidConnectionWithHidInitExpectations`, without the device: the
    /// init write and the init reply, which carries `payload`.
    fn expect_hid_init(&self, payload: &'static [u8]) {
        self.expect_write_hid_init();
        self.expect_read(Box::new(move |conn, callback| {
            let response = mock_init_response(&conn.nonce(), &conn.channel_id, payload);
            callback(true, 0, Some(response));
        }));
    }
}

impl Drop for ScriptedConnection {
    /// Every expected read and write must have happened, as gmock checks the
    /// `EXPECT_CALL`s of `MockFidoHidConnection` when it is destroyed.
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        assert!(
            self.reads.borrow().is_empty(),
            "{} expected reads of the connection did not happen",
            self.reads.borrow().len()
        );
        assert!(
            self.writes.borrow().is_empty(),
            "{} expected writes to the connection did not happen",
            self.writes.borrow().len()
        );
    }
}

impl mojom::HidConnection for ScriptedConnection {
    fn read(&self, callback: Box<dyn FnOnce(bool, u8, Option<Vec<u8>>)>) {
        let step = self.reads.borrow_mut().pop_front();
        let Some(step) = step else {
            panic!("unexpected read of the connection");
        };
        step(self, callback);
    }

    fn write(&self, report_id: u8, buffer: Vec<u8>, callback: Box<dyn FnOnce(bool)>) {
        assert_eq!(0, report_id, "the report ID is always 0");
        let step = self.writes.borrow_mut().pop_front();
        let Some(step) = step else {
            panic!("unexpected write to the connection: {buffer:02x?}");
        };
        step(self, &buffer, callback);
    }

    fn get_feature_report(
        &self,
        _report_id: u8,
        _callback: Box<dyn FnOnce(bool, Option<Vec<u8>>)>,
    ) {
        panic!("unexpected GetFeatureReport");
    }

    fn send_feature_report(
        &self,
        _report_id: u8,
        _buffer: Vec<u8>,
        _callback: Box<dyn FnOnce(bool)>,
    ) {
        panic!("unexpected SendFeatureReport");
    }
}

/// `FakeFidoHidManager`: lists the devices that were added, and hands out the
/// connection of each device once.
#[derive(Default)]
struct FakeHidManager {
    devices: RefCell<BTreeMap<String, mojom::HidDeviceInfo>>,
    connections: RefCell<BTreeMap<String, PendingRemote<dyn mojom::HidConnection>>>,
}

impl FakeHidManager {
    /// `AddDevice`.
    fn add_device(&self, device: mojom::HidDeviceInfo) {
        assert!(!self.devices.borrow().contains_key(&device.guid));
        self.devices
            .borrow_mut()
            .insert(device.guid.clone(), device);
    }
}

impl mojom::HidManager for FakeHidManager {
    fn get_devices_and_set_client(
        &self,
        _client: PendingRemote<dyn mojom::HidManagerClient>,
        callback: Box<dyn FnOnce(Vec<mojom::HidDeviceInfo>)>,
    ) {
        self.get_devices(callback);
    }

    fn get_devices(&self, callback: Box<dyn FnOnce(Vec<mojom::HidDeviceInfo>)>) {
        let devices = self.devices.borrow().values().cloned().collect();
        callback(devices);
    }

    fn connect(
        &self,
        device_guid: String,
        _connection_client: Option<PendingRemote<dyn mojom::HidConnectionClient>>,
        _watcher: Option<PendingRemote<dyn mojom::HidConnectionWatcher>>,
        _allow_protected_reports: bool,
        _allow_fido_reports: bool,
        callback: Box<dyn FnOnce(Option<PendingRemote<dyn mojom::HidConnection>>)>,
    ) {
        let device_known = self.devices.borrow().contains_key(&device_guid);
        let connection = self.connections.borrow_mut().remove(&device_guid);
        callback(if device_known { connection } else { None });
    }

    fn add_receiver(&self, _receiver: bindings::PendingReceiver<dyn mojom::HidManager>) {
        // The tests call the manager through the remote that they bind.
    }
}

/// The objects of one test: the queue with mock time, the fake HID manager
/// with its remote, and the receivers that keep the bound objects alive.
struct Env {
    queue: TaskQueue,
    manager: Rc<FakeHidManager>,
    hid_manager: Rc<Remote<dyn mojom::HidManager>>,
    _manager_receiver: Receiver<dyn mojom::HidManager>,
    _connection_receivers: Vec<Receiver<dyn mojom::HidConnection>>,
    rng: Rc<dyn SecureRandom>,
}

impl Env {
    /// `FidoHidDeviceTest::SetUp`.
    fn new() -> Self {
        let queue = TaskQueue::default();
        let manager = Rc::new(FakeHidManager::default());
        let (remote, receiver) = bindings::pipe::<dyn mojom::HidManager>(&queue);
        let target: Rc<dyn mojom::HidManager> = manager.clone();
        let manager_receiver = receiver.bind(target);
        Self {
            queue,
            manager,
            hid_manager: Rc::new(remote.bind()),
            _manager_receiver: manager_receiver,
            _connection_receivers: Vec::new(),
            rng: Rc::new(TestRandom {
                counter: Cell::new(0),
            }),
        }
    }

    /// `AddDevice`, for a device without a connection.
    fn add_device(&self, device: mojom::HidDeviceInfo) {
        self.manager.add_device(device);
    }

    /// `AddDeviceAndSetConnection`: the device, and the connection that the
    /// manager hands out. The connection is returned, so that the test can
    /// script it.
    fn add_device_with_connection(
        &mut self,
        device: mojom::HidDeviceInfo,
    ) -> Rc<ScriptedConnection> {
        let connection = Rc::new(ScriptedConnection::new(CHANNEL_ID));
        let (remote, receiver) = bindings::pipe::<dyn mojom::HidConnection>(&self.queue);
        let target: Rc<dyn mojom::HidConnection> = connection.clone();
        self._connection_receivers.push(receiver.bind(target));
        self.manager
            .connections
            .borrow_mut()
            .insert(device.guid.clone(), remote);
        self.manager.add_device(device);
        connection
    }

    /// `GetDevices` through the manager, and `TakeReturnedDevicesFiltered`: the
    /// devices of the FIDO usage page, as [`FidoHidDevice`]s.
    fn enumerate(&self) -> Vec<Rc<RefCell<FidoHidDevice>>> {
        let slot: Rc<RefCell<Option<Vec<mojom::HidDeviceInfo>>>> = Rc::default();
        let reply = slot.clone();
        self.hid_manager.call(move |manager| {
            manager.get_devices(Box::new(move |devices| {
                *reply.borrow_mut() = Some(devices);
            }));
        });
        assert!(wait_until(&self.queue, || slot.borrow().is_some()));
        let devices = slot.borrow_mut().take().unwrap_or_default();
        devices
            .into_iter()
            .filter(has_fido_usage_page)
            .map(|device_info| {
                FidoHidDevice::new(
                    device_info,
                    self.hid_manager.clone(),
                    self.queue.clone(),
                    self.rng.clone(),
                )
            })
            .collect()
    }

    /// `GetMockDevice`: adds the default device, and returns it.
    fn mock_device(&self) -> Rc<RefCell<FidoHidDevice>> {
        self.add_device(default_hid_device());
        let mut devices = self.enumerate();
        assert_eq!(1, devices.len());
        devices.remove(0)
    }

    /// `TakeSingleDevice`: enumerates, and expects one device.
    fn single_device(&self) -> Rc<RefCell<FidoHidDevice>> {
        let mut devices = self.enumerate();
        assert_eq!(1, devices.len());
        devices.remove(0)
    }
}

/// The reply of an asynchronous call, as `base::test::TestFuture` gives it.
#[derive(Clone)]
struct Future<T>(Rc<RefCell<Option<T>>>);

impl<T> Default for Future<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T: 'static> Future<T> {
    /// The callback that sets the value.
    fn set(&self) -> impl Fn(T) + 'static {
        let slot = self.0.clone();
        move |value| *slot.borrow_mut() = Some(value)
    }

    fn is_ready(&self) -> bool {
        self.0.borrow().is_some()
    }

    fn take(&self) -> Option<T> {
        self.0.borrow_mut().take()
    }
}

/// `TestDeviceFuture`: the response, or `None`.
type DeviceFuture = Future<Option<Vec<u8>>>;

/// The callback of a [`DeviceFuture`].
fn device_callback(future: &DeviceFuture) -> Box<dyn FnOnce(Option<Vec<u8>>)> {
    let set = future.set();
    Box::new(set)
}

/// Runs the queue until `ready` holds, moving the mock time forward while only
/// delayed tasks are left. `false` if the wait gives up first.
fn wait_until(queue: &TaskQueue, mut ready: impl FnMut() -> bool) -> bool {
    for _ in 0..WAIT_STEPS {
        queue.run_until_idle();
        if ready() {
            return true;
        }
        if queue.pending_count() == 0 {
            return false;
        }
        queue.fast_forward_by(WAIT_STEP);
    }
    false
}

/// `FastForwardUntilNoTasksRemain`.
fn fast_forward_until_no_tasks_remain(queue: &TaskQueue) {
    for _ in 0..WAIT_STEPS {
        queue.run_until_idle();
        if queue.pending_count() == 0 {
            return;
        }
        queue.fast_forward_by(WAIT_STEP);
    }
    panic!("tasks remain after the wait");
}

/// Runs the queue until `future` is ready, and returns its value.
fn wait_for_device(queue: &TaskQueue, future: &DeviceFuture) -> Option<Vec<u8>> {
    assert!(wait_until(queue, || future.is_ready()));
    future.take().flatten()
}

/// Sets the device to CTAP2, for the tests that need it.
fn set_ctap2(device: &Rc<RefCell<FidoHidDevice>>) {
    device
        .borrow_mut()
        .set_supported_protocol(ProtocolVersion::Ctap2);
}

/// `DiscoverSupportedProtocolAndDeviceInfo` with a future for its callback.
fn discover(device: &Rc<RefCell<FidoHidDevice>>) -> Future<()> {
    let future = Future::default();
    let set = future.set();
    let features = FeatureList::default();
    device
        .borrow_mut()
        .discover_supported_protocol_and_device_info(&features, Box::new(move || set(())));
    future
}

/// `TryWink` with a future for its callback.
fn try_wink(device: &Rc<RefCell<FidoHidDevice>>) -> Future<()> {
    let future = Future::default();
    let set = future.set();
    device.borrow_mut().try_wink(Box::new(move || set(())));
    future
}

/// The init write and init reply of a device that is connected, with the
/// `payload` of the init reply, as `CreateHidConnectionWithHidInitExpectations`.
fn connect_device(env: &mut Env, payload: &'static [u8]) -> Rc<ScriptedConnection> {
    let connection = env.add_device_with_connection(default_hid_device());
    connection.expect_hid_init(payload);
    connection
}

#[test]
fn display_name() {
    let env = Env::new();
    let device = env.mock_device();
    assert_eq!(device.borrow().get_display_name(), "usb-1234:5678");
}

#[test]
fn test_device_error() {
    let mut env = Env::new();
    // Mock connection where writes always fail: the first write, the init of the
    // channel, gets an error. No later write is expected, as the device is in
    // the error state.
    let connection = env.add_device_with_connection(default_hid_device());
    connection.expect_write(Box::new(|_, _, callback| callback(false)));
    // The init write is followed by a read, whose reply is ignored in the error
    // state.
    connection.expect_read(Box::new(|_, callback| callback(false, 0, None)));
    let device = env.single_device();

    let future_0 = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&future_0));
    assert!(wait_until(&env.queue, || future_0.is_ready()));
    assert_eq!(None, future_0.take().flatten());
    assert_eq!(State::DeviceError, device.borrow().fido.state);

    // Add pending transactions manually and ensure they are processed.
    let future_1 = DeviceFuture::default();
    let future_2 = DeviceFuture::default();
    {
        let mut device = device.borrow_mut();
        device.pending_transactions.push_back(PendingTransaction {
            command_type: FidoHidDeviceCommand::Msg,
            command: mock_device_request(),
            callback: device_callback(&future_1),
            token: 0,
        });
        device.pending_transactions.push_back(PendingTransaction {
            command_type: FidoHidDeviceCommand::Msg,
            command: mock_device_request(),
            callback: device_callback(&future_2),
            token: 0,
        });
    }
    let future_3 = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&future_3));

    // `DeviceTransact` must not hairpin callbacks when already in an error state.
    assert!(!future_1.is_ready());
    assert!(!future_2.is_ready());
    assert!(!future_3.is_ready());

    assert_eq!(State::DeviceError, device.borrow().fido.state);
    assert_eq!(None, wait_for_device(&env.queue, &future_1));
    assert_eq!(None, wait_for_device(&env.queue, &future_2));
    assert_eq!(None, wait_for_device(&env.queue, &future_3));
}

#[test]
fn test_retry_channel_allocation() {
    // The first init reply has an incorrect nonce, which must be ignored.
    const INCORRECT_NONCE: [u8; 8] = [0; 8];
    let mut env = Env::new();
    let connection = env.add_device_with_connection(default_hid_device());
    connection.expect_write_hid_init();
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Msg);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_init_response(&INCORRECT_NONCE, &conn.channel_id, &[]);
        callback(true, 0, Some(response));
    }));
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_init_response(&conn.nonce(), &conn.channel_id, &[]);
        callback(true, 0, Some(response));
    }));
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_MOCK_RESPONSE_MESSAGE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    let future = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&future));
    assert_eq!(
        Some(U2F_MOCK_RESPONSE_DATA.to_vec()),
        wait_for_device(&env.queue, &future)
    );
}

#[test]
fn test_keep_alive_message() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    // A keep alive message from the authenticator.
    connection.expect_read(Box::new(|conn, callback| {
        callback(true, 0, Some(keep_alive_hid_message(&conn.channel_id)));
    }));
    // The second read comes after almost the whole timeout. The keep alive
    // message has reset the timeout, so the device does not fail.
    let queue = env.queue.clone();
    connection.expect_read(Box::new(move |conn, callback| {
        queue.fast_forward_by(DEVICE_TIMEOUT - TimeDelta::from_micros(1));
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_MOCK_RESPONSE_MESSAGE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    set_ctap2(&device);
    let future = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&future));
    assert_eq!(
        Some(U2F_MOCK_RESPONSE_DATA.to_vec()),
        wait_for_device(&env.queue, &future)
    );
}

#[test]
fn test_message_on_other_channel() {
    // A HID message with a different channel ID is ignored.
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Msg);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(
            &invert_channel_id(conn.channel_id),
            &HID_UNKNOWN_COMMAND_ERROR,
        );
        callback(true, 0, Some(response));
    }));
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_MOCK_RESPONSE_MESSAGE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    let future = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&future));
    assert_eq!(
        Some(U2F_MOCK_RESPONSE_DATA.to_vec()),
        wait_for_device(&env.queue, &future)
    );
}

#[test]
fn test_continued_message_on_other_channel() {
    // A multi-frame HID message with a different channel ID is ignored.
    // The beginning of a 64 byte message on the wrong channel.
    const OTHER_CHANNEL_MSG_PREFIX: [u8; 64] = {
        let mut prefix = [0u8; 64];
        prefix[0] = 0x83;
        prefix[1] = 0x00;
        // The reply is 64 bytes long, which is more than one frame can hold.
        prefix[2] = 0x40;
        prefix[3] = 0;
        prefix
    };
    // Continuation packet zero, and then anything.
    const OTHER_CHANNEL_MSG_SUFFIX: [u8; 64] = {
        let mut suffix = [0u8; 64];
        suffix[0] = 0x00;
        suffix
    };

    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Msg);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(
            &invert_channel_id(conn.channel_id),
            &OTHER_CHANNEL_MSG_PREFIX,
        );
        callback(true, 0, Some(response));
    }));
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(
            &invert_channel_id(conn.channel_id),
            &OTHER_CHANNEL_MSG_SUFFIX,
        );
        callback(true, 0, Some(response));
    }));
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_MOCK_RESPONSE_MESSAGE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    let future = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&future));
    assert_eq!(
        Some(U2F_MOCK_RESPONSE_DATA.to_vec()),
        wait_for_device(&env.queue, &future)
    );
}

#[test]
fn test_device_timeout_after_keep_alive_message() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    connection.expect_read(Box::new(|conn, callback| {
        callback(true, 0, Some(keep_alive_hid_message(&conn.channel_id)));
    }));
    // The callback comes only after the whole timeout, which times out the device.
    let queue = env.queue.clone();
    connection.expect_read(Box::new(move |conn, callback| {
        queue.fast_forward_by(DEVICE_TIMEOUT);
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_MOCK_RESPONSE_MESSAGE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    set_ctap2(&device);
    let future = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&future));
    assert_eq!(None, wait_for_device(&env.queue, &future));
    assert_eq!(State::DeviceError, device.borrow().fido.state);
}

#[test]
fn test_cancel() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cancel);
    // The device responds with a significant delay.
    let queue = env.queue.clone();
    connection.expect_read(Box::new(move |conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_MOCK_RESPONSE_MESSAGE);
        queue.post_delayed(TimeDelta::from_secs(2), move || {
            callback(true, 0, Some(response));
        });
    }));

    let device = env.single_device();
    set_ctap2(&device);
    let future = DeviceFuture::default();
    let token = device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&future));
    let weak: Weak<RefCell<FidoHidDevice>> = Rc::downgrade(&device);
    env.queue.post_delayed(TimeDelta::from_secs(1), move || {
        cancel_if_alive(&weak, token)
    });
    fast_forward_until_no_tasks_remain(&env.queue);
}

/// `Cancel` through a weak reference, as the C++ test binds `weak_factory_`.
fn cancel_if_alive(weak: &Weak<RefCell<FidoHidDevice>>, token: CancelToken) {
    if let Some(device) = weak.upgrade() {
        device.borrow_mut().cancel(token);
    }
}

#[test]
fn test_cancel_while_writing() {
    // A cancelation request that occurs while the request is being written.
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    let token: Rc<Cell<CancelToken>> = Rc::default();
    let device_slot: Rc<RefCell<Option<Weak<RefCell<FidoHidDevice>>>>> = Rc::default();

    // The first packet is written. Its write cancels the request, which is
    // then sent after the transmission is complete.
    let (token_1, device_1) = (token.clone(), device_slot.clone());
    connection.expect_write(Box::new(move |_, _, callback| {
        if let Some(device) = device_1.borrow().as_ref().and_then(Weak::upgrade) {
            device.borrow_mut().cancel(token_1.get());
        }
        callback(true);
    }));
    connection.expect_write(Box::new(|_, _, callback| callback(true)));
    connection.expect_write(Box::new(|_, buffer, callback| {
        assert!(buffer.len() >= 5);
        assert_eq!(0x80 | FidoHidDeviceCommand::Cancel as u8, buffer[4]);
        callback(true);
    }));
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &CANCEL_RESPONSE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    set_ctap2(&device);
    *device_slot.borrow_mut() = Some(Rc::downgrade(&device));
    let future = DeviceFuture::default();
    // The size of the request needs only to make it need two USB frames.
    let request = vec![0u8; 100];
    token.set(
        device
            .borrow_mut()
            .device_transact(request, device_callback(&future)),
    );
    assert_eq!(Some(vec![0x2d]), wait_for_device(&env.queue, &future));
}

#[test]
fn test_cancel_after_writing() {
    // A cancelation request that occurs while waiting for a response.
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    let read_callback: Rc<RefCell<Option<ReadCallback>>> = Rc::default();
    let token: Rc<Cell<CancelToken>> = Rc::default();
    let device_slot: Rc<RefCell<Option<Weak<RefCell<FidoHidDevice>>>>> = Rc::default();

    connection.expect_write(Box::new(|_, _, callback| callback(true)));
    let (read_slot, token_1, device_1, queue) = (
        read_callback.clone(),
        token.clone(),
        device_slot.clone(),
        env.queue.clone(),
    );
    connection.expect_read(Box::new(move |_, callback| {
        *read_slot.borrow_mut() = Some(callback);
        // The cancel comes after the read has started.
        queue.post(move || {
            if let Some(device) = device_1.borrow().as_ref().and_then(Weak::upgrade) {
                device.borrow_mut().cancel(token_1.get());
            }
        });
    }));
    let read_slot = read_callback.clone();
    connection.expect_write(Box::new(move |conn, buffer, callback| {
        assert!(buffer.len() >= 5);
        assert_eq!(0x80 | FidoHidDeviceCommand::Cancel as u8, buffer[4]);
        callback(true);
        if let Some(read) = read_slot.borrow_mut().take() {
            read(
                true,
                0,
                Some(mock_response_with_channel_id(
                    &conn.channel_id,
                    &CANCEL_RESPONSE,
                )),
            );
        }
    }));

    let device = env.single_device();
    set_ctap2(&device);
    *device_slot.borrow_mut() = Some(Rc::downgrade(&device));
    let future = DeviceFuture::default();
    // A request of one byte, which is one frame.
    token.set(
        device
            .borrow_mut()
            .device_transact(vec![0u8], device_callback(&future)),
    );
    assert_eq!(Some(vec![0x2d]), wait_for_device(&env.queue, &future));
}

#[test]
fn test_cancel_after_reading() {
    // A cancelation request that occurs after the first frame of the response
    // has been received. The first frame does not complete the 64 byte message,
    // so the device is still waiting for the reply, and the cancel is written.
    // The C++ test has no expectation for that write: it is never delivered to
    // the mock before the test ends.
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    let token: Rc<Cell<CancelToken>> = Rc::default();
    let device_slot: Rc<RefCell<Option<Weak<RefCell<FidoHidDevice>>>>> = Rc::default();

    connection.expect_write(Box::new(|_, _, callback| callback(true)));
    // The first frame: a message of 64 bytes, which needs a second frame.
    connection.expect_read(Box::new(|conn, callback| {
        let mut frame = vec![0x90, 0, 64];
        frame.resize(64, 0);
        callback(
            true,
            0,
            Some(mock_response_with_channel_id(&conn.channel_id, &frame)),
        );
    }));
    connection.expect_write(Box::new(|_, buffer, callback| {
        assert!(is_hid_command(buffer, FidoHidDeviceCommand::Cancel));
        callback(true);
    }));
    let (token_1, device_1) = (token.clone(), device_slot.clone());
    connection.expect_read(Box::new(move |conn, callback| {
        if let Some(device) = device_1.borrow().as_ref().and_then(Weak::upgrade) {
            device.borrow_mut().cancel(token_1.get());
        }
        let frame = vec![0u8; 64];
        callback(
            true,
            0,
            Some(mock_response_with_channel_id(&conn.channel_id, &frame)),
        );
    }));

    let device = env.single_device();
    set_ctap2(&device);
    *device_slot.borrow_mut() = Some(Rc::downgrade(&device));
    let future = DeviceFuture::default();
    token.set(
        device
            .borrow_mut()
            .device_transact(vec![0u8], device_callback(&future)),
    );
    let response = wait_for_device(&env.queue, &future);
    assert_eq!(Some(64), response.as_ref().map(Vec::len));
}

#[test]
fn test_get_info_fails_on_device_error() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    // The device responds with a significant delay, with an error.
    let queue = env.queue.clone();
    connection.expect_read(Box::new(move |conn, callback| {
        let response =
            mock_response_with_channel_id(&conn.channel_id, &HID_UNKNOWN_TRANSPORT_ERROR);
        queue.post_delayed(TimeDelta::from_secs(2), move || {
            callback(true, 0, Some(response));
        });
    }));

    let device = env.single_device();
    let future = discover(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(!future.is_ready());
    assert_eq!(State::DeviceError, device.borrow().fido.state);
}

/// `TestDeviceMessageError`: the callback of the discovery runs when the device
/// reports a message error.
#[test]
fn test_device_message_error() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    let queue = env.queue.clone();
    connection.expect_read(Box::new(move |conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &HID_UNKNOWN_COMMAND_ERROR);
        queue.post_delayed(TimeDelta::from_secs(2), move || {
            callback(true, 0, Some(response));
        });
    }));

    let device = env.single_device();
    let future = discover(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(future.is_ready());
}

#[test]
fn test_wink_not_supported() {
    // The wink command is not sent when the device does not support it.
    let mut env = Env::new();
    let connection = connect_device(&mut env, &WINK_NOT_SUPPORTED_PAYLOAD);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    // The device is U2F, so the GetInfo request gets an error.
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &HID_UNKNOWN_COMMAND_ERROR);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    let future = discover(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(future.is_ready());

    let wink = try_wink(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(wink.is_ready());
}

/// The callback of a wink that is not sent may call back into the device. It
/// runs after the borrow of the device has ended, so the borrow does not panic.
#[test]
fn wink_callback_may_call_back_into_the_device() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &WINK_NOT_SUPPORTED_PAYLOAD);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &HID_UNKNOWN_COMMAND_ERROR);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    let future = discover(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(future.is_ready());

    let weak = Rc::downgrade(&device);
    let seen: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let seen_in_callback = seen.clone();
    device.borrow_mut().try_wink(Box::new(move || {
        if let Some(device) = weak.upgrade() {
            *seen_in_callback.borrow_mut() = Some(device.borrow().get_display_name());
        }
    }));
    assert_eq!(None, *seen.borrow());

    fast_forward_until_no_tasks_remain(&env.queue);
    assert_eq!(Some("usb-1234:5678".to_string()), *seen.borrow());
}

/// A transaction queued behind an unsupported wink starts once the callback of
/// the wink has run, as in C++, where the wink is popped inside `Transition`.
#[test]
fn transaction_after_unsupported_wink_starts() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &WINK_NOT_SUPPORTED_PAYLOAD);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &HID_UNKNOWN_COMMAND_ERROR);
        callback(true, 0, Some(response));
    }));
    // The request that is queued behind the wink.
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Msg);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_MOCK_RESPONSE_MESSAGE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    let future = discover(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(future.is_ready());

    let wink_done = Rc::new(Cell::new(false));
    let wink_done_in_callback = wink_done.clone();
    device
        .borrow_mut()
        .try_wink(Box::new(move || wink_done_in_callback.set(true)));
    let response = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&response));
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(wink_done.get());
    assert_eq!(
        Some(U2F_MOCK_RESPONSE_DATA.to_vec()),
        response.take().flatten()
    );
}

/// `TestCtap2DeviceShouldNotBlink`: a CTAP2 device is not sent the wink
/// command, even when it supports winking.
#[test]
fn test_ctap2_device_should_not_blink() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &WINK_SUPPORTED_PAYLOAD);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    connection.expect_read_message(
        FidoHidDeviceCommand::Cbor,
        &TEST_AUTHENTICATOR_GET_INFO_RESPONSE,
    );

    let device = env.single_device();
    let future = discover(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(future.is_ready());

    let wink = try_wink(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(wink.is_ready());
}

/// `TestSuccessfulWink`: a U2F device that supports winking gets the wink
/// command.
#[test]
fn test_successful_wink() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &WINK_SUPPORTED_PAYLOAD);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Cbor);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Wink);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &HID_UNKNOWN_COMMAND_ERROR);
        callback(true, 0, Some(response));
    }));
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_WINK_RESPONSE_MESSAGE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    let future = discover(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(future.is_ready());

    let wink = try_wink(&device);
    fast_forward_until_no_tasks_remain(&env.queue);
    assert!(wink.is_ready());
}

#[test]
fn retry_after_u2f_channel_busy() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Msg);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_CHANNEL_BUSY_RESPONSE);
        callback(true, 0, Some(response));
    }));
    // The request is sent again after the busy reply.
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Msg);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_MOCK_RESPONSE_MESSAGE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    let future = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&future));
    assert_eq!(
        Some(U2F_MOCK_RESPONSE_DATA.to_vec()),
        wait_for_device(&env.queue, &future)
    );
}

#[test]
fn message_too_large() {
    let mut env = Env::new();
    let connection = connect_device(&mut env, &[]);
    connection.expect_hid_write_with_command(FidoHidDeviceCommand::Msg);
    connection.expect_read(Box::new(|conn, callback| {
        let response = mock_response_with_channel_id(&conn.channel_id, &U2F_MOCK_RESPONSE_MESSAGE);
        callback(true, 0, Some(response));
    }));

    let device = env.single_device();
    let init_future = DeviceFuture::default();
    device
        .borrow_mut()
        .device_transact(mock_device_request(), device_callback(&init_future));
    assert!(wait_until(&env.queue, || init_future.is_ready()));
    assert_eq!(State::Ready, device.borrow().fido.state);

    let oversized_future = DeviceFuture::default();
    device.borrow_mut().device_transact(
        vec![0x41; HID_MAX_MESSAGE_SIZE + 1],
        device_callback(&oversized_future),
    );
    assert_eq!(State::MsgError, device.borrow().fido.state);
    assert!(!oversized_future.is_ready());
    assert_eq!(None, wait_for_device(&env.queue, &oversized_future));
}

/// `kClientDataJson` of `device/fido/fido_test_data.h`.
const CLIENT_DATA_JSON: &str = r#"{"challenge":"foobar","new_keys_may_be_added_here":"do not compare clientDataJSON against a template. See https://goo.gl/yabPex","origin":"https://google.com","type":"webauthn.create"}"#;

/// `kRelyingPartyId` of `device/fido/fido_test_data.h`.
const RELYING_PARTY_ID: &str = "acme.com";

/// `CancelQueuedCtap2OperationPostsCallback`: canceling a queued operation
/// invokes its callback asynchronously.
#[test]
fn cancel_queued_ctap2_operation_posts_callback() {
    let env = Env::new();
    let device = env.mock_device();
    set_ctap2(&device);

    let request = CtapGetAssertionRequest::new(
        &ReferencePrimitives,
        RELYING_PARTY_ID.to_string(),
        CLIENT_DATA_JSON.to_string(),
    );
    let received: Rc<RefCell<Option<CtapDeviceResponseCode>>> = Rc::default();
    let operation_slot: Rc<RefCell<Option<Rc<RefCell<GetAssertionOperation>>>>> = Rc::default();

    let (received_1, slot_1) = (received.clone(), operation_slot.clone());
    let operation = Ctap2DeviceOperation::new(
        device.clone(),
        request,
        Box::new(move |status, _response| {
            *received_1.borrow_mut() = Some(status);
            // `operation.reset()`: the callback drops the operation.
            slot_1.borrow_mut().take();
        }),
        // The parser is never called: the request is cancelled before a reply.
        Box::new(|_| None),
        None,
    );
    *operation_slot.borrow_mut() = Some(operation.clone());

    operation.borrow_mut().start();
    operation.borrow_mut().cancel();

    assert_eq!(None, *received.borrow());
    assert!(operation_slot.borrow().is_some());

    assert!(wait_until(&env.queue, || received.borrow().is_some()));
    assert_eq!(
        Some(CtapDeviceResponseCode::Ctap2ErrKeepAliveCancel),
        *received.borrow()
    );
    assert!(operation_slot.borrow().is_none());
}
