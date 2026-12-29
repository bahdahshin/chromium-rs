// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/hid/fido_hid_device.{h,cc}`: the `FidoHidDevice` class
//! with its transaction state machine, and its helpers.
//!
//! The C++ class binds its callbacks to `weak_factory_.GetWeakPtr()`. Here the
//! device is kept in an `Rc<RefCell<FidoHidDevice>>` made by
//! [`FidoHidDevice::new`], and the class keeps a `Weak` reference to itself.
//! A callback from the HID connection, from a timer or from the task queue
//! upgrades that `Weak`, and does nothing once the device has been dropped.
//!
//! The mojo calls go through [`Remote`]: a reply runs in the task that the
//! implementation posts, never while the caller holds the device borrow. Where
//! the C++ runs a transaction callback after a reply (`MessageReceived`), the
//! callback runs after the `RefCell` borrow has ended, so it may call back into
//! the device. The C++ runs the wink callback of a device without winking
//! synchronously, and so does this port.
//!
//! The `FidoDevice` trait of `device-fido-s8` takes `&mut self`. The methods
//! of the trait run on the device while the caller holds it, and they only post
//! callbacks, as the C++ does.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::services::device::public::mojom::hid as mojom;
use crypto_s1::random::rand_bytes_as_vector;
use device_fido_s1::fido_constants::{
    CtapDeviceResponseCode, CtapRequestCommand, FidoHidDeviceCommand, DEVICE_TIMEOUT,
    HID_BROADCAST_CHANNEL,
};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_types::ProtocolVersion;
use device_fido_s3::fido_hid_message::FidoHidMessage;
use device_fido_s3::fido_hid_packet::FidoHidInitPacket;
use device_fido_s8::fido_device::{
    CancelToken, DeviceCallback, FidoDevice, FidoDeviceState, State, INVALID_CANCEL_TOKEN,
};
use third_party_api::crypto::SecureRandom;

/// U2F devices only provide a single report, so the report ID is 0.
const REPORT_ID: u8 = 0x00;
/// The capability bit that says the device can wink.
const WINK_CAPABILITY: u8 = 0x01;

/// `FidoHidDevice::BusyState`: a sub-state of [`State::Busy`]. HID devices
/// read when they wish to, while BLE devices receive messages when they send
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BusyState {
    /// A request is being written. A cancel makes it `WritingPendingCancel`.
    Writing,
    /// A request is being written, and it has already been cancelled. A cancel
    /// message follows the write, and then the state is `Reading`.
    WritingPendingCancel,
    /// A request was written and not cancelled, and the first packet of the
    /// reply is pending.
    Waiting,
    /// The response is being read, or a cancel message has been sent.
    Reading,
}

/// `FidoHidDevice::PendingTransaction`.
struct PendingTransaction {
    command_type: FidoHidDeviceCommand,
    command: Vec<u8>,
    callback: DeviceCallback,
    token: CancelToken,
}

/// A callback to run after the `RefCell` borrow of the device has ended.
type Deferred = Box<dyn FnOnce()>;

/// Runs `handler` on the device, if it is still alive, and then runs the
/// callback that the handler returns. The borrow of the device has ended by
/// then, so the callback may call back into the device.
fn dispatch(
    weak: &Weak<RefCell<FidoHidDevice>>,
    handler: impl FnOnce(&mut FidoHidDevice) -> Option<Deferred>,
) {
    let Some(device) = weak.upgrade() else {
        return;
    };
    let deferred = handler(&mut device.borrow_mut());
    drop(device);
    if let Some(run) = deferred {
        run();
    }
}

/// Finishes the wink that [`FidoHidDevice::transition`] found unsupported. Its
/// callback runs, and then the queue moves on, as the C++ does when the wink
/// is popped inside `Transition`. The callback runs after the borrow of the
/// device has ended, so it may call back into the device.
fn finish_unsupported_wink(weak: &Weak<RefCell<FidoHidDevice>>) {
    let Some(device) = weak.upgrade() else {
        return;
    };
    let done = device.borrow_mut().finish_unsupported_wink();
    if let Some(run) = done {
        run();
    }
    device.borrow_mut().transition(None);
}

