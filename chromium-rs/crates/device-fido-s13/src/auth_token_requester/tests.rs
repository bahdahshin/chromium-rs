// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`AuthTokenRequester`], ported from
//! `device/fido/auth_token_requester_unittest.cc`. Every C++ test is here, with
//! the same inputs and expected values.
//!
//! The C++ tests drive a `VirtualCtap2Device` behind a
//! `FidoDeviceAuthenticator`. Neither class is in a slice that this crate can
//! use, so [`FakeAuthenticator`] stands in for them. It answers each request
//! with the PIN and user verification rules of the virtual device that these
//! tests reach: the retry counters, the soft lock, the forced PIN change, and
//! the internal UV retries. Its pinUvAuthToken is built with
//! `TokenResponse::parse`, with a protocol whose decryption returns its input.
//! The fake's `set_pin`, `change_pin` and `get_uv_token` also answer some
//! failures that these tests never reach, with the code given at each method.
//!
//! The delegate is [`TestDelegate`]. It checks the same things as the C++ test
//! delegate, and it hands over each PIN from inside `collect_pin`, as the
//! virtual device's callbacks do in the C++ tests. The fake authenticator also
//! answers `get_touch` synchronously.

use crate::test_support::{FakePinEnvironment, FakeProtocol};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use components_cbor_s1::values::{MapValue, Value};
use device_fido_s1::fido_constants::{CtapDeviceResponseCode, PinUvAuthProtocol, MIN_PIN_LENGTH};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s3::pin::{
    EmptyResponse, Permissions, PinEntryError, PinEntryReason, RetriesResponse, TokenResponse,
};
use device_fido_s5::authenticator_supported_options::{
    AuthenticatorSupportedOptions, ClientPinAvailability, UserVerificationAvailability,
};
use device_fido_s6::ctap_get_assertion_request::{
    CtapGetAssertionOptions, CtapGetAssertionRequest,
};
use device_fido_s7::ctap_make_credential_request::{
    CtapMakeCredentialRequest, MakeCredentialOptions,
};
use device_fido_s7::fido_authenticator::{
    FidoAuthenticator, GetAssertionCallback, GetRetriesCallback, GetTokenCallback,
    MakeCredentialCallback, SetPinCallback,
};

use super::{AuthTokenRequester, AuthTokenRequesterDelegate, AuthTokenRequesterResult, Options};

/// `kMaxPinRetries` of `virtual_fido_device.h`.
const MAX_PIN_RETRIES: i32 = 8;
/// `kMaxUvRetries` of `virtual_fido_device.h`.
const MAX_UV_RETRIES: i32 = 5;
/// `pin::ResponseKey::kPINToken`.
const PIN_TOKEN_KEY: i64 = 2;
const TEST_PIN: &str = "1234";
const NEW_PIN: &str = "5678";
const PIN_TOKEN: [u8; 32] = [0x5a; 32];

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// One call that the delegate must receive, and the PIN it then gives.
#[derive(Clone, Debug)]
struct TestExpectation {
    reason: PinEntryReason,
    error: PinEntryError,
    min_pin_length: u32,
    attempts: i32,
    pin: Vec<u16>,
}

/// `TestExpectation` with the defaults of the C++ struct: no error, the
/// minimum PIN length, 8 attempts, and the PIN `1234`.
fn expect(reason: PinEntryReason) -> TestExpectation {
    TestExpectation {
        reason,
        error: PinEntryError::NoError,
        min_pin_length: MIN_PIN_LENGTH,
        attempts: MAX_PIN_RETRIES,
        pin: utf16(TEST_PIN),
    }
}

/// Builds the token response that the authenticator sends for `token`.
fn token_response(token: &[u8]) -> Option<TokenResponse> {
    let env = FakePinEnvironment {
        protocol: FakeProtocol,
    };
    let mut map = MapValue::new();
    map.insert(
        Value::Integer(PIN_TOKEN_KEY),
        Value::ByteString(token.to_vec()),
    );
    TokenResponse::parse::<()>(&env, PinUvAuthProtocol::V2, &[], Some(&Value::Map(map)))
}

