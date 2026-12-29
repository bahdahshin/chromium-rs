// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/virtual_u2f_device_unittest.cc`.
//!
//! The C++ test destroys the device from inside its `simulate_press_callback`.
//! Rust does not let the caller drop a value while a method of it runs, so the
//! port records the moment at which C++ would destroy the device (inside
//! `SimulatePress`) in a shared flag. The test checks that the flag was set,
//! that the device still answers, and that each answer is posted.
//!
//! The base class `VirtualFidoDevice` and the APDU framing are in no crate, so
//! they are fakes here. The fake SHA-256 returns a fixed digest; the test does
//! not check any byte of the key handle.

use super::virtual_u2f_device::{
    ApduCodec, PostTask, RegistrationData, U2fPrivateKey, VirtualFidoBase, VirtualU2fDevice,
};
use device_fido_s1::fido_constants::CoseAlgorithmIdentifier;
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

const SW_NO_ERROR: u16 = 0x9000;
const SW_WRONG_LENGTH: u16 = 0x6700;
const SW_WRONG_DATA: u16 = 0x6A80;
const SW_INS_NOT_SUPPORTED: u16 = 0x6D00;

/// The challenge parameter of `fido_test_data.h` (`kClientDataHash`).
const CHALLENGE: [u8; 32] = [
    0x8d, 0xd8, 0x74, 0x4d, 0x79, 0x03, 0xb0, 0xa3, 0x53, 0x8a, 0x49, 0xea, 0xfa, 0xae, 0xc8, 0x33,
    0xac, 0xbf, 0xd2, 0x85, 0xa5, 0xdf, 0x44, 0x03, 0xa2, 0x0e, 0x4e, 0x13, 0xe3, 0xd5, 0x3e, 0x50,
];

/// The application parameter of the test commands in `fido_test_data.h`.
const APPLICATION: [u8; 32] = [
    0x11, 0x94, 0x22, 0x8d, 0xa8, 0xfd, 0xbd, 0xee, 0xfd, 0x26, 0x1b, 0xd7, 0xb6, 0x59, 0x5c, 0xfd,
    0x70, 0xa5, 0x0d, 0x70, 0xc6, 0x40, 0x7b, 0xcf, 0x01, 0x3d, 0xe9, 0x6d, 0x4e, 0xfb, 0x17, 0xde,
];

/// `kU2fRegisterCommandApdu`: the header, a 3-byte Lc of 0x40, the challenge
/// and application parameters, and the two-byte maximum response length.
fn register_command() -> Vec<u8> {
    let mut command = vec![0x00, 0x01, 0x03, 0x00, 0x00, 0x00, 0x40];
    command.extend_from_slice(&CHALLENGE);
    command.extend_from_slice(&APPLICATION);
    command.extend_from_slice(&[0x00, 0x00]);
    command
}

/// `kU2fSignCommandApduWithKeyAlpha`: the header, a 3-byte Lc of 0x42, the
/// challenge and application parameters, the key handle length, the key
/// handle (`kKeyHandleAlpha` is `0xEA`), and the maximum response length.
fn sign_command_with_key_alpha() -> Vec<u8> {
    let mut command = vec![0x00, 0x02, 0x03, 0x00, 0x00, 0x00, 0x42];
    command.extend_from_slice(&CHALLENGE);
    command.extend_from_slice(&APPLICATION);
    command.push(0x01);
    command.push(0xEA);
    command.extend_from_slice(&[0x00, 0x00]);
    command
}

/// Parses the short and extended forms of the header used by the test
/// commands. It stands in for `components/apdu`.
#[derive(Default)]
struct FakeApdu;

struct FakeCommand {
    ins: u8,
    p1: u8,
    p2: u8,
    data: Vec<u8>,
}

impl ApduCodec for FakeApdu {
    type Command = FakeCommand;
    type Status = u16;

    fn parse_command(&self, message: &[u8]) -> Option<FakeCommand> {
        let header = message.get(..7)?;
        let lc =
            (usize::from(header[4]) << 16) | (usize::from(header[5]) << 8) | usize::from(header[6]);
        let data = message.get(7..7usize.checked_add(lc)?)?.to_vec();
        Some(FakeCommand {
            ins: header[1],
            p1: header[2],
            p2: header[3],
            data,
        })
    }

    fn ins(&self, command: &FakeCommand) -> u8 {
        command.ins
    }

    fn p1(&self, command: &FakeCommand) -> u8 {
        command.p1
    }

    fn p2(&self, command: &FakeCommand) -> u8 {
        command.p2
    }

    fn data<'a>(&self, command: &'a FakeCommand) -> &'a [u8] {
        &command.data
    }

    fn encode_response(&self, mut data: Vec<u8>, status: u16) -> Vec<u8> {
        data.extend_from_slice(&status.to_be_bytes());
        data
    }

    fn sw_no_error(&self) -> u16 {
        SW_NO_ERROR
    }

    fn sw_wrong_length(&self) -> u16 {
        SW_WRONG_LENGTH
    }

    fn sw_wrong_data(&self) -> u16 {
        SW_WRONG_DATA
    }

    fn sw_ins_not_supported(&self) -> u16 {
        SW_INS_NOT_SUPPORTED
    }
}