/// `FidoHidDevice`: a CTAP device on a USB HID connection.
pub struct FidoHidDevice {
    weak_self: Weak<RefCell<FidoHidDevice>>,
    /// The members of the `FidoDevice` base class.
    fido: FidoDeviceState,
    queue: TaskQueue,
    rng: Rc<dyn SecureRandom>,
    capabilities: u8,
    /// The size of the packets that are sent to the device.
    output_report_size: u8,
    /// Valid when `fido.state` is `Busy`.
    busy_state: BusyState,
    channel_id: u32,
    /// The pending timeout. `None` when it is cancelled or has run.
    timeout: Option<TaskId>,
    /// Includes the current transaction and the transactions not yet sent.
    pending_transactions: VecDeque<PendingTransaction>,
    /// Valid when `fido.state` is `Busy`.
    current_token: CancelToken,
    hid_manager: Rc<Remote<dyn mojom::HidManager>>,
    device_info: mojom::HidDeviceInfo,
    connection: Option<Rc<Remote<dyn mojom::HidConnection>>>,
    /// The token of a wink that the device cannot perform, and whose callback
    /// is scheduled to run in a task of its own. The transaction stays at the
    /// front of the queue until then.
    wink_finishing: Option<CancelToken>,
}

impl FidoHidDevice {
    /// `FidoHidDevice(device_info, hid_manager)`. The nonces of the channel
    /// allocation come from `rng`. The device is returned in an `Rc`, because
    /// its callbacks refer to it weakly.
    ///
    /// # Panics
    ///
    /// Debug builds check the report sizes as the C++ `DCHECK`s do. Release
    /// builds leave the check to the message layer, which asserts the same.
    pub fn new(
        device_info: mojom::HidDeviceInfo,
        hid_manager: Rc<Remote<dyn mojom::HidManager>>,
        queue: TaskQueue,
        rng: Rc<dyn SecureRandom>,
    ) -> Rc<RefCell<Self>> {
        // The size is a `uint8_t` in C++. `fido_hid_discovery` limits it.
        let output_report_size = device_info.max_output_report_size as u8;
        debug_assert!(device_info.max_output_report_size <= u64::from(u8::MAX));
        debug_assert!(device_info.max_output_report_size > 7);
        debug_assert!(device_info.max_output_report_size <= 64);
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                weak_self: weak.clone(),
                fido: FidoDeviceState::default(),
                queue,
                rng,
                capabilities: 0,
                output_report_size,
                busy_state: BusyState::Writing,
                channel_id: 0,
                timeout: None,
                pending_transactions: VecDeque::new(),
                current_token: INVALID_CANCEL_TOKEN,
                hid_manager,
                device_info,
                connection: None,
                wink_finishing: None,
            })
        })
    }

    /// `FidoHidDevice::GetIdForDevice`: the ID of a device, `hid:` and its GUID.
    pub fn get_id_for_device(device_info: &mojom::HidDeviceInfo) -> String {
        get_id_for_device(device_info)
    }

    /// `Transition(next_state)`: moves the state machine on, and starts the
    /// next step of it.
    fn transition(&mut self, next_state: Option<State>) {
        if let Some(next) = next_state {
            self.fido.state = next;
        }

        match self.fido.state {
            State::Init => {
                self.fido.state = State::Connecting;
                self.arm_timeout();
                self.connect();
            }
            State::Ready => {
                let Some(front) = self.pending_transactions.front() else {
                    // Queued transactions may have been canceled while connecting.
                    return;
                };
                let command_type = front.command_type;
                let token = front.token;
                let command = front.command.clone();

                // Some devices fail when sent a wink command immediately followed
                // by a CBOR command. Only try to wink if the device claims support
                // and it is required to signal user presence.
                if command_type == FidoHidDeviceCommand::Wink
                    && !((self.capabilities & WINK_CAPABILITY) != 0
                        && self.fido.needs_explicit_wink)
                {
                    // The callback may call back into this device, and this
                    // call may hold its borrow. It runs in a task of its own,
                    // and the transaction stays queued until then, so that no
                    // later transaction starts before the callback.
                    if self.wink_finishing.is_none() {
                        self.wink_finishing = Some(token);
                        let weak = self.weak_self.clone();
                        self.queue.post(move || finish_unsupported_wink(&weak));
                    }
                    return;
                }

                let Some(message) = FidoHidMessage::create(
                    self.channel_id,
                    command_type,
                    usize::from(self.output_report_size),
                    &command,
                ) else {
                    // Failed to construct the HID message.
                    self.transition(Some(State::MsgError));
                    return;
                };

                self.fido.state = State::Busy;
                self.busy_state = BusyState::Writing;
                self.arm_timeout();

                // Write the message to the device.
                self.current_token = token;
                self.write_message(message);
            }
            State::Connecting | State::Busy => {}
            State::DeviceError | State::MsgError => {
                // Respond to any pending requests asynchronously so that
                // `device_transact` never hairpins its callback.
                while let Some(pending) = self.pending_transactions.pop_front() {
                    let callback = pending.callback;
                    self.queue.post(move || callback(None));
                }
            }
        }
    }

    /// Pops the wink that [`FidoHidDevice::transition`] found unsupported, if
    /// it is still at the front, and returns its callback to run after the
    /// borrow of the device has ended. Returns `None` if the wink was cancelled
    /// in the meantime.
    fn finish_unsupported_wink(&mut self) -> Option<Deferred> {
        let token = self.wink_finishing.take()?;
        if self.fido.state != State::Ready {
            return None;
        }
        let is_front_wink = self.pending_transactions.front().is_some_and(|front| {
            front.token == token && front.command_type == FidoHidDeviceCommand::Wink
        });
        if !is_front_wink {
            return None;
        }
        let done = self.pending_transactions.pop_front()?;
        Some(Box::new(move || (done.callback)(None)))
    }

    /// `Connect`: asks the HID manager for a connection to the device.
    fn connect(&self) {
        let weak = self.weak_self.clone();
        let guid = self.device_info.guid.clone();
        self.hid_manager.call(move |manager| {
            manager.connect(
                guid,
                None,
                None,
                true,
                true,
                Box::new(move |connection| {
                    dispatch(&weak, move |device| {
                        device.on_connect(connection);
                        None
                    });
                }),
            );
        });
    }

    /// `OnConnect`: the connection is open, so the channel is allocated.
    fn on_connect(&mut self, connection: Option<PendingRemote<dyn mojom::HidConnection>>) {
        self.cancel_timeout();

        let Some(connection) = connection else {
            self.transition(Some(State::DeviceError));
            return;
        };

        let connection = Rc::new(connection.bind());
        self.connection = Some(connection.clone());
        // Send a random nonce to the device to verify the received message.
        let nonce = rand_bytes_as_vector(&*self.rng, 8);

        debug_assert_eq!(State::Connecting, self.fido.state);
        self.arm_timeout();

        let init = FidoHidInitPacket::new(
            HID_BROADCAST_CHANNEL,
            FidoHidDeviceCommand::Init,
            nonce.clone(),
            nonce.len() as u16,
        );
        let mut init_packet = init.get_serialized_data();
        init_packet.resize(usize::from(self.output_report_size), 0);
        self.write_then(init_packet, move |device, success| {
            device.on_init_write_complete(nonce, success);
            None
        });
    }

    /// `OnInitWriteComplete`.
    fn on_init_write_complete(&mut self, nonce: Vec<u8>, success: bool) {
        if self.fido.state == State::DeviceError {
            return;
        }

        if !success {
            self.transition(Some(State::DeviceError));
        }

        self.read_then(move |device, success, report_id, buf| {
            device.on_potential_init_reply(nonce, success, report_id, buf)
        });
    }

    /// `ParseInitReply`: a possible reply to a U2FHID_INIT message. If the reply
    /// matches `nonce`, the channel ID that it assigns is returned.
    fn parse_init_reply(&mut self, nonce: &[u8], buf: &[u8]) -> Option<u32> {
        let message = FidoHidMessage::create_from_serialized_data(buf)?;
        // Any reply is sent to the broadcast channel, and an init reply must fit in
        // a single frame.
        if message.channel_id() != HID_BROADCAST_CHANNEL
            || !message.message_complete()
            || message.cmd() != FidoHidDeviceCommand::Init
        {
            return None;
        }

        let payload = message.get_message_payload();
        // The channel allocation response is defined as:
        // 0: 8 byte nonce
        // 8: 4 byte channel id
        // 12: Protocol version id
        // 13: Major device version
        // 14: Minor device version
        // 15: Build device version
        // 16: Capabilities
        if payload.len() != 17 || payload.get(..8) != nonce.get(..8) {
            return None;
        }
        let capabilities = *payload.get(16)?;
        let channel_id = u32::from_be_bytes(payload.get(8..12)?.try_into().ok()?);

        self.capabilities = capabilities;
        Some(channel_id)
    }

    /// `OnPotentialInitReply`.
    fn on_potential_init_reply(
        &mut self,
        nonce: Vec<u8>,
        success: bool,
        _report_id: u8,
        buf: Option<Vec<u8>>,
    ) -> Option<Deferred> {
        if self.fido.state == State::DeviceError {
            return None;
        }

        if !success {
            self.transition(Some(State::DeviceError));
            return None;
        }
        // The C++ code `DCHECK`s the buffer. Here a missing buffer is a
        // device error.
        let Some(buf) = buf else {
            self.transition(Some(State::DeviceError));
            return None;
        };

        let Some(channel_id) = self.parse_init_reply(&nonce, &buf) else {
            // Another process may share this HID device, and all processes see
            // all the messages from the device. Unexpected messages are ignored.
            self.read_then(move |device, success, report_id, buf| {
                device.on_potential_init_reply(nonce, success, report_id, buf)
            });
            return None;
        };

        self.cancel_timeout();
        self.channel_id = channel_id;
        self.transition(Some(State::Ready));
        None
    }

    /// `WriteMessage`: writes all the packets of `message`, and reads the
    /// response if one is expected.
    fn write_message(&mut self, mut message: FidoHidMessage) {
        debug_assert_eq!(State::Busy, self.fido.state);
        debug_assert!(message.num_packets() > 0);

        let mut packet = message.pop_next_packet();
        debug_assert!(packet.len() <= usize::from(self.output_report_size));
        packet.resize(usize::from(self.output_report_size), 0);
        self.write_then(packet, move |device, success| {
            device.packet_written(message, success);
            None
        });
    }

    /// `PacketWritten`.
    fn packet_written(&mut self, message: FidoHidMessage, success: bool) {
        if self.fido.state == State::DeviceError {
            return;
        }

        debug_assert_eq!(State::Busy, self.fido.state);
        if !success {
            self.transition(Some(State::DeviceError));
            return;
        }

        if message.num_packets() > 0 {
            self.write_message(message);
            return;
        }

        match self.busy_state {
            BusyState::Writing => {
                self.busy_state = BusyState::Waiting;
                self.read_message();
            }
            BusyState::WritingPendingCancel => {
                self.busy_state = BusyState::Reading;
                self.write_cancel();
                self.read_message();
            }
            BusyState::Waiting | BusyState::Reading => unreachable!("NOTREACHED"),
        }
    }

    /// `ReadMessage`: reads the first packet of a response.
    fn read_message(&self) {
        self.read_then(|device, success, report_id, buf| device.on_read(success, report_id, buf));
    }

    /// `OnRead`.
    fn on_read(&mut self, success: bool, _report_id: u8, buf: Option<Vec<u8>>) -> Option<Deferred> {
        if self.fido.state == State::DeviceError {
            return None;
        }

        debug_assert_eq!(State::Busy, self.fido.state);

        if !success {
            self.transition(Some(State::DeviceError));
            return None;
        }
        let Some(buf) = buf else {
            self.transition(Some(State::DeviceError));
            return None;
        };

        let Some(message) = FidoHidMessage::create_from_serialized_data(&buf) else {
            self.transition(Some(State::DeviceError));
            return None;
        };

        if !message.message_complete() {
            // Continue reading additional packets.
            self.read_then(move |device, success, report_id, buf| {
                device.on_read_continuation(message, success, report_id, buf)
            });
            return None;
        }

        // Received a message from a different channel, so try again.
        if self.channel_id != message.channel_id() {
            self.read_message();
            return None;
        }

        // A keep-alive message resets the timeout, and the device is read again.
        if self.fido.supported_protocol == ProtocolVersion::Ctap2
            && message.cmd() == FidoHidDeviceCommand::KeepAlive
        {
            self.cancel_timeout();
            self.arm_timeout();
            self.read_message();
            return None;
        }

        match self.busy_state {
            BusyState::Waiting => self.busy_state = BusyState::Reading,
            BusyState::Reading => {}
            BusyState::Writing | BusyState::WritingPendingCancel => unreachable!("NOTREACHED"),
        }

        self.message_received(message)
    }

    /// `OnReadContinuation`.
    fn on_read_continuation(
        &mut self,
        mut message: FidoHidMessage,
        success: bool,
        _report_id: u8,
        buf: Option<Vec<u8>>,
    ) -> Option<Deferred> {
        if self.fido.state == State::DeviceError {
            return None;
        }

        if !success {
            self.transition(Some(State::DeviceError));
            return None;
        }
        let Some(buf) = buf else {
            self.transition(Some(State::DeviceError));
            return None;
        };

        if !message.add_continuation_packet(&buf) {
            self.transition(Some(State::DeviceError));
            return None;
        }

        if !message.message_complete() {
            self.read_then(move |device, success, report_id, buf| {
                device.on_read_continuation(message, success, report_id, buf)
            });
            return None;
        }

        // Received a message from a different channel, so try again.
        if self.channel_id != message.channel_id() {
            self.read_message();
            return None;
        }

        self.message_received(message)
    }

    /// `MessageReceived`. A complete response has arrived. The callback of the
    /// transaction is returned, so that the caller runs it after the borrow of
    /// the device has ended. The state machine then moves on, if the device is
    /// still alive and there is a transaction waiting.
    fn message_received(&mut self, message: FidoHidMessage) -> Option<Deferred> {
        self.cancel_timeout();

        let cmd = message.cmd();
        let response = message.get_message_payload();
        if !matches!(
            cmd,
            FidoHidDeviceCommand::Msg
                | FidoHidDeviceCommand::Cbor
                | FidoHidDeviceCommand::Wink
                | FidoHidDeviceCommand::Error
        ) {
            // Unknown CTAPHID command.
            self.transition(Some(State::DeviceError));
            return None;
        }

        if cmd == FidoHidDeviceCommand::Error {
            if response.len() != 1 {
                // Invalid CTAPHID_ERROR payload.
                self.transition(Some(State::DeviceError));
                return None;
            }

            // HID transport layer error constants that are returned to the client.
            // https://fidoalliance.org/specs/fido-v2.0-rd-20170927/fido-client-to-authenticator-protocol-v2.0-rd-20170927.html#ctaphid-commands
            match response.first().copied() {
                // kInvalidCommand, kInvalidParameter and kInvalidLength.
                Some(0x01..=0x03) => self.transition(Some(State::MsgError)),
                // kMessageTimeout.
                Some(0x05) => self.transition(Some(State::DeviceError)),
                // kChannelBusy: retry the pending transaction after a short delay.
                // `state` is still `Busy`, so no other transaction runs meanwhile.
                Some(0x06) => {
                    debug_assert_eq!(State::Busy, self.fido.state);
                    let weak = self.weak_self.clone();
                    self.queue
                        .post_delayed(TimeDelta::from_millis(100), move || {
                            dispatch(&weak, |device| {
                                device.retry_after_channel_busy();
                                None
                            })
                        });
                }
                // Other errors.
                _ => self.transition(Some(State::DeviceError)),
            }
            return None;
        }

        debug_assert!(!self.pending_transactions.is_empty());
        let pending = self.pending_transactions.pop_front()?;
        let callback = pending.callback;
        self.current_token = INVALID_CANCEL_TOKEN;

        let weak = self.weak_self.clone();
        // The callback may call back into this object, so `state` is set ahead of
        // time.
        self.fido.state = State::Ready;
        Some(Box::new(move || {
            callback(Some(response));

            // Running `callback` may have dropped the device. Check the weak
            // reference first.
            if let Some(device) = weak.upgrade() {
                let has_pending = !device.borrow().pending_transactions.is_empty();
                if has_pending {
                    device.borrow_mut().transition(None);
                }
            }
        }))
    }

    /// `RetryAfterChannelBusy`.
    fn retry_after_channel_busy(&mut self) {
        debug_assert!(!self.pending_transactions.is_empty());
        debug_assert_eq!(State::Busy, self.fido.state);
        self.transition(Some(State::Ready));
    }

    /// `ArmTimeout`: a timer that moves the device to the error state.
    fn arm_timeout(&mut self) {
        debug_assert!(self.timeout.is_none());
        let weak = self.weak_self.clone();
        let id = self.queue.post_delayed(DEVICE_TIMEOUT, move || {
            dispatch(&weak, |device| {
                device.on_timeout();
                None
            })
        });
        self.timeout = Some(id);
    }

    /// Cancels the timer of [`FidoHidDevice::arm_timeout`], if it is armed.
    fn cancel_timeout(&mut self) {
        if let Some(id) = self.timeout.take() {
            self.queue.cancel(id);
        }
    }

    /// `OnTimeout`.
    fn on_timeout(&mut self) {
        // The timer has run, so there is nothing to cancel.
        self.timeout = None;
        self.transition(Some(State::DeviceError));
    }

    /// `WriteCancel`: sends a CTAP cancel message on the current channel.
    fn write_cancel(&self) {
        let cancel =
            FidoHidInitPacket::new(self.channel_id, FidoHidDeviceCommand::Cancel, Vec::new(), 0);
        let mut cancel_packet = cancel.get_serialized_data();
        debug_assert!(cancel_packet.len() <= usize::from(self.output_report_size));
        cancel_packet.resize(usize::from(self.output_report_size), 0);
        let Some(connection) = self.connection.clone() else {
            return;
        };
        // The write keeps a reference to the connection, so that the message is
        // written even if this device is dropped first. Pending writes are dropped
        // with the connection on some platforms.
        let keep = connection.clone();
        connection.call(move |c| {
            c.write(
                REPORT_ID,
                cancel_packet,
                Box::new(move |success| write_cancel_complete(keep, success)),
            );
        });
    }

    /// Writes a report to the connection. `handler` runs with the result, when
    /// the write has completed.
    fn write_then(
        &self,
        packet: Vec<u8>,
        handler: impl FnOnce(&mut FidoHidDevice, bool) -> Option<Deferred> + 'static,
    ) {
        let Some(connection) = self.connection.clone() else {
            return;
        };
        let weak = self.weak_self.clone();
        connection.call(move |c| {
            c.write(
                REPORT_ID,
                packet,
                Box::new(move |success| dispatch(&weak, move |device| handler(device, success))),
            );
        });
    }

    /// Reads a report from the connection. `handler` runs with the result, when
    /// the read has completed.
    fn read_then(
        &self,
        handler: impl FnOnce(&mut FidoHidDevice, bool, u8, Option<Vec<u8>>) -> Option<Deferred>
            + 'static,
    ) {
        let Some(connection) = self.connection.clone() else {
            return;
        };
        let weak = self.weak_self.clone();
        connection.call(move |c| {
            c.read(Box::new(move |success, report_id, buf| {
                dispatch(&weak, move |device| {
                    handler(device, success, report_id, buf)
                })
            }));
        });
    }

    /// `DiscoverSupportedProtocolAndDeviceInfo` for the devices that cannot
    /// handle GetInfo: they are U2F devices.
    fn force_u2f_compatibility(&self) -> bool {
        matches!(
            vid_pid_to_string(&self.device_info).as_str(),
            "10c4:8acf" // U2F Zero
                | "20a0:4287" // Nitrokey FIDO U2F
        )
    }
}