/// The state of the fake authenticator, which the tests also read.
struct FakeState {
    pin: Option<String>,
    pin_retries: i32,
    uv_retries: i32,
    retries_since_insertion: i32,
    soft_locked: bool,
    force_pin_change: bool,
    user_verification_succeeds: bool,
    /// The user verification the authenticator reports. The virtual device
    /// refuses a UV token when it is not configured.
    uv_availability: UserVerificationAvailability,
    /// Whether the authenticator uses the CTAP 2.1 pinUvAuthToken subcommand.
    pin_uv_auth_token_support: bool,
    pin_uv_token_rpid: Option<String>,
    pin_uv_token_permissions: Vec<Permissions>,
}

impl FakeState {
    /// The state of a fresh authenticator: the PIN is set when `client_pin`
    /// says so, and the retry counters are full.
    fn new(
        client_pin: ClientPinAvailability,
        user_verification: UserVerificationAvailability,
        pin_uv_auth_token_support: bool,
    ) -> Self {
        Self {
            pin: (client_pin == ClientPinAvailability::SupportedAndPinSet)
                .then(|| TEST_PIN.to_string()),
            pin_retries: MAX_PIN_RETRIES,
            uv_retries: MAX_UV_RETRIES,
            retries_since_insertion: 0,
            soft_locked: false,
            force_pin_change: false,
            user_verification_succeeds: true,
            uv_availability: user_verification,
            pin_uv_auth_token_support,
            pin_uv_token_rpid: None,
            pin_uv_token_permissions: Vec::new(),
        }
    }

    /// `ConfirmPresentedPIN()` and the token that follows it.
    fn get_pin_token(
        &mut self,
        pin: &str,
        permissions: Vec<Permissions>,
        rp_id: Option<String>,
    ) -> (CtapDeviceResponseCode, Option<TokenResponse>) {
        if self.pin_retries == 0 {
            return (CtapDeviceResponseCode::Ctap2ErrPinBlocked, None);
        }
        if self.soft_locked {
            return (CtapDeviceResponseCode::Ctap2ErrPinAuthBlocked, None);
        }
        self.pin_retries -= 1;
        self.retries_since_insertion += 1;

        if self.pin.as_deref() != Some(pin) {
            if self.pin_retries == 0 {
                return (CtapDeviceResponseCode::Ctap2ErrPinBlocked, None);
            }
            if self.retries_since_insertion == 3 {
                self.soft_locked = true;
                return (CtapDeviceResponseCode::Ctap2ErrPinAuthBlocked, None);
            }
            return (CtapDeviceResponseCode::Ctap2ErrPinInvalid, None);
        }

        self.pin_retries = MAX_PIN_RETRIES;
        self.uv_retries = MAX_UV_RETRIES;
        self.retries_since_insertion = 0;

        if self.force_pin_change {
            // The CTAP 2.1 subcommand reports the change as a policy violation.
            // The CTAP 2.0 subcommand reports it as an invalid PIN.
            let code = if self.pin_uv_auth_token_support {
                CtapDeviceResponseCode::Ctap2ErrPinPolicyViolation
            } else {
                CtapDeviceResponseCode::Ctap2ErrPinInvalid
            };
            return (code, None);
        }

        self.pin_uv_token_permissions = permissions;
        self.pin_uv_token_rpid = rp_id;
        (CtapDeviceResponseCode::Success, token_response(&PIN_TOKEN))
    }

    /// `GetUvToken()` of the virtual device.
    fn get_uv_token(
        &mut self,
        permissions: Vec<Permissions>,
        rp_id: Option<String>,
    ) -> (CtapDeviceResponseCode, Option<TokenResponse>) {
        if self.uv_availability == UserVerificationAvailability::SupportedButNotConfigured {
            return (CtapDeviceResponseCode::Ctap2ErrNotAllowed, None);
        }
        if self.uv_retries <= 0 {
            return (CtapDeviceResponseCode::Ctap2ErrUvBlocked, None);
        }
        self.uv_retries -= 1;
        if !self.user_verification_succeeds {
            let code = if self.uv_retries > 0 {
                CtapDeviceResponseCode::Ctap2ErrUvInvalid
            } else {
                CtapDeviceResponseCode::Ctap2ErrUvBlocked
            };
            return (code, None);
        }
        self.pin_retries = MAX_PIN_RETRIES;
        self.uv_retries = MAX_UV_RETRIES;
        self.pin_uv_token_permissions = permissions;
        self.pin_uv_token_rpid = rp_id;
        (CtapDeviceResponseCode::Success, token_response(&PIN_TOKEN))
    }
}