/// A software key with a fixed public key. It stands in for the EC key of
/// `PrivateKey`.
struct FakeKey;

impl U2fPrivateKey for FakeKey {
    fn x962_public_key(&self) -> Vec<u8> {
        let mut key = vec![0x04];
        key.extend_from_slice(&[0x33; 64]);
        key
    }

    fn sign(&self, _message: &[u8]) -> Vec<u8> {
        vec![0x30, 0x02, 0x00, 0x00]
    }
}

/// The base of the device. `simulate_press` sets `press_ran`, which is where
/// the C++ test destroys the device.
struct FakeBase {
    press_ran: Rc<Cell<bool>>,
    registrations: HashMap<Vec<u8>, RegistrationData<FakeKey>>,
}

impl Default for FakeBase {
    fn default() -> Self {
        FakeBase {
            press_ran: Rc::new(Cell::new(false)),
            registrations: HashMap::new(),
        }
    }
}

impl VirtualFidoBase for FakeBase {
    type Key = FakeKey;

    fn transport(&self) -> FidoTransportProtocol {
        FidoTransportProtocol::UsbHumanInterfaceDevice
    }

    fn simulate_invalid_response(&self) -> bool {
        false
    }

    fn u2f_invalid_public_key(&self) -> bool {
        false
    }

    fn u2f_invalid_signature(&self) -> bool {
        false
    }

    fn new_key(&self, _algorithm: CoseAlgorithmIdentifier) -> FakeKey {
        FakeKey
    }

    fn sha256(&self, _data: &[u8]) -> [u8; 32] {
        [0x5a; 32]
    }

    fn sign_with_attestation_key(&self, _message: &[u8]) -> Vec<u8> {
        vec![0x30, 0x02, 0x00, 0x00]
    }

    fn simulate_press(&mut self) -> bool {
        self.press_ran.set(true);
        true
    }

    fn generate_attestation_certificate(
        &self,
        _individual_attestation_requested: bool,
        _include_transports: bool,
    ) -> Option<Vec<u8>> {
        Some(vec![0x30, 0x00])
    }

    fn store_new_key(&mut self, key_handle: &[u8], registration: RegistrationData<FakeKey>) {
        self.registrations.insert(key_handle.to_vec(), registration);
    }

    fn find_registration_data(
        &mut self,
        key_handle: &[u8],
        application_parameter: &[u8],
    ) -> Option<&mut RegistrationData<FakeKey>> {
        let registration = self.registrations.get_mut(key_handle)?;
        if registration.application_parameter == application_parameter {
            Some(registration)
        } else {
            None
        }
    }

    fn notify_assertion(&mut self, _key_handle: &[u8], _application_parameter: &[u8]) {}
}

/// Holds the posted tasks until the test runs them, as a task runner does.
#[derive(Default)]
struct TaskQueue {
    tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl PostTask for TaskQueue {
    fn post(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push(task);
    }
}

impl TaskQueue {
    fn run_all(&self) {
        let tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        for task in tasks {
            task();
        }
    }
}

type Device = VirtualU2fDevice<FakeBase, FakeApdu>;

fn make_device(press_ran: Rc<Cell<bool>>) -> Device {
    let base = FakeBase {
        press_ran,
        ..FakeBase::default()
    };
    VirtualU2fDevice::new(base, FakeApdu)
}

/// Sends `command` and returns what the callback received, after the posted
/// tasks have run.
fn send_command(device: &mut Device, command: &[u8], queue: &TaskQueue) -> Vec<Option<Vec<u8>>> {
    let responses = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&responses);
    device.device_transact(
        command,
        move |response| sink.borrow_mut().push(response),
        queue,
    );
    queue.run_all();
    let received = responses.borrow().clone();
    received
}

// Tests that destroying the virtual device from the |simulate_press_callback|
// does not crash.
#[test]
fn destroy_inside_simulate_press_callback() {
    let queue = TaskQueue::default();

    // The first device is destroyed inside the press callback of a register.
    let press_ran = Rc::new(Cell::new(false));
    let mut device = make_device(Rc::clone(&press_ran));
    let responses = send_command(&mut device, &register_command(), &queue);
    assert!(press_ran.get());
    assert_eq!(responses.len(), 1);
    let response = responses[0].as_ref().expect("register is answered");
    assert_eq!(response[0], 0x05);
    assert_eq!(&response[response.len() - 2..], &[0x90, 0x00]);
    drop(device);

    // The second device is destroyed inside the press callback of a sign.
    // There is no registration, so the answer is SW_WRONG_DATA.
    let press_ran = Rc::new(Cell::new(false));
    let mut device = make_device(Rc::clone(&press_ran));
    let responses = send_command(&mut device, &sign_command_with_key_alpha(), &queue);
    assert!(press_ran.get());
    assert_eq!(responses, vec![Some(vec![0x6A, 0x80])]);
}

#[test]
fn default_constructor_answers_commands() {
    let queue = TaskQueue::default();
    let mut device: Device = VirtualU2fDevice::new_default();
    // INS 0x04 is not a U2F instruction, so the answer is SW_INS_NOT_SUPPORTED.
    let command = [0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00];
    let responses = send_command(&mut device, &command, &queue);
    assert_eq!(responses, vec![Some(vec![0x6D, 0x00])]);
}
