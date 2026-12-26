// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/enclave/constants.h` and `.cc`: the constants that are used to
//! talk to the enclave, and the enclave identity that can be overridden in
//! tests.
//!
//! `GetEnclaveIdentity` reads `base::CommandLine::ForCurrentProcess()` in C++.
//! There is no process-wide command line here, so the caller passes the command
//! line in.

use std::cell::RefCell;

use chrome_installer_s1::device::fido::enclave::types::EnclaveIdentity;
use chromium_base::command_line::CommandLine;
use crypto_obsolete_s1::sign::SignatureKind;
use device_fido_s1::fido_constants::P256_X962_LENGTH;
use url_parse_s1::gurl;

/// `kMaxFailedPINAttempts`: the number of consecutive failed PIN attempts for a
/// UV passkey request before the lockout. It must match `MAX_PIN_ATTEMPTS` in
/// the service.
pub const MAX_FAILED_PIN_ATTEMPTS: i32 = 5;

/// `kCounterIDLen`: the length of a recovery key store counter ID.
pub const COUNTER_ID_LEN: usize = 8;

/// `kVaultHandleLen`: the length of a recovery key store vault handle.
pub const VAULT_HANDLE_LEN: usize = 17;

/// `kMaxGPMBootstrapPrompts`: the number of times that GPM enclave
/// bootstrapping can be declined before it is deprioritized.
pub const MAX_GPM_BOOTSTRAP_PROMPTS: i32 = 2;

/// `kSigningAlgorithms`: the algorithms that are acceptable as device identity
/// keys, in preference order. The enclave must support all of them.
pub const SIGNING_ALGORITHMS: [SignatureKind; 2] =
    [SignatureKind::EcdsaSha256, SignatureKind::RsaPkcs1Sha256];

/// `device::enclave::RequestError`: an error code from the service on a
/// per-request failure. The values match `RequestError` in the service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum RequestError {
    /// `kUnknown`: a code that the client does not know.
    Unknown = -9999,
    /// `kNoSupportedAlgorithm`.
    NoSupportedAlgorithm = 1,
    /// `kDuplicate`.
    Duplicate = 2,
    /// `kIncorrectPIN`.
    IncorrectPin = 3,
    /// `kPINLocked`.
    PinLocked = 4,
    /// `kPINOutdated`.
    PinOutdated = 5,
    /// `kRecoveryKeyStoreDowngrade`.
    RecoveryKeyStoreDowngrade = 6,
    /// `kCohortNotYetDeprecated`.
    CohortNotYetDeprecated = 7,
}

impl RequestError {
    /// `kMinValue`: the lowest known error code.
    pub const MIN_VALUE: RequestError = RequestError::NoSupportedAlgorithm;
    /// `kMaxValue`: the highest known error code.
    pub const MAX_VALUE: RequestError = RequestError::CohortNotYetDeprecated;
}

/// `device::enclave::GetRequestError`: converts `code` into a `RequestError`.
/// Unknown values give `RequestError::Unknown`.
pub fn get_request_error(code: i32) -> RequestError {
    if (RequestError::MIN_VALUE as i32..=RequestError::MAX_VALUE as i32).contains(&code) {
        match code {
            1 => RequestError::NoSupportedAlgorithm,
            2 => RequestError::Duplicate,
            3 => RequestError::IncorrectPin,
            4 => RequestError::PinLocked,
            5 => RequestError::PinOutdated,
            6 => RequestError::RecoveryKeyStoreDowngrade,
            7 => RequestError::CohortNotYetDeprecated,
            _ => RequestError::Unknown,
        }
    } else {
        RequestError::Unknown
    }
}

/// The URL of the production enclave, `kEnclaveUrl`.
const ENCLAVE_URL: &str = "wss://enclave.ua5v.com/enclave";

/// The name of the command-line switch that sets the enclave URL.
const ENCLAVE_URL_SWITCH: &str = "enclave-url";

/// The name of the command-line switch that uses the local test service's
/// public key instead of the production one.
const ENCLAVE_USE_LOCAL_PUBLIC_KEY_SWITCH: &str = "enclave-use-local-public-key";