/// An authenticator that answers from a [`FakeState`]. Its callbacks run
/// before the method returns, as the virtual device's do in the tests.
struct FakeAuthenticator {
    state: Rc<RefCell<FakeState>>,
    options: AuthenticatorSupportedOptions,
}

impl FidoAuthenticator for FakeAuthenticator {
    type Key = ();

    fn initialize_authenticator(&mut self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    fn make_credential(
        &mut self,
        _request: CtapMakeCredentialRequest<()>,
        _options: MakeCredentialOptions,
        _callback: MakeCredentialCallback,
    ) {
        panic!("the requester does not make credentials");
    }

    fn get_assertion(
        &mut self,
        _request: CtapGetAssertionRequest,
        _options: CtapGetAssertionOptions<()>,
        _callback: GetAssertionCallback,
    ) {
        panic!("the requester does not get assertions");
    }

    fn get_touch(&mut self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    fn get_pin_retries(&mut self, callback: GetRetriesCallback) {
        let retries = self.state.borrow().pin_retries;
        callback(
            CtapDeviceResponseCode::Success,
            Some(RetriesResponse { retries }),
        );
    }

    fn get_uv_retries(&mut self, callback: GetRetriesCallback) {
        let retries = self.state.borrow().uv_retries;
        callback(
            CtapDeviceResponseCode::Success,
            Some(RetriesResponse { retries }),
        );
    }

    fn get_pin_token(
        &mut self,
        pin: String,
        permissions: Vec<Permissions>,
        rp_id: Option<String>,
        callback: GetTokenCallback,
    ) {
        let (code, response) = self
            .state
            .borrow_mut()
            .get_pin_token(&pin, permissions, rp_id);
        callback(code, response);
    }

    fn get_uv_token(
        &mut self,
        permissions: Vec<Permissions>,
        rp_id: Option<String>,
        callback: GetTokenCallback,
    ) {
        let (code, response) = self.state.borrow_mut().get_uv_token(permissions, rp_id);
        callback(code, response);
    }

    fn current_min_pin_length(&mut self) -> u32 {
        MIN_PIN_LENGTH
    }

    fn new_min_pin_length(&mut self) -> u32 {
        MIN_PIN_LENGTH
    }

    /// `SetPIN()`. The requester sets a PIN only when none is set, so the
    /// fake answers `Ctap2ErrNotAllowed` otherwise.
    fn set_pin(&mut self, pin: &str, callback: SetPinCallback) {
        let mut state = self.state.borrow_mut();
        if state.pin.is_some() {
            drop(state);
            callback(CtapDeviceResponseCode::Ctap2ErrNotAllowed, None);
            return;
        }
        state.pin = Some(pin.to_string());
        state.pin_retries = MAX_PIN_RETRIES;
        drop(state);
        callback(CtapDeviceResponseCode::Success, Some(EmptyResponse));
    }

    /// `ChangePIN()`. The old PIN must match; otherwise the fake answers
    /// `Ctap2ErrPinInvalid`, which the requester never sends in these tests.
    fn change_pin(&mut self, old_pin: &str, new_pin: &str, callback: SetPinCallback) {
        let mut state = self.state.borrow_mut();
        if state.pin.as_deref() != Some(old_pin) {
            drop(state);
            callback(CtapDeviceResponseCode::Ctap2ErrPinInvalid, None);
            return;
        }
        state.pin = Some(new_pin.to_string());
        state.force_pin_change = false;
        state.pin_retries = MAX_PIN_RETRIES;
        drop(state);
        callback(CtapDeviceResponseCode::Success, Some(EmptyResponse));
    }

    fn cancel(&mut self) {}

    fn get_id(&self) -> String {
        "fake-authenticator".to_string()
    }

    fn options(&self) -> &AuthenticatorSupportedOptions {
        &self.options
    }

    fn authenticator_transport(&self) -> Option<FidoTransportProtocol> {
        None
    }

    fn get_weak_ptr(&mut self) -> std::sync::Weak<dyn FidoAuthenticator<Key = ()>> {
        std::sync::Weak::<Self>::new()
    }
}

/// The delegate of the tests. It checks each call against the expectations,
/// as the C++ `TestAuthTokenRequesterDelegate` does.
struct TestDelegate {
    expectations: VecDeque<TestExpectation>,
    selectable: bool,
    selection_calls: u32,
    collect_calls: usize,
    internal_uv_retry_prompts: usize,
    results: Vec<(AuthTokenRequesterResult, Option<TokenResponse>)>,
}

impl AuthTokenRequesterDelegate<()> for TestDelegate {
    fn authenticator_selected_for_pin_uv_auth_token(
        &mut self,
        _authenticator: &super::Authenticator<()>,
    ) -> bool {
        // The C++ test asserts that the selection is asked once.
        assert_eq!(self.selection_calls, 0);
        self.selection_calls += 1;
        self.selectable
    }

    fn collect_pin(
        &mut self,
        reason: PinEntryReason,
        error: PinEntryError,
        min_pin_length: u32,
        attempts: i32,
        provide_pin_cb: super::ProvidePinCallback,
    ) {
        assert!(self.selectable && self.selection_calls > 0);
        self.collect_calls += 1;
        let expected = self
            .expectations
            .pop_front()
            .expect("the requester asked for a PIN that the test does not expect");
        assert_eq!(reason, expected.reason);
        assert_eq!(error, expected.error);
        assert_eq!(min_pin_length, expected.min_pin_length);
        assert_eq!(attempts, expected.attempts);
        // The PIN is given before this method returns.
        provide_pin_cb(expected.pin);
    }

    fn prompt_for_internal_uv_retry(&mut self, _attempts: i32) {
        assert!(self.selectable && self.selection_calls > 0);
        self.internal_uv_retry_prompts += 1;
    }

    fn have_pin_uv_auth_token_result_for_authenticator(
        &mut self,
        _authenticator: &super::Authenticator<()>,
        result: AuthTokenRequesterResult,
        response: Option<TokenResponse>,
    ) {
        if !matches!(
            result,
            AuthTokenRequesterResult::PreTouchAuthenticatorResponseInvalid
                | AuthTokenRequesterResult::PreTouchUnsatisfiableRequest
        ) {
            assert!(self.selectable && self.selection_calls > 0);
        }
        assert!(self.results.is_empty(), "the result was given twice");
        self.results.push((result, response));
    }
}

/// What a run of the requester produced.
struct Run {
    state: Rc<RefCell<FakeState>>,
    delegate: Rc<RefCell<TestDelegate>>,
}

impl Run {
    /// The result, which the requester gives once for each run.
    fn result(&self) -> AuthTokenRequesterResult {
        self.delegate.borrow().results[0].0
    }

    fn response(&self) -> Option<TokenResponse> {
        self.delegate.borrow().results[0].1.clone()
    }

    fn has_result(&self) -> bool {
        !self.delegate.borrow().results.is_empty()
    }

    fn internal_uv_num_retries(&self) -> usize {
        self.delegate.borrow().internal_uv_retry_prompts
    }

    /// Checks that the delegate was given every expected call.
    fn assert_all_expectations_used(&self) {
        assert_eq!(self.delegate.borrow().expectations.len(), 0);
    }
}

/// Runs the requester once, as the C++ `RunTestCase` does, with the rp ID
/// `foobar.com` and the permission `MakeCredential`.
fn run(
    state: FakeState,
    client_pin: ClientPinAvailability,
    user_verification: UserVerificationAvailability,
    pin_uv_auth_token_support: bool,
    expectations: Vec<TestExpectation>,
    selectable: bool,
) -> Run {
    let state = Rc::new(RefCell::new(state));
    let options = AuthenticatorSupportedOptions {
        supports_pin_uv_auth_token: pin_uv_auth_token_support,
        user_verification_availability: user_verification,
        client_pin_availability: client_pin,
        ..Default::default()
    };
    let authenticator: super::Authenticator<()> = Rc::new(RefCell::new(FakeAuthenticator {
        state: Rc::clone(&state),
        options,
    }));
    let delegate = Rc::new(RefCell::new(TestDelegate {
        expectations: expectations.into(),
        selectable,
        selection_calls: 0,
        collect_calls: 0,
        internal_uv_retry_prompts: 0,
        results: Vec::new(),
    }));
    let delegate_dyn: Rc<RefCell<dyn AuthTokenRequesterDelegate<()>>> = delegate.clone();
    let requester = AuthTokenRequester::new(
        delegate_dyn,
        authenticator,
        Options {
            token_permissions: vec![Permissions::MakeCredential],
            rp_id: Some("foobar.com".to_string()),
            ..Default::default()
        },
    );
    requester.obtain_pin_uv_auth_token();
    Run { state, delegate }
}

/// A run with the default state of the authenticator.
fn run_default(
    client_pin: ClientPinAvailability,
    user_verification: UserVerificationAvailability,
    pin_uv_auth_token_support: bool,
    expectations: Vec<TestExpectation>,
) -> Run {
    let state = FakeState::new(client_pin, user_verification, pin_uv_auth_token_support);
    run(
        state,
        client_pin,
        user_verification,
        pin_uv_auth_token_support,
        expectations,
        true,
    )
}

/// The result of one row of the C++ tables.
struct Case {
    client_pin: ClientPinAvailability,
    user_verification: UserVerificationAvailability,
    success: bool,
    expectations: Vec<TestExpectation>,
}

fn case(
    client_pin: ClientPinAvailability,
    user_verification: UserVerificationAvailability,
    success: bool,
    expectations: Vec<TestExpectation>,
) -> Case {
    Case {
        client_pin,
        user_verification,
        success,
        expectations,
    }
}

#[test]
fn authenticator_without_uv_token_support() {
    // The rows of the C++ test, in the same order.
    let set = || expect(PinEntryReason::Set).with_attempts(0);
    let challenge = || expect(PinEntryReason::Challenge);
    let cases = vec![
        case(
            ClientPinAvailability::NotSupported,
            UserVerificationAvailability::NotSupported,
            false,
            vec![],
        ),
        case(
            ClientPinAvailability::NotSupported,
            UserVerificationAvailability::SupportedButNotConfigured,
            false,
            vec![],
        ),
        case(
            ClientPinAvailability::NotSupported,
            UserVerificationAvailability::SupportedAndConfigured,
            false,
            vec![],
        ),
        case(
            ClientPinAvailability::SupportedButPinNotSet,
            UserVerificationAvailability::NotSupported,
            true,
            vec![set()],
        ),
        case(
            ClientPinAvailability::SupportedButPinNotSet,
            UserVerificationAvailability::SupportedButNotConfigured,
            true,
            vec![set()],
        ),
        case(
            ClientPinAvailability::SupportedButPinNotSet,
            UserVerificationAvailability::SupportedAndConfigured,
            true,
            vec![set()],
        ),
        case(
            ClientPinAvailability::SupportedAndPinSet,
            UserVerificationAvailability::NotSupported,
            true,
            vec![challenge()],
        ),
        case(
            ClientPinAvailability::SupportedAndPinSet,
            UserVerificationAvailability::SupportedButNotConfigured,
            true,
            vec![challenge()],
        ),
        case(
            ClientPinAvailability::SupportedAndPinSet,
            UserVerificationAvailability::SupportedAndConfigured,
            true,
            vec![challenge()],
        ),
    ];

    for (index, test_case) in cases.into_iter().enumerate() {
        let run = run_default(
            test_case.client_pin,
            test_case.user_verification,
            false,
            test_case.expectations,
        );
        if test_case.success {
            assert_eq!(
                run.result(),
                AuthTokenRequesterResult::Success,
                "row {index}"
            );
            assert_eq!(
                run.response()
                    .as_ref()
                    .map(TokenResponse::token_for_testing),
                Some(PIN_TOKEN.as_slice()),
                "row {index}"
            );
        } else {
            assert_eq!(
                run.result(),
                AuthTokenRequesterResult::PreTouchUnsatisfiableRequest,
                "row {index}"
            );
            assert!(run.response().is_none(), "row {index}");
        }
        assert_eq!(run.internal_uv_num_retries(), 0, "row {index}");
        run.assert_all_expectations_used();
    }
}

#[test]
fn authenticator_with_uv_token_support() {
    let set = || expect(PinEntryReason::Set).with_attempts(0);
    let challenge = || expect(PinEntryReason::Challenge);
    let cases = vec![
        case(
            ClientPinAvailability::NotSupported,
            UserVerificationAvailability::NotSupported,
            false,
            vec![],
        ),
        case(
            ClientPinAvailability::NotSupported,
            UserVerificationAvailability::SupportedButNotConfigured,
            false,
            vec![],
        ),
        case(
            ClientPinAvailability::NotSupported,
            UserVerificationAvailability::SupportedAndConfigured,
            true,
            vec![],
        ),
        case(
            ClientPinAvailability::SupportedButPinNotSet,
            UserVerificationAvailability::NotSupported,
            true,
            vec![set()],
        ),
        case(
            ClientPinAvailability::SupportedButPinNotSet,
            UserVerificationAvailability::SupportedButNotConfigured,
            true,
            vec![set()],
        ),
        case(
            ClientPinAvailability::SupportedButPinNotSet,
            UserVerificationAvailability::SupportedAndConfigured,
            true,
            vec![],
        ),
        case(
            ClientPinAvailability::SupportedAndPinSet,
            UserVerificationAvailability::NotSupported,
            true,
            vec![challenge()],
        ),
        case(
            ClientPinAvailability::SupportedAndPinSet,
            UserVerificationAvailability::SupportedButNotConfigured,
            true,
            vec![challenge()],
        ),
        case(
            ClientPinAvailability::SupportedAndPinSet,
            UserVerificationAvailability::SupportedAndConfigured,
            true,
            vec![],
        ),
    ];

    for (index, test_case) in cases.into_iter().enumerate() {
        let state = FakeState::new(test_case.client_pin, test_case.user_verification, true);
        let run = run(
            state,
            test_case.client_pin,
            test_case.user_verification,
            true,
            test_case.expectations,
            true,
        );
        if test_case.success {
            assert_eq!(
                run.result(),
                AuthTokenRequesterResult::Success,
                "row {index}"
            );
            {
                let state = run.state.borrow();
                assert_eq!(state.pin_uv_token_rpid.as_deref(), Some("foobar.com"));
                assert_eq!(
                    state.pin_uv_token_permissions,
                    vec![Permissions::MakeCredential]
                );
            }
            assert_eq!(
                run.response()
                    .as_ref()
                    .map(TokenResponse::token_for_testing),
                Some(PIN_TOKEN.as_slice()),
                "row {index}"
            );
            assert_eq!(run.internal_uv_num_retries(), 0, "row {index}");
        } else {
            assert_eq!(
                run.result(),
                AuthTokenRequesterResult::PreTouchUnsatisfiableRequest,
                "row {index}"
            );
            assert!(run.response().is_none(), "row {index}");
            assert_eq!(run.internal_uv_num_retries(), 0, "row {index}");
        }
        run.assert_all_expectations_used();
    }
}

#[test]
fn pin_soft_lock() {
    let mut state = FakeState::new(
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
    );
    state.soft_locked = true;
    let run = run(
        state,
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
        vec![expect(PinEntryReason::Challenge)],
        true,
    );

    assert_eq!(
        run.result(),
        AuthTokenRequesterResult::PostTouchAuthenticatorPinSoftLock
    );
    assert!(run.response().is_none());
    assert_eq!(run.internal_uv_num_retries(), 0);
    run.assert_all_expectations_used();
}

#[test]
fn pin_hard_lock() {
    let mut state = FakeState::new(
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
    );
    state.pin_retries = 0;
    let run = run(
        state,
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
        vec![],
        true,
    );

    assert_eq!(
        run.result(),
        AuthTokenRequesterResult::PostTouchAuthenticatorPinHardLock
    );
    assert!(run.response().is_none());
    assert_eq!(run.internal_uv_num_retries(), 0);
    run.assert_all_expectations_used();
}

#[test]
fn pin_invalid() {
    // The first PIN has unpaired surrogates, so it is refused as invalid
    // characters before the authenticator sees it.
    let run = run_default(
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
        vec![
            TestExpectation {
                pin: vec![0xd800, 0xd800, 0xd800, 0xd800],
                ..expect(PinEntryReason::Challenge)
            },
            TestExpectation {
                error: PinEntryError::InvalidCharacters,
                ..expect(PinEntryReason::Challenge)
            },
        ],
    );

    assert_eq!(run.result(), AuthTokenRequesterResult::Success);
    assert!(run.response().is_some());
    run.assert_all_expectations_used();
}

#[test]
fn pin_too_short() {
    let run = run_default(
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
        vec![
            TestExpectation {
                pin: utf16("まどか"),
                ..expect(PinEntryReason::Challenge)
            },
            TestExpectation {
                error: PinEntryError::TooShort,
                ..expect(PinEntryReason::Challenge)
            },
        ],
    );

    assert_eq!(run.result(), AuthTokenRequesterResult::Success);
    assert!(run.response().is_some());
    run.assert_all_expectations_used();
}

#[test]
fn uv_locked_pin_fallback() {
    let mut state = FakeState::new(
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::SupportedAndConfigured,
        true,
    );
    state.user_verification_succeeds = false;
    state.uv_retries = 3;
    let run = run(
        state,
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::SupportedAndConfigured,
        true,
        vec![TestExpectation {
            error: PinEntryError::InternalUvLocked,
            ..expect(PinEntryReason::Challenge)
        }],
        true,
    );

    assert_eq!(run.result(), AuthTokenRequesterResult::Success);
    assert!(run.response().is_some());
    assert_eq!(run.internal_uv_num_retries(), 2);
    run.assert_all_expectations_used();
}

#[test]
fn uv_already_locked_pin_fallback() {
    let mut state = FakeState::new(
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::SupportedAndConfigured,
        true,
    );
    state.user_verification_succeeds = false;
    state.uv_retries = 0;
    let run = run(
        state,
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::SupportedAndConfigured,
        true,
        vec![TestExpectation {
            error: PinEntryError::InternalUvLocked,
            ..expect(PinEntryReason::Challenge)
        }],
        true,
    );

    assert_eq!(run.result(), AuthTokenRequesterResult::Success);
    assert!(run.response().is_some());
    assert_eq!(run.internal_uv_num_retries(), 0);
    run.assert_all_expectations_used();
}

#[test]
fn force_pin_change() {
    let mut state = FakeState::new(
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
    );
    state.force_pin_change = true;
    let run = run(
        state,
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
        vec![
            expect(PinEntryReason::Challenge),
            TestExpectation {
                attempts: 0,
                pin: utf16(NEW_PIN),
                ..expect(PinEntryReason::Change)
            },
        ],
        true,
    );

    assert_eq!(run.result(), AuthTokenRequesterResult::Success);
    assert!(run.response().is_some());
    run.assert_all_expectations_used();
}

#[test]
fn force_pin_change_same_as_current() {
    let mut state = FakeState::new(
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
    );
    state.force_pin_change = true;
    let run = run(
        state,
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::NotSupported,
        true,
        vec![
            expect(PinEntryReason::Challenge),
            TestExpectation {
                attempts: 0,
                ..expect(PinEntryReason::Change)
            },
            TestExpectation {
                error: PinEntryError::SameAsCurrentPin,
                attempts: 0,
                pin: utf16(NEW_PIN),
                ..expect(PinEntryReason::Change)
            },
        ],
        true,
    );

    assert_eq!(run.result(), AuthTokenRequesterResult::Success);
    assert!(run.response().is_some());
    run.assert_all_expectations_used();
}

#[test]
fn no_calls_if_not_selected() {
    // A failure to select the authenticator stops processing: the requester
    // gives no result and asks for no PIN.
    let state = FakeState::new(
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::SupportedAndConfigured,
        true,
    );
    let run = run(
        state,
        ClientPinAvailability::SupportedAndPinSet,
        UserVerificationAvailability::SupportedAndConfigured,
        true,
        vec![],
        false,
    );

    assert!(!run.has_result());
    let delegate = run.delegate.borrow();
    assert_eq!(delegate.selection_calls, 1);
    assert_eq!(delegate.collect_calls, 0);
}

/// The C++ tests give the expectations as a list of rows. This adds the
/// setters that the tests use to change one field of an expectation.
trait WithAttempts {
    fn with_attempts(self, attempts: i32) -> Self;
}

impl WithAttempts for TestExpectation {
    fn with_attempts(self, attempts: i32) -> Self {
        Self { attempts, ..self }
    }
}
