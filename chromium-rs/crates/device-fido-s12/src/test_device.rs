// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A [`FidoDevice`] for the unit tests of this crate: the stand-in of the C++
//! `MockFidoDevice` of `device/fido/mock_fido_device.h`.
//!
//! The test says which commands the device gets and what it answers, in order,
//! as the C++ `Expect*` functions do. A command that the test did not expect is
//! recorded in `unexpected` and answered with no response. `verify` checks that
//! every expectation was met, that no command was unexpected, and that a wink
//! happened when the test asked for one.
//!
//! As in C++, a response runs on the next task of the current queue, and a wink
//! runs its callback at once. Set `respond_at_once` to run the response inside
//! `device_transact`, which is the case that a task must survive without a
//! borrow across the device call.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_types::ProtocolVersion;
use device_fido_s5::authenticator_get_info_response::AuthenticatorGetInfoResponse;
use device_fido_s6::device_response_converter::read_ctap_get_info_response;
use device_fido_s8::device_operation::current_default;
use device_fido_s8::fido_device::{CancelToken, DeviceCallback, FidoDevice, FidoDeviceState};

use crate::test_data::TEST_AUTHENTICATOR_GET_INFO_RESPONSE;

/// One expected command of a [`MockFidoDevice`].
#[derive(Debug)]
enum Expected {
    /// A CTAP2 command with this command byte.
    Ctap2 {
        command: u8,
        response: Option<Vec<u8>>,
    },
    /// A command with exactly these bytes, such as a U2F APDU.
    Request {
        request: Vec<u8>,
        response: Option<Vec<u8>>,
    },
}

/// Runs the tasks of the current queue until none is left, including the
/// delayed ones, which the retries of the operation use.
pub fn run_all_tasks() {
    let queue = current_default();
    for _ in 0..100 {
        queue.run_until_idle();
        if queue.pending_count() == 0 {
            return;
        }
        queue.fast_forward_by(TimeDelta::from_secs(1));
    }
    panic!("the tasks did not finish");
}

/// A device whose commands and answers the test sets.
pub struct MockFidoDevice {
    state: FidoDeviceState,
    transport: FidoTransportProtocol,
    expected: VecDeque<Expected>,
    expect_wink: bool,
    /// The number of winks.
    pub winks: usize,
    /// Every command that the device got, in order.
    pub sent: Vec<Vec<u8>>,
    /// The commands that had no expectation, or another one than expected.
    pub unexpected: Vec<Vec<u8>>,
    /// Whether a response runs inside `device_transact`, not on the next task.
    pub respond_at_once: bool,
    weak_self: Weak<RefCell<MockFidoDevice>>,
}

impl MockFidoDevice {
    fn new(
        supported_protocol: ProtocolVersion,
        device_info: Option<AuthenticatorGetInfoResponse>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            let state = FidoDeviceState {
                supported_protocol,
                device_info,
                ..FidoDeviceState::default()
            };
            RefCell::new(Self {
                state,
                transport: FidoTransportProtocol::UsbHumanInterfaceDevice,
                expected: VecDeque::new(),
                expect_wink: false,
                winks: 0,
                sent: Vec::new(),
                unexpected: Vec::new(),
                respond_at_once: false,
                weak_self: weak.clone(),
            })
        })
    }

    /// `MockFidoDevice::MakeU2f()`: a U2F device, after the GetInfo discovery.
    pub fn make_u2f() -> Rc<RefCell<Self>> {
        Self::new(ProtocolVersion::U2f, None)
    }

    /// `MockFidoDevice::MakeCtap(device_info)`: a CTAP2 device. Without device
    /// info, the device reports the test GetInfo response of the C++ test data.
    pub fn make_ctap(device_info: Option<AuthenticatorGetInfoResponse>) -> Rc<RefCell<Self>> {
        let device_info = device_info.unwrap_or_else(|| {
            read_ctap_get_info_response(
                &FeatureList::default(),
                TEST_AUTHENTICATOR_GET_INFO_RESPONSE,
            )
            .expect("the test GetInfo response parses")
        });
        Self::new(ProtocolVersion::Ctap2, Some(device_info))
    }

    /// `ExpectWinkedAtLeastOnce()`.
    pub fn expect_winked_at_least_once(&mut self) {
        self.expect_wink = true;
    }

    /// `ExpectCtap2CommandAndRespondWith()`: the next command is a CTAP2 command
    /// with byte `command`, and it gets `response`, or no response.
    pub fn expect_ctap2_command_and_respond_with(
        &mut self,
        command: u8,
        response: Option<Vec<u8>>,
    ) {
        self.expected
            .push_back(Expected::Ctap2 { command, response });
    }

    /// `ExpectRequestAndRespondWith()`: the next command is `request`, and it
    /// gets `response`, or no response.
    pub fn expect_request_and_respond_with(&mut self, request: &[u8], response: Option<Vec<u8>>) {
        self.expected.push_back(Expected::Request {
            request: request.to_vec(),
            response,
        });
    }

    /// Checks the expectations, and panics if one is not met.
    pub fn verify(&self) {
        assert!(
            self.expected.is_empty(),
            "expected commands not sent: {:?}",
            self.expected
        );
        assert!(
            self.unexpected.is_empty(),
            "unexpected commands: {:?}",
            self.unexpected
        );
        if self.expect_wink {
            assert!(self.winks >= 1, "the device was not winked");
        }
    }
}

impl FidoDevice for MockFidoDevice {
    fn state(&self) -> &FidoDeviceState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut FidoDeviceState {
        &mut self.state
    }

    fn device_transact(&mut self, command: Vec<u8>, callback: DeviceCallback) -> CancelToken {
        self.sent.push(command.clone());
        let response = match self.expected.pop_front() {
            Some(Expected::Ctap2 {
                command: expected,
                response,
            }) if command.first() == Some(&expected) => response,
            Some(Expected::Request { request, response }) if request == command => response,
            _ => {
                self.unexpected.push(command);
                None
            }
        };
        if self.respond_at_once {
            callback(response);
        } else {
            current_default().post(move || callback(response));
        }
        let token = self.state.next_cancel_token;
        self.state.next_cancel_token = self.state.next_cancel_token.wrapping_add(1);
        token
    }

    fn try_wink(&mut self, callback: Box<dyn FnOnce()>) {
        self.winks += 1;
        callback();
    }

    fn cancel(&mut self, _token: CancelToken) {}

    fn get_id(&self) -> String {
        "mock-device".to_string()
    }

    fn device_transport(&self) -> FidoTransportProtocol {
        self.transport
    }

    fn get_weak_ptr(&self) -> Weak<RefCell<dyn FidoDevice>> {
        self.weak_self.clone()
    }
}