/// `WriteCancelComplete`. It holds a reference to the connection, so that the
/// write is not discarded. The C++ logs a failure, which this port does not.
fn write_cancel_complete(_connection: Rc<Remote<dyn mojom::HidConnection>>, _success: bool) {}

impl FidoDevice for FidoHidDevice {
    fn state(&self) -> &FidoDeviceState {
        &self.fido
    }

    fn state_mut(&mut self) -> &mut FidoDeviceState {
        &mut self.fido
    }

    /// `DeviceTransact`.
    fn device_transact(&mut self, command: Vec<u8>, callback: DeviceCallback) -> CancelToken {
        let token = self.fido.next_cancel_token;
        self.fido.next_cancel_token = token.wrapping_add(1);
        let command_type = if self.fido.supported_protocol == ProtocolVersion::Ctap2 {
            FidoHidDeviceCommand::Cbor
        } else {
            FidoHidDeviceCommand::Msg
        };
        self.pending_transactions.push_back(PendingTransaction {
            command_type,
            command,
            callback,
            token,
        });
        self.transition(None);
        token
    }

    /// `TryWink`.
    fn try_wink(&mut self, callback: Box<dyn FnOnce()>) {
        let token = self.fido.next_cancel_token;
        self.fido.next_cancel_token = token.wrapping_add(1);
        self.pending_transactions.push_back(PendingTransaction {
            command_type: FidoHidDeviceCommand::Wink,
            command: Vec::new(),
            callback: Box::new(move |_| callback()),
            token,
        });
        self.transition(None);
    }