/// The public key of the `cloud_authenticator_test_service` that can be built
/// in the Chromium source tree: `kLocalPublicKey`.
const LOCAL_PUBLIC_KEY: [u8; P256_X962_LENGTH] = [
    0x04, 0x6b, 0x17, 0xd1, 0xf2, 0xe1, 0x2c, 0x42, 0x47, 0xf8, 0xbc, 0xe6, 0xe5, 0x63, 0xa4, 0x40,
    0xf2, 0x77, 0x03, 0x7d, 0x81, 0x2d, 0xeb, 0x33, 0xa0, 0xf4, 0xa1, 0x39, 0x45, 0xd8, 0x98, 0xc2,
    0x96, 0x4f, 0xe3, 0x42, 0xe2, 0xfe, 0x1a, 0x7f, 0x9b, 0x8e, 0xe7, 0xeb, 0x4a, 0x7c, 0x0f, 0x9e,
    0x16, 0x2b, 0xce, 0x33, 0x57, 0x6b, 0x31, 0x5e, 0xce, 0xcb, 0xb6, 0x40, 0x68, 0x37, 0xbf, 0x51,
    0xf5,
];

/// The public key of the production enclave service: `kProdPublicKey`.
const PROD_PUBLIC_KEY: [u8; P256_X962_LENGTH] = [
    0x04, 0xfe, 0x2c, 0x88, 0x76, 0xec, 0x1a, 0x5a, 0x64, 0x44, 0x40, 0xfe, 0x11, 0xc1, 0x2a, 0xd8,
    0x48, 0x6e, 0xf8, 0xed, 0x51, 0x35, 0x30, 0x4c, 0xcd, 0xaf, 0xa1, 0x4c, 0xed, 0xb0, 0x16, 0xfd,
    0x59, 0x59, 0x3c, 0x16, 0x06, 0x86, 0xde, 0xd2, 0x9f, 0xba, 0x11, 0x77, 0x13, 0x66, 0x1e, 0x7e,
    0x23, 0x78, 0xd3, 0x41, 0xa3, 0x66, 0x8b, 0x6b, 0x46, 0xfa, 0xff, 0xe9, 0x61, 0xd0, 0xfb, 0x4a,
    0x12,
];

thread_local! {
    /// `g_enclave_override`, as a stack: each `ScopedEnclaveOverride` pushes one
    /// identity, and the newest one is the one in effect. Per thread, so tests
    /// on several threads do not share it.
    static ENCLAVE_OVERRIDES: RefCell<Vec<EnclaveIdentity>> = const { RefCell::new(Vec::new()) };
}

/// `device::enclave::GetEnclaveIdentity`: the URL and public key of the enclave.
/// An override made with `ScopedEnclaveOverride` is returned first.
///
/// # Panics
///
/// Panics if the `enclave-url` switch is not a valid URL, as the C++ `CHECK`
/// does.
pub fn get_enclave_identity(command_line: &CommandLine) -> EnclaveIdentity {
    if let Some(identity) = ENCLAVE_OVERRIDES.with_borrow(|stack| stack.last().cloned()) {
        return identity;
    }
    let url = if command_line.has_switch(ENCLAVE_URL_SWITCH) {
        // `GetSwitchValueASCII`: a value that is not ASCII is read as empty.
        let value = command_line.switch_value(ENCLAVE_URL_SWITCH);
        let value = if value.is_ascii() { value } else { "" };
        let enclave_url = gurl(value);
        assert!(
            enclave_url.is_valid(),
            "the enclave-url switch is not a valid URL"
        );
        enclave_url
    } else {
        gurl(ENCLAVE_URL)
    };
    let public_key = if command_line.has_switch(ENCLAVE_USE_LOCAL_PUBLIC_KEY_SWITCH) {
        LOCAL_PUBLIC_KEY
    } else {
        PROD_PUBLIC_KEY
    };
    EnclaveIdentity { url, public_key }
}

/// `device::enclave::ScopedEnclaveOverride`: while this value lives, the
/// identity from `new` is returned by `get_enclave_identity` on this thread.
/// These values can be nested, but they must be dropped in reverse order.
#[must_use]
pub struct ScopedEnclaveOverride {
    /// The position of this override in the stack.
    depth: usize,
}

impl ScopedEnclaveOverride {
    /// `ScopedEnclaveOverride(EnclaveIdentity identity)`.
    pub fn new(identity: EnclaveIdentity) -> Self {
        ENCLAVE_OVERRIDES.with_borrow_mut(|stack| {
            let depth = stack.len();
            stack.push(identity);
            Self { depth }
        })
    }
}

impl Drop for ScopedEnclaveOverride {
    /// `~ScopedEnclaveOverride`.
    ///
    /// # Panics
    ///
    /// Panics if the overrides are not dropped in reverse order, as the C++
    /// `CHECK` does.
    fn drop(&mut self) {
        ENCLAVE_OVERRIDES.with_borrow_mut(|stack| {
            assert!(
                stack.len() == self.depth + 1,
                "ScopedEnclaveOverride objects must be destroyed in reverse order"
            );
            stack.truncate(self.depth);
        });
    }
}

