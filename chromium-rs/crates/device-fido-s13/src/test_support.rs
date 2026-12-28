//! Test helpers shared by the tests of this crate: a scripted device, the
//! key library and PIN environment of the fakes, and the task runner.
//!
//! The C++ tests use `MockFidoDevice`, `VirtualCtap2Device` and the
//! `TaskEnvironment`. The mock here is scripted in the same way: the expected
//! commands come in order, and each is answered on a later task.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use crypto_s1::primitives::Primitives;
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
use crypto_s2::keypair::{PrivateKey, PublicKey};
use device_fido_s1::fido_constants::{PinUvAuthProtocol, P256_X962_LENGTH};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_types::ProtocolVersion;
use device_fido_s3::pin::{KeyAgreementResponse, PinEnvironment};
use device_fido_s3::pin_internal::{Protocol, ProtocolVersions};
use device_fido_s5::authenticator_get_info_response::AuthenticatorGetInfoResponse;
use device_fido_s6::device_response_converter::read_ctap_get_info_response;
use device_fido_s8::device_operation::current_default;
use device_fido_s8::fido_device::{CancelToken, DeviceCallback, FidoDevice, FidoDeviceState};

use crate::test_data::TEST_AUTHENTICATOR_GET_INFO_RESPONSE;

/// What a scripted command must be.
pub(crate) enum Expected {
    /// The exact bytes of the command.
    Request(Vec<u8>),
    /// A CTAP2 command with this first byte.
    Ctap2(u8),
}

/// A device whose commands the test scripts, as the C++ `MockFidoDevice`.
pub(crate) struct MockFidoDevice {
    state: FidoDeviceState,
    expected: VecDeque<(Expected, Option<Vec<u8>>)>,
    expect_wink: bool,
    /// The number of winks.
    pub(crate) winks: usize,
    /// The commands that had no expectation, or another one than expected.
    pub(crate) unexpected: Vec<Vec<u8>>,
    weak_self: Weak<RefCell<MockFidoDevice>>,
}

impl MockFidoDevice {
    fn new(state: FidoDeviceState) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                state,
                expected: VecDeque::new(),
                expect_wink: false,
                winks: 0,
                unexpected: Vec::new(),
                weak_self: weak.clone(),
            })
        })
    }

    /// `MockFidoDevice::MakeU2f()`: a U2F device.
    pub(crate) fn make_u2f() -> Rc<RefCell<Self>> {
        Self::new(FidoDeviceState {
            supported_protocol: ProtocolVersion::U2f,
            ..FidoDeviceState::default()
        })
    }

    /// A CTAP2 device, with no device info. Its supported protocol is CTAP2, as
    /// the device of the C++ `MakeCtap` once it has its device info.
    pub(crate) fn make_ctap() -> Rc<RefCell<Self>> {
        Self::make_ctap_with_info(None)
    }

    /// `MockFidoDevice::MakeCtap(device_info)`. The device info is the GetInfo
    /// response that `read_ctap_get_info_response` reads from `info`, or else
    /// the test GetInfo response of the C++ test data.
    pub(crate) fn make_ctap_with_info(info: Option<&[u8]>) -> Rc<RefCell<Self>> {
        let device_info: AuthenticatorGetInfoResponse = read_ctap_get_info_response(
            &FeatureList::default(),
            info.unwrap_or(TEST_AUTHENTICATOR_GET_INFO_RESPONSE),
        )
        .expect("the GetInfo response of the test data parses");
        Self::make_ctap_with_device_info(device_info)
    }

    /// `MockFidoDevice::MakeCtap(device_info)` for a device info that the test
    /// has changed.
    pub(crate) fn make_ctap_with_device_info(
        device_info: AuthenticatorGetInfoResponse,
    ) -> Rc<RefCell<Self>> {
        Self::new(FidoDeviceState {
            supported_protocol: ProtocolVersion::Ctap2,
            device_info: Some(device_info),
            ..FidoDeviceState::default()
        })
    }

    /// `ExpectWinkedAtLeastOnce()`.
    pub(crate) fn expect_winked_at_least_once(&mut self) {
        self.expect_wink = true;
    }

    /// `ExpectRequestAndRespondWith()`: the next command is `request`, and it
    /// gets `response`, or no response.
    pub(crate) fn expect_request_and_respond_with(
        &mut self,
        request: &[u8],
        response: Option<&[u8]>,
    ) {
        self.expected.push_back((
            Expected::Request(request.to_vec()),
            response.map(<[u8]>::to_vec),
        ));
    }

    /// `ExpectCtap2CommandAndRespondWith()`: the next command is the CTAP2
    /// command `command`, and it gets `response`, or no response.
    pub(crate) fn expect_ctap2_command_and_respond_with(
        &mut self,
        command: u8,
        response: Option<&[u8]>,
    ) {
        self.expected
            .push_back((Expected::Ctap2(command), response.map(<[u8]>::to_vec)));
    }

    /// Checks that every expected command was sent, that no other command was,
    /// and that the device was winked when the test expected it.
    pub(crate) fn verify(&self) {
        assert!(self.expected.is_empty(), "expected commands not sent");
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
        let response = match self.expected.pop_front() {
            Some((Expected::Request(request), response)) if request == command => response,
            Some((Expected::Ctap2(expected), response)) if command.first() == Some(&expected) => {
                response
            }
            _ => {
                self.unexpected.push(command);
                None
            }
        };
        // The answer comes on a later task, as a device's does.
        current_default().post(move || callback(response));
        0
    }

    fn try_wink(&mut self, callback: Box<dyn FnOnce()>) {
        self.winks += 1;
        callback();
    }

    fn cancel(&mut self, _token: CancelToken) {}

    fn get_id(&self) -> String {
        "mock-fido-device".to_string()
    }

    fn device_transport(&self) -> FidoTransportProtocol {
        FidoTransportProtocol::UsbHumanInterfaceDevice
    }

    fn get_weak_ptr(&self) -> Weak<RefCell<dyn FidoDevice>> {
        self.weak_self.clone()
    }
}

