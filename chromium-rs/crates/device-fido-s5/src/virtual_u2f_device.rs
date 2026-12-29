// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/virtual_u2f_device.h` and `.cc`: a software U2F authenticator
//! for tests.
//!
//! The base class of C++ (`VirtualFidoDevice`, with its state, observers and
//! registrations) is in no crate of this tree. It is taken here as the trait
//! [`VirtualFidoBase`]. The APDU framing (`components/apdu`) is taken as the
//! trait [`ApduCodec`]. The task that posts each response is taken as
//! [`PostTask`].

use device_fido_s1::fido_constants::{
    CoseAlgorithmIdentifier, U2fApduInstruction, P1_CHECK_ONLY, P1_INDIVIDUAL_ATTESTATION,
    P1_TUP_REQUIRED_CONSUMED,
};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;

/// The first byte of a U2F registration response.
const U2F_REGISTRATION_RESPONSE_HEADER: u8 = 0x05;

/// `VirtualU2fDevice::IsTransportSupported`.
pub fn is_transport_supported(transport: FidoTransportProtocol) -> bool {
    matches!(
        transport,
        FidoTransportProtocol::UsbHumanInterfaceDevice
            | FidoTransportProtocol::BluetoothLowEnergy
            | FidoTransportProtocol::NearFieldCommunication
            | FidoTransportProtocol::Internal
            | FidoTransportProtocol::SmartCard
    )
}

/// The software key of one registration. `PrivateKey` in
/// `VirtualFidoDevice`.
pub trait U2fPrivateKey {
    /// `GetX962PublicKey`.
    fn x962_public_key(&self) -> Vec<u8>;
    /// `Sign`: the ECDSA-SHA-256 signature of `message`.
    fn sign(&self, message: &[u8]) -> Vec<u8>;
}

/// `VirtualFidoDevice::RegistrationData`, as the U2F device uses it.
#[derive(Debug)]
pub struct RegistrationData<K> {
    pub private_key: K,
    pub application_parameter: Vec<u8>,
    /// The signature counter, if the registration has one.
    pub counter: Option<u32>,
    pub is_u2f: bool,
}

/// One APDU status word, from `components/apdu`.
pub trait ApduCodec {
    /// A parsed `ApduCommand`.
    type Command;
    /// `ApduResponse::Status`.
    type Status: Copy;

    /// `ApduCommand::CreateFromMessage`.
    fn parse_command(&self, message: &[u8]) -> Option<Self::Command>;
    /// `ApduCommand::ins()`.
    fn ins(&self, command: &Self::Command) -> u8;
    /// `ApduCommand::p1()`.
    fn p1(&self, command: &Self::Command) -> u8;
    /// `ApduCommand::p2()`.
    fn p2(&self, command: &Self::Command) -> u8;
    /// `ApduCommand::data()`.
    fn data<'a>(&self, command: &'a Self::Command) -> &'a [u8];
    /// `ApduResponse(data, status).GetEncodedResponse()`.
    fn encode_response(&self, data: Vec<u8>, status: Self::Status) -> Vec<u8>;
    /// `SW_NO_ERROR`.
    fn sw_no_error(&self) -> Self::Status;
    /// `SW_WRONG_LENGTH`.
    fn sw_wrong_length(&self) -> Self::Status;
    /// `SW_WRONG_DATA`.
    fn sw_wrong_data(&self) -> Self::Status;
    /// `SW_INS_NOT_SUPPORTED`.
    fn sw_ins_not_supported(&self) -> Self::Status;
}

/// The part of `VirtualFidoDevice` that the U2F device calls.
pub trait VirtualFidoBase {
    /// The software key type of a registration.
    type Key: U2fPrivateKey;

    /// `mutable_state()->transport`.
    fn transport(&self) -> FidoTransportProtocol;
    /// `mutable_state()->simulate_invalid_response`.
    fn simulate_invalid_response(&self) -> bool;
    /// `mutable_state()->u2f_invalid_public_key`.
    fn u2f_invalid_public_key(&self) -> bool;
    /// `mutable_state()->u2f_invalid_signature`.
    fn u2f_invalid_signature(&self) -> bool;
    /// `PrivateKey(CoseAlgorithmIdentifier::kEs256)`: a new key.
    fn new_key(&self, algorithm: CoseAlgorithmIdentifier) -> Self::Key;
    /// `SHA256`, on the primitives of the base.
    fn sha256(&self, data: &[u8]) -> [u8; 32];
    /// `crypto::sign::Sign(ECDSA_SHA256, GetAttestationKey(), message)`. The
    /// implementation must check that the attestation key is an EC key, which
    /// the C++ `CHECK(key && key->IsEc())` does before it signs.
    fn sign_with_attestation_key(&self, message: &[u8]) -> Vec<u8>;
    /// `SimulatePress()`: returns false if the press was cancelled.
    fn simulate_press(&mut self) -> bool;
    /// `GenerateAttestationCertificate`. `None` if the certificate cannot be
    /// made.
    fn generate_attestation_certificate(
        &self,
        individual_attestation_requested: bool,
        include_transports: bool,
    ) -> Option<Vec<u8>>;
    /// `StoreNewKey`.
    fn store_new_key(&mut self, key_handle: &[u8], registration: RegistrationData<Self::Key>);
    /// `FindRegistrationData`: the registration of `key_handle` for
    /// `application_parameter`, if there is one.
    fn find_registration_data(
        &mut self,
        key_handle: &[u8],
        application_parameter: &[u8],
    ) -> Option<&mut RegistrationData<Self::Key>>;
    /// `NotifyAssertion`: the base finds the registration again, after the
    /// counter has changed.
    fn notify_assertion(&mut self, key_handle: &[u8], application_parameter: &[u8]);
}