    /// `Cancel`.
    fn cancel(&mut self, token: CancelToken) {
        if self.fido.state == State::Busy && self.current_token == token {
            // Sending a Cancel request makes the outstanding request return with
            // CTAP2_ERR_KEEPALIVE_CANCEL if the device is CTAP2. U2F has no cancel
            // message, so nothing is sent.
            if self.fido.supported_protocol != ProtocolVersion::Ctap2 {
                return;
            }

            match self.busy_state {
                // Send a cancel message once the transmission is complete.
                BusyState::Writing => self.busy_state = BusyState::WritingPendingCancel,
                // A cancel message is already scheduled.
                BusyState::WritingPendingCancel => {}
                // Waiting for the reply. Send the cancel message.
                BusyState::Waiting => {
                    self.busy_state = BusyState::Reading;
                    self.write_cancel();
                }
                // Either a cancel message was sent, or the response is being read.
                BusyState::Reading => {}
            }
            return;
        }

        // The request with `token` is not the current one. Remove it from the
        // pending requests, if it is there.
        let Some(position) = self
            .pending_transactions
            .iter()
            .position(|pending| pending.token == token)
        else {
            return;
        };
        let Some(pending) = self.pending_transactions.remove(position) else {
            return;
        };
        let callback = pending.callback;
        let cancel_reply = vec![CtapDeviceResponseCode::Ctap2ErrKeepAliveCancel as u8];
        self.queue.post(move || callback(Some(cancel_reply)));
    }