/// `kCommandEncodedRequestsKey`.
pub const COMMAND_ENCODED_REQUESTS_KEY: &str = "encoded_requests";
/// `kCommandDeviceIdKey`.
pub const COMMAND_DEVICE_ID_KEY: &str = "device_id";
/// `kCommandSigKey`.
pub const COMMAND_SIG_KEY: &str = "sig";
/// `kCommandAuthLevelKey`.
pub const COMMAND_AUTH_LEVEL_KEY: &str = "auth_level";

/// `kRequestCommandKey`.
pub const REQUEST_COMMAND_KEY: &str = "cmd";
/// `kRequestWrappedSecretKey`.
pub const REQUEST_WRAPPED_SECRET_KEY: &str = "wrapped_secret";
/// `kRequestSecretKey`.
pub const REQUEST_SECRET_KEY: &str = "secret";
/// `kRequestCounterIDKey`.
pub const REQUEST_COUNTER_ID_KEY: &str = "counter_id";
/// `kRequestVaultHandleWithoutTypeKey`.
pub const REQUEST_VAULT_HANDLE_WITHOUT_TYPE_KEY: &str = "vault_handle_without_type";
/// `kRequestWrappedPINDataKey`.
pub const REQUEST_WRAPPED_PIN_DATA_KEY: &str = "wrapped_pin_data";

/// `kResponseSuccessKey`.
pub const RESPONSE_SUCCESS_KEY: &str = "ok";
/// `kResponseErrorKey`.
pub const RESPONSE_ERROR_KEY: &str = "err";

/// `kRegisterCommandName`.
pub const REGISTER_COMMAND_NAME: &str = "device/register";
/// `kForgetCommandName`.
pub const FORGET_COMMAND_NAME: &str = "device/forget";
/// `kWrapKeyCommandName`.
pub const WRAP_KEY_COMMAND_NAME: &str = "keys/wrap";
/// `kGenKeyPairCommandName`.
pub const GEN_KEY_PAIR_COMMAND_NAME: &str = "keys/genpair";
/// `kRecoveryKeyStoreWrapCommandName`.
pub const RECOVERY_KEY_STORE_WRAP_COMMAND_NAME: &str = "recovery_key_store/wrap";
/// `kRecoveryKeyStoreWrapAsMemberCommandName`.
pub const RECOVERY_KEY_STORE_WRAP_AS_MEMBER_COMMAND_NAME: &str =
    "recovery_key_store/wrap_as_member";
/// `kRecoveryKeyStoreWrapPinAndSecretCommandName`.
pub const RECOVERY_KEY_STORE_WRAP_PIN_AND_SECRET_COMMAND_NAME: &str =
    "recovery_key_store/wrap_pin_and_secret";
/// `kRecoveryKeyStoreRewrapCommandName`.
pub const RECOVERY_KEY_STORE_REWRAP_COMMAND_NAME: &str = "recovery_key_store/rewrap";

/// `kRegisterPubKeysKey`.
pub const REGISTER_PUB_KEYS_KEY: &str = "pub_keys";
/// `kRegisterDeviceIdKey`.
pub const REGISTER_DEVICE_ID_KEY: &str = "device_id";
/// `kRegisterUVKeyPending`.
pub const REGISTER_UV_KEY_PENDING: &str = "uv_key_pending";

/// `kHardwareKey`.
pub const HARDWARE_KEY: &str = "hw";
/// `kSoftwareKey`.
pub const SOFTWARE_KEY: &str = "sw";
/// `kUserVerificationKey`.
pub const USER_VERIFICATION_KEY: &str = "uv";
/// `kSoftwareUserVerificationKey`.
pub const SOFTWARE_USER_VERIFICATION_KEY: &str = "swuv";

/// `kWrappingPurpose`.
pub const WRAPPING_PURPOSE: &str = "purpose";
/// `kWrappingKeyToWrap`.
pub const WRAPPING_KEY_TO_WRAP: &str = "key";

/// `kPinHash`.
pub const PIN_HASH: &str = "pin_hash";
/// `kGeneration`.
pub const GENERATION: &str = "pin_generation";
/// `kClaimKey`.
pub const CLAIM_KEY: &str = "pin_claim_key";
/// `kWrappedPinKey`.
pub const WRAPPED_PIN_KEY: &str = "wrapped_pin";

/// `kWrappingResponsePublicKey`.
pub const WRAPPING_RESPONSE_PUBLIC_KEY: &str = "pub_key";
/// `kWrappingResponseWrappedPrivateKey`.
pub const WRAPPING_RESPONSE_WRAPPED_PRIVATE_KEY: &str = "priv_key";