/// `base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask`.
pub trait PostTask {
    fn post(&self, task: Box<dyn FnOnce()>);
}

/// `device::VirtualU2fDevice`.
pub struct VirtualU2fDevice<B: VirtualFidoBase, A: ApduCodec> {
    base: B,
    apdu: A,
}

impl<B: VirtualFidoBase, A: ApduCodec> VirtualU2fDevice<B, A> {
    /// `VirtualU2fDevice(scoped_refptr<State> state)`. The C++ DCHECK on the
    /// transport is a `debug_assert!`.
    pub fn new(base: B, apdu: A) -> Self {
        debug_assert!(is_transport_supported(base.transport()));
        VirtualU2fDevice { base, apdu }
    }

    /// `VirtualU2fDevice::Cancel`: does nothing.
    pub fn cancel(&self, _cancel_token: u32) {}

    /// `VirtualU2fDevice()`: the default state of the base and of the APDU
    /// codec. As in C++, the transport is not checked here.
    pub fn new_default() -> Self
    where
        B: Default,
        A: Default,
    {
        VirtualU2fDevice {
            base: B::default(),
            apdu: A::default(),
        }
    }

    /// `VirtualU2fDevice::DeviceTransact`. Parses the command and answers it.
    /// The answer goes to `cb` through `post`, as in C++, so that the
    /// callback does not run inside the call. A malformed command is answered
    /// with `SW_INS_NOT_SUPPORTED`. The result is 0, which is the cancel token
    /// that C++ returns.
    pub fn device_transact<F>(&mut self, command: &[u8], cb: F, post: &dyn PostTask) -> u32
    where
        F: FnOnce(Option<Vec<u8>>) + 'static,
    {
        // If malformed U2F request is received, respond with error immediately.
        let Some(parsed_command) = self.apdu.parse_command(command) else {
            let status = self.apdu.sw_ins_not_supported();
            let response = self.apdu.encode_response(Vec::new(), status);
            post.post(Box::new(move || cb(Some(response))));
            return 0;
        };

        if self.base.simulate_invalid_response() {
            let nonsense = vec![1, 2, 3];
            let status = self.apdu.sw_no_error();
            let response = self.apdu.encode_response(nonsense, status);
            post.post(Box::new(move || cb(Some(response))));
            return 0;
        }

        let ins = self.apdu.ins(&parsed_command);
        let p1 = self.apdu.p1(&parsed_command);
        let p2 = self.apdu.p2(&parsed_command);
        let data = self.apdu.data(&parsed_command).to_vec();

        let response = if ins == U2fApduInstruction::Version as u8 {
            // Version request is defined by the U2F spec, but is never used in
            // production code.
            None
        } else if ins == U2fApduInstruction::Register as u8 {
            self.do_register(ins, p1, p2, &data)
        } else if ins == U2fApduInstruction::Sign as u8 {
            self.do_sign(ins, p1, p2, &data)
        } else {
            let status = self.apdu.sw_ins_not_supported();
            Some(self.apdu.encode_response(Vec::new(), status))
        };

        if let Some(response) = response {
            // Call `cb` via the task runner because `AuthenticatorImpl` does
            // not support callback hairpinning.
            post.post(Box::new(move || cb(Some(response))));
        }
        0
    }

    /// `ErrorStatus`: the encoded response with no data.
    fn error_status(&self, status: A::Status) -> Option<Vec<u8>> {
        Some(self.apdu.encode_response(Vec::new(), status))
    }