    fn get_id(&self) -> String {
        get_id_for_device(&self.device_info)
    }

    /// `GetDisplayName`: `usb-` and the vendor and product IDs.
    fn get_display_name(&self) -> String {
        format!("usb-{}", vid_pid_to_string(&self.device_info))
    }

    fn device_transport(&self) -> FidoTransportProtocol {
        FidoTransportProtocol::UsbHumanInterfaceDevice
    }

    fn get_weak_ptr(&self) -> Weak<RefCell<dyn FidoDevice>> {
        self.weak_self.clone()
    }

    /// `DiscoverSupportedProtocolAndDeviceInfo`. Some devices are U2F only, and
    /// they are not sent a GetInfo request. The others use the default of
    /// [`FidoDevice`], which is repeated here, since a Rust override cannot call
    /// the default body.
    fn discover_supported_protocol_and_device_info(
        &mut self,
        feature_list: &FeatureList,
        done: Box<dyn FnOnce()>,
    ) {
        if self.force_u2f_compatibility() {
            self.fido.supported_protocol = ProtocolVersion::U2f;
            debug_assert!(self.supported_protocol_is_initialized());
            done();
            return;
        }

        // The protocol is set to CTAP2 to send the GetInfo request. The callback
        // sets the right value.
        self.fido.supported_protocol = ProtocolVersion::Ctap2;
        let weak: Weak<RefCell<dyn FidoDevice>> = self.weak_self.clone();
        let feature_list = feature_list.clone();
        let command = vec![CtapRequestCommand::AuthenticatorGetInfo as u8];
        let _token = self.device_transact(
            command,
            Box::new(move |response| {
                if let Some(device) = weak.upgrade() {
                    // The device is not borrowed while `done` runs.
                    let proceed = device
                        .borrow_mut()
                        .on_device_info_received(&feature_list, response);
                    if proceed {
                        done();
                    }
                }
            }),
        );
    }
}