/// Runs the tasks until none is left, including the delayed retries.
pub(crate) fn run_tasks() {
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

/// The DER key library: only the signature check is real.
/// A key library that checks a signature as `ECDSA_SIG_from_bytes` does for
/// the DER that the sign tests send: exactly one SEQUENCE of two INTEGERs. The
/// other methods are not used by the sign operation.
pub(crate) struct DerKeyLibrary;

/// Reads one DER element with a short length. Returns its contents and the
/// rest of the input.
fn der_element(input: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    let (&found, rest) = input.split_first()?;
    if found != tag {
        return None;
    }
    let (&len, rest) = rest.split_first()?;
    if len == 0 || len >= 0x80 || usize::from(len) > rest.len() {
        return None;
    }
    Some(rest.split_at(usize::from(len)))
}

/// The big-endian value of a DER INTEGER, with leading zero bytes removed.
fn der_integer_value(integer: &[u8]) -> Option<Vec<u8>> {
    if integer.is_empty() || integer[0] & 0x80 != 0 {
        return None;
    }
    let first_non_zero = integer.iter().position(|&byte| byte != 0)?;
    Some(integer[first_non_zero..].to_vec())
}

impl KeyLibrary for DerKeyLibrary {
    type Key = ();

    fn key_id(&self, _key: &()) -> KeyId {
        KeyId::Other
    }

    fn ec_curve(&self, _key: &()) -> Option<Curve> {
        None
    }

    fn key_bits(&self, _key: &()) -> usize {
        0
    }

    fn key_size(&self, _key: &()) -> usize {
        0
    }

    fn ec_order_bits(&self, _curve: Curve) -> usize {
        0
    }

    fn generate_rsa(&self, _bits: usize) -> Option<()> {
        None
    }

    fn generate(&self, _algorithm: Algorithm) -> Option<()> {
        None
    }

    fn ecdsa_sig_from_der(&self, der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let (sequence, rest) = der_element(der, 0x30)?;
        if !rest.is_empty() {
            return None;
        }
        let (r, after_r) = der_element(sequence, 0x02)?;
        let (s, after_s) = der_element(after_r, 0x02)?;
        if !after_s.is_empty() {
            return None;
        }
        Some((der_integer_value(r)?, der_integer_value(s)?))
    }

    fn ecdsa_sig_to_der(&self, _r: &[u8], _s: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn private_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<Self::Key> {
        None
    }

    fn subject_public_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<Self::Key> {
        None
    }

    fn rsa_private_key_from_bytes(&self, _input: &[u8]) -> Option<Self::Key> {
        None
    }

    fn parse_ec_p256_private_key(&self, _input: &mut &[u8]) -> Option<Self::Key> {
        None
    }

    fn ec_private_scalar_from_bytes(&self, _curve: Curve, _scalar: &[u8]) -> Option<Self::Key> {
        None
    }

    fn raw_private_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<Self::Key> {
        None
    }

    fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<Self::Key> {
        None
    }

    fn raw_public_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<Self::Key> {
        None
    }

    fn ec_uncompressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<Self::Key> {
        None
    }

    fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<Self::Key> {
        None
    }

    fn rsa_public_key_from_components(&self, _n: &[u8], _e: &[u8]) -> Option<Self::Key> {
        None
    }

    fn copy_public_key(&self, _key: &Self::Key) -> Option<Self::Key> {
        None
    }

    fn marshal_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn marshal_public_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn marshal_rsa_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_p256_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_private_scalar(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_uncompressed_point(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn raw_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn raw_public_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn private_seed(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn rsa_exponent(&self, _key: &Self::Key) -> Vec<u8> {
        Vec::new()
    }

    fn rsa_modulus(&self, _key: &Self::Key) -> Vec<u8> {
        Vec::new()
    }

    fn ecdh(&self, _ours: &Self::Key, _theirs: &Self::Key, _out: &mut [u8]) -> bool {
        false
    }

    fn x25519(&self, _out: &mut [u8; 32], _private_key: &[u8; 32], _peer: &[u8; 32]) -> bool {
        false
    }

    fn rsa_oaep_sha1_encrypt(&self, _key: &Self::Key, _plaintext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn rsa_oaep_sha1_decrypt(&self, _key: &Self::Key, _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn kem_secret_len(&self, _kem: Kem) -> usize {
        0
    }

    fn kem_ciphertext_len(&self, _kem: Kem) -> usize {
        0
    }

    fn kem_decapsulate(
        &self,
        _kem: Kem,
        _key: &Self::Key,
        _ciphertext: &[u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }

    fn kem_encapsulate(
        &self,
        _kem: Kem,
        _key: &Self::Key,
        _ciphertext: &mut [u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }
}

/// The protocol of the fake PIN environment. Decryption returns its input, so
/// the token that the fake authenticator sends is the token that it receives.
pub(crate) struct FakeProtocol;

impl Protocol<()> for FakeProtocol {
    fn encapsulate(
        &self,
        _peers_key: &KeyAgreementResponse<()>,
        _out_shared_key: &mut Vec<u8>,
    ) -> [u8; P256_X962_LENGTH] {
        panic!("the requester tests never encapsulate a key");
    }

    fn encrypt(&self, _shared_key: &[u8], _plaintext: &[u8]) -> Vec<u8> {
        panic!("the requester tests never encrypt");
    }

    fn decrypt(&self, _shared_key: &[u8], ciphertext: &[u8]) -> Vec<u8> {
        ciphertext.to_vec()
    }

    fn authenticate(&self, _key: &[u8], _data: &[u8]) -> Vec<u8> {
        panic!("the requester tests never authenticate");
    }

    fn verify(&self, _key: &[u8], _data: &[u8], _signature: &[u8]) -> bool {
        panic!("the requester tests never verify");
    }

    fn calculate_shared_key(&self, _ours: PrivateKey<()>, _theirs: PublicKey<()>) -> Vec<u8> {
        panic!("the requester tests never calculate a shared key");
    }
}

/// The PIN environment of the tests: one protocol, which decrypts nothing.
pub(crate) struct FakePinEnvironment {
    pub(crate) protocol: FakeProtocol,
}

impl ProtocolVersions<()> for FakePinEnvironment {
    fn protocol_version(&self, _protocol: PinUvAuthProtocol) -> &dyn Protocol<()> {
        &self.protocol
    }
}

impl PinEnvironment<()> for FakePinEnvironment {
    fn primitives(&self) -> &dyn Primitives {
        panic!("the requester tests never use the primitives");
    }
}