/// `kKeyPurposeSecurityDomainMemberKey`.
pub const KEY_PURPOSE_SECURITY_DOMAIN_MEMBER_KEY: &str = "security domain member key";
/// `kKeyPurposeSecurityDomainSecret`.
pub const KEY_PURPOSE_SECURITY_DOMAIN_SECRET: &str = "security domain secret";

/// `kRecoveryKeyStorePinHash`.
pub const RECOVERY_KEY_STORE_PIN_HASH: &str = "pin_hash";
/// `kRecoveryKeyStoreCertXml`.
pub const RECOVERY_KEY_STORE_CERT_XML: &str = "cert_xml";
/// `kRecoveryKeyStoreSigXml`.
pub const RECOVERY_KEY_STORE_SIG_XML: &str = "sig_xml";
/// `kRecoveryKeyStoreCreateNewVault`.
pub const RECOVERY_KEY_STORE_CREATE_NEW_VAULT: &str = "create_new_vault";

/// `kRecoveryKeyStoreURL`.
pub const RECOVERY_KEY_STORE_URL: &str = "https://cryptauthvault.googleapis.com/v1/vaults/0";
/// `kRecoveryKeyStoreCertFileURL`: can be overridden through Finch.
pub const RECOVERY_KEY_STORE_CERT_FILE_URL: &str =
    "https://www.gstatic.com/cryptauthvault/v0/cert.xml";
/// `kRecoveryKeyStoreSigFileURL`: can be overridden through Finch.
pub const RECOVERY_KEY_STORE_SIG_FILE_URL: &str =
    "https://www.gstatic.com/cryptauthvault/v0/cert.sig.xml";

/// `kRequestCmtgDeviceKey`.
pub const REQUEST_CMTG_DEVICE_KEY: &str = "cmtg_device_key";
/// `kRequestCmtgDeviceKeys`.
pub const REQUEST_CMTG_DEVICE_KEYS: &str = "cmtg_device_keys";
/// `kResponseCmtgKey`.
pub const RESPONSE_CMTG_KEY: &str = "cmtgKey";
/// `kResponseCmtgSignature`.
pub const RESPONSE_CMTG_SIGNATURE: &str = "signature";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_error_maps_known_codes_only() {
        assert_eq!(get_request_error(1), RequestError::NoSupportedAlgorithm);
        assert_eq!(get_request_error(7), RequestError::CohortNotYetDeprecated);
        assert_eq!(get_request_error(0), RequestError::Unknown);
        assert_eq!(get_request_error(8), RequestError::Unknown);
        assert_eq!(get_request_error(-9999), RequestError::Unknown);
    }

    #[test]
    fn default_identity_uses_the_production_key() {
        let identity = get_enclave_identity(&CommandLine::from_argv(["chrome"]));
        assert_eq!(identity.url.spec(), b"wss://enclave.ua5v.com/enclave");
        assert_eq!(identity.public_key, PROD_PUBLIC_KEY);
    }

    #[test]
    fn switches_change_the_identity() {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch("enclave-url", "wss://example.com/enclave");
        command_line.append_switch("enclave-use-local-public-key", "");
        let identity = get_enclave_identity(&command_line);
        assert_eq!(identity.url.spec(), b"wss://example.com/enclave");
        assert_eq!(identity.public_key, LOCAL_PUBLIC_KEY);
    }

    #[test]
    #[should_panic(expected = "not a valid URL")]
    fn non_ascii_enclave_url_switch_is_read_as_empty() {
        // `GetSwitchValueASCII` gives "" for a value that is not ASCII, and an
        // empty URL is not valid, so the C++ CHECK fails.
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch("enclave-url", "wss://ex\u{e4}mple.com/enclave");
        let _ = get_enclave_identity(&command_line);
    }

    #[test]
    fn overrides_nest_and_unwind() {
        let outer = EnclaveIdentity {
            url: gurl("wss://outer.example/"),
            public_key: [1; P256_X962_LENGTH],
        };
        let inner = EnclaveIdentity {
            url: gurl("wss://inner.example/"),
            public_key: [2; P256_X962_LENGTH],
        };
        let command_line = CommandLine::from_argv(["chrome"]);
        {
            let _outer = ScopedEnclaveOverride::new(outer.clone());
            assert_eq!(get_enclave_identity(&command_line), outer);
            {
                let _inner = ScopedEnclaveOverride::new(inner.clone());
                assert_eq!(get_enclave_identity(&command_line), inner);
            }
            assert_eq!(get_enclave_identity(&command_line), outer);
        }
        assert_eq!(
            get_enclave_identity(&command_line).public_key,
            PROD_PUBLIC_KEY
        );
    }
}