/// The ID of a device, `hid:` and its GUID. The C++ `GetIdForDevice`.
fn get_id_for_device(device_info: &mojom::HidDeviceInfo) -> String {
    format!("hid:{}", device_info.guid)
}

/// `VidPidToString`: the vendor and product IDs as `lsusb` formats them, as
/// two lowercase hexadecimal numbers with at least two digits each.
pub fn vid_pid_to_string(device_info: &mojom::HidDeviceInfo) -> String {
    format!(
        "{:02x}:{:02x}",
        device_info.vendor_id, device_info.product_id
    )
}

/// `FidoHidDevice::GetDisplayName`: `usb-` and the vendor and product IDs.
pub fn get_display_name(device_info: &mojom::HidDeviceInfo) -> String {
    format!("usb-{}", vid_pid_to_string(device_info))
}

/// `FidoHidDevice::GetId`: the same value as [`get_id_for_device`].
pub fn get_id(device_info: &mojom::HidDeviceInfo) -> String {
    get_id_for_device(device_info)
}

/// `FidoHidDevice::DeviceTransport`.
pub fn device_transport() -> FidoTransportProtocol {
    FidoTransportProtocol::UsbHumanInterfaceDevice
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(guid: &str, vendor_id: u16, product_id: u16) -> mojom::HidDeviceInfo {
        mojom::HidDeviceInfo {
            guid: guid.to_string(),
            vendor_id,
            product_id,
            ..Default::default()
        }
    }

    #[test]
    fn id_for_device_has_hid_prefix() {
        assert_eq!(get_id_for_device(&device("abc", 1, 2)), "hid:abc");
        assert_eq!(get_id(&device("abc", 1, 2)), "hid:abc");
    }

    #[test]
    fn vid_pid_is_lowercase_and_padded() {
        assert_eq!(vid_pid_to_string(&device("g", 0x10c4, 0x8acf)), "10c4:8acf");
        assert_eq!(vid_pid_to_string(&device("g", 0x0a, 0x0b)), "0a:0b");
    }

    #[test]
    fn display_name_has_usb_prefix() {
        assert_eq!(
            get_display_name(&device("g", 0x20a0, 0x4287)),
            "usb-20a0:4287"
        );
    }

    #[test]
    fn transport_is_usb_hid() {
        assert_eq!(
            device_transport(),
            FidoTransportProtocol::UsbHumanInterfaceDevice
        );
    }
}

#[cfg(test)]
mod scripted_tests;