    /// `VirtualU2fDevice::DoRegister`.
    fn do_register(&mut self, _ins: u8, p1: u8, _p2: u8, data: &[u8]) -> Option<Vec<u8>> {
        if data.len() != 64 {
            let status = self.apdu.sw_wrong_length();
            return self.error_status(status);
        }
        if !self.base.simulate_press() {
            return None;
        }
        let (challenge_param, application_parameter) = data.split_at(32);

        // Create key to register.
        // Note: Non-deterministic, you need to mock this out if you rely on
        // deterministic behavior.
        let private_key = self.base.new_key(CoseAlgorithmIdentifier::Es256);
        let mut x962 = private_key.x962_public_key();
        if self.base.u2f_invalid_public_key() {
            // Flip a bit in the x-coordinate, which will push the point off
            // the curve.
            if let Some(byte) = x962.get_mut(10) {
                *byte ^= 1;
            }
        }

        // Our key handles are simple hashes of the public key.
        let key_handle = self.base.sha256(&x962);

        // Data to be signed.
        let mut sign_buffer = Vec::with_capacity(
            1 + application_parameter.len() + challenge_param.len() + key_handle.len() + x962.len(),
        );
        sign_buffer.push(0x00);
        sign_buffer.extend_from_slice(application_parameter);
        sign_buffer.extend_from_slice(challenge_param);
        sign_buffer.extend_from_slice(&key_handle);
        sign_buffer.extend_from_slice(&x962);

        // Sign with attestation key.
        let sig = self.base.sign_with_attestation_key(&sign_buffer);

        // The spec says that the other bits of P1 should be zero. However,
        // Chrome sends Test User Presence (0x03) so we ignore those bits.
        let individual_attestation_requested = p1 & P1_INDIVIDUAL_ATTESTATION != 0;
        let Some(attestation_cert) = self
            .base
            .generate_attestation_certificate(individual_attestation_requested, true)
        else {
            let status = self.apdu.sw_ins_not_supported();
            return self.error_status(status);
        };

        // U2F response data.
        let mut response = Vec::with_capacity(
            1 + x962.len() + 1 + key_handle.len() + attestation_cert.len() + sig.len(),
        );
        response.push(U2F_REGISTRATION_RESPONSE_HEADER);
        response.extend_from_slice(&x962);
        response.push(key_handle.len() as u8);
        response.extend_from_slice(&key_handle);
        response.extend_from_slice(&attestation_cert);
        response.extend_from_slice(&sig);

        let registration = RegistrationData {
            private_key,
            application_parameter: application_parameter.to_vec(),
            // The signature counter starts at 1.
            counter: Some(1),
            is_u2f: true,
        };
        self.base.store_new_key(&key_handle, registration);

        let status = self.apdu.sw_no_error();
        Some(self.apdu.encode_response(response, status))
    }

    /// `VirtualU2fDevice::DoSign`.
    fn do_sign(&mut self, _ins: u8, p1: u8, p2: u8, data: &[u8]) -> Option<Vec<u8>> {
        if !(p1 == P1_CHECK_ONLY
            || p1 == P1_TUP_REQUIRED_CONSUMED
            || p1 == P1_INDIVIDUAL_ATTESTATION)
            || p2 != 0
        {
            let status = self.apdu.sw_wrong_data();
            return self.error_status(status);
        }
        if !self.base.simulate_press() {
            return None;
        }
        if data.len() < 32 + 32 + 1 {
            let status = self.apdu.sw_wrong_length();
            return self.error_status(status);
        }
        let (challenge_param, after_challenge) = data.split_at(32);
        let (application_parameter, after_application) = after_challenge.split_at(32);
        let (key_handle_length, key_handle) = after_application.split_at(1);
        if key_handle.len() != usize::from(key_handle_length[0]) {
            let status = self.apdu.sw_wrong_length();
            return self.error_status(status);
        }

        let Some(registration) = self
            .base
            .find_registration_data(key_handle, application_parameter)
        else {
            let status = self.apdu.sw_wrong_data();
            return self.error_status(status);
        };
        if let Some(counter) = registration.counter.as_mut() {
            *counter = counter.wrapping_add(1);
        }

        // First create the part of the response that gets signed over.
        let mut response = Vec::new();
        response.push(0x01); // Always pretend we got a touch.
        let counter_value = registration.counter.unwrap_or(0);
        response.extend_from_slice(&counter_value.to_be_bytes());

        let mut sign_buffer = Vec::with_capacity(
            application_parameter.len() + response.len() + challenge_param.len(),
        );
        sign_buffer.extend_from_slice(application_parameter);
        sign_buffer.extend_from_slice(&response);
        sign_buffer.extend_from_slice(challenge_param);

        // Sign with credential key.
        let mut sig = registration.private_key.sign(&sign_buffer);
        if self.base.u2f_invalid_signature() {
            // Flip a bit in the ASN.1 header to make the signature structurally
            // invalid.
            if let Some(byte) = sig.get_mut(0) {
                *byte ^= 1;
            }
        }

        // Add signature for full response.
        response.extend_from_slice(&sig);

        self.base
            .notify_assertion(key_handle, application_parameter);
        let status = self.apdu.sw_no_error();
        Some(self.apdu.encode_response(response, status))
    }
}
