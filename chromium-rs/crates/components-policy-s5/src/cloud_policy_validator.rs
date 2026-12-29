// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/cloud/cloud_policy_validator.{h,cc}`.
//!
//! The C++ has a base class `CloudPolicyValidatorBase` with two pure virtual
//! methods, and a template `CloudPolicyValidator<PayloadProto>` that adds the
//! payload. Here the two are one generic struct, [`CloudPolicyValidator`],
//! because there is only one payload hook per instantiation. The enums of the
//! base class are at module level: [`Status`], [`ValidateDmTokenOption`],
//! [`ValidateDeviceIdOption`] and [`ValidateTimestampOption`].
//!
//! The signature check goes through the [`Verifier`] trait, which the caller
//! supplies. The C++ parses the key as a SubjectPublicKeyInfo and checks that
//! it is RSA before verifying; here the library receives the DER key and must
//! reject it for the RSA signature kinds.

use std::sync::Arc;

use chromium_base::command_line::CommandLine;
use chromium_base::strings::base64_decode;
use chromium_base::task::RemotePoster;
use chromium_base::time::Time;
use chromium_proto::components::policy::proto::device_management_backend::{
    DEPRECATEDPolicyPublicKeyAndDomain, PolicyData, PolicyFetchRequest_SignatureType,
    PolicyFetchResponse, PublicKeyVerificationData,
};
use chromium_proto::wire::Message;
use components_policy_s1::cloud_policy_constants::{
    get_policy_verification_key, POLICY_CACHE_BLOCKED_DOMAINS,
};
use components_policy_s1::policy_switches::switches;
use components_policy_s1::policy_value_validator::{PolicyValueValidator, ValueValidationIssue};
use components_user_manager_s1::account_id::AccountId;
use google_apis_gaia_s1::gaia_auth_util::{
    canonicalize_domain, canonicalize_email, extract_domain_name, sanitize_email,
};
use google_apis_gaia_s1::gaia_id::GaiaId;
use third_party_api::crypto::{SignatureKind, Verifier};

/// `kMetricPolicyUserVerification`.
pub const METRIC_POLICY_USER_VERIFICATION: &str = "Enterprise.PolicyUserVerification";
/// `kMetricKeySignatureVerification`.
pub const METRIC_KEY_SIGNATURE_VERIFICATION: &str = "Enterprise.KeySignatureVerification";

/// Receives the samples of the histograms that the C++ records with
/// `UMA_HISTOGRAM_ENUMERATION`. The arguments are the histogram name and the
/// enum value. Production code has no UMA sink, so the default ignores them.
pub type MetricSink = Arc<dyn Fn(&str, i64) + Send + Sync>;

/// `MetricPolicyUserVerification`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum MetricPolicyUserVerification {
    /// Gaia id check used, but failed.
    GaiaIdFailed = 0,
    /// Gaia id check used and succeeded.
    GaiaIdSucceeded = 1,
    /// Gaia id is not present and username check failed.
    UsernameFailed = 2,
    /// Gaia id is not present for user and username check succeeded.
    UsernameSucceeded = 3,
    /// Gaia id is not present in policy and username check succeeded.
    GaiaIdMissingUsernameSucceeded = 4,
}

/// `MetricKeySignatureVerification`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
enum MetricKeySignatureVerification {
    /// New key signature verification success.
    Success = 0,
    /// Both signatures for the new key failed to verify.
    Failed = 1,
    /// Failed to verify the new signature but succeeded to verify the old
    /// signature.
    DeprecatedSuccess = 2,
}

/// `CloudPolicyValidatorBase::Status`. The values are used for UMA histograms
/// and must stay stable. The C++ `VALIDATION_STATUS_SIZE` is not a value here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Indicates successful validation.
    #[default]
    Ok = 0,
    /// Bad signature on the initial key.
    BadInitialSignature = 1,
    /// Bad signature.
    BadSignature = 2,
    /// Policy blob contains error code.
    ErrorCodePresent = 3,
    /// Policy payload failed to decode.
    PayloadParseError = 4,
    /// Unexpected policy type.
    WrongPolicyType = 5,
    /// Unexpected settings entity id.
    WrongSettingsEntityId = 6,
    /// Timestamp is missing or is older than expected.
    BadTimestamp = 7,
    /// DM token is empty or doesn't match.
    BadDmToken = 8,
    /// Device id is empty or doesn't match.
    BadDeviceId = 9,
    /// User id doesn't match.
    BadUser = 10,
    /// Policy payload protobuf parse error.
    PolicyParseError = 11,
    /// Policy key signature could not be verified using the hard-coded
    /// verification key.
    BadKeyVerificationSignature = 12,
    /// Policy value validation raised warning(s).
    ValueWarning = 13,
    /// Policy value validation failed with error(s).
    ValueError = 14,
}

impl Status {
    /// `CloudPolicyValidatorBase::StatusToString`.
    pub fn to_str(self) -> &'static str {
        match self {
            Status::Ok => "OK",
            Status::BadInitialSignature => "BAD_INITIAL_SIGNATURE",
            Status::BadSignature => "BAD_SIGNATURE",
            Status::ErrorCodePresent => "ERROR_CODE_PRESENT",
            Status::PayloadParseError => "PAYLOAD_PARSE_ERROR",
            Status::WrongPolicyType => "WRONG_POLICY_TYPE",
            Status::WrongSettingsEntityId => "WRONG_SETTINGS_ENTITY_ID",
            Status::BadTimestamp => "BAD_TIMESTAMP",
            Status::BadDmToken => "BAD_DM_TOKEN",
            Status::BadDeviceId => "BAD_DEVICE_ID",
            Status::BadUser => "BAD_USER",
            Status::PolicyParseError => "POLICY_PARSE_ERROR",
            Status::BadKeyVerificationSignature => "BAD_KEY_VERIFICATION_SIGNATURE",
            Status::ValueWarning => "VALUE_WARNING",
            Status::ValueError => "VALUE_ERROR",
        }
    }
}

/// `CloudPolicyValidatorBase::ValidateDMTokenOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidateDmTokenOption {
    /// The DM token from policy must match the expected DM token unless the
    /// expected DM token is empty. In addition, the DM token from policy must
    /// not be empty.
    DmTokenRequired,
    /// The DM token from policy must match the expected DM token unless the
    /// expected DM token is empty.
    DmTokenNotRequired,
}

/// `CloudPolicyValidatorBase::ValidateDeviceIdOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidateDeviceIdOption {
    /// The device id from policy must match the expected device id unless the
    /// expected device id is empty. In addition, the device id from policy must
    /// not be empty.
    DeviceIdRequired,
    /// The device id from policy must match the expected device id unless the
    /// expected device id is empty.
    DeviceIdNotRequired,
}

/// `CloudPolicyValidatorBase::ValidateTimestampOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidateTimestampOption {
    /// The policy must have a timestamp field and the timestamp is checked
    /// against the `not_before` value.
    TimestampValidated,
    /// The timestamp is not validated.
    TimestampNotValidated,
}

/// `CloudPolicyValidatorBase::ValidationResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValidationResult {
    /// Validation status.
    pub status: Status,
    /// Value validation issues.
    pub value_validation_issues: Vec<ValueValidationIssue>,
    /// Policy identifiers.
    pub policy_token: String,
    /// The signature of the policy data, as bytes.
    pub policy_data_signature: Vec<u8>,
}

// Internal flags indicating what to check.
const VALIDATE_TIMESTAMP: u32 = 1 << 0;
const VALIDATE_USER: u32 = 1 << 1;
const VALIDATE_DOMAIN: u32 = 1 << 2;
const VALIDATE_DM_TOKEN: u32 = 1 << 3;
const VALIDATE_POLICY_TYPE: u32 = 1 << 4;
const VALIDATE_ENTITY_ID: u32 = 1 << 5;
const VALIDATE_PAYLOAD: u32 = 1 << 6;
const VALIDATE_SIGNATURE: u32 = 1 << 7;
const VALIDATE_INITIAL_KEY: u32 = 1 << 8;
const VALIDATE_CACHED_KEY: u32 = 1 << 9;
const VALIDATE_DEVICE_ID: u32 = 1 << 10;
const VALIDATE_VALUES: u32 = 1 << 11;

/// `SysInfo::CrashIfChromeOSNonTestImage`, from `chromeos-ash-s16`. Does
/// nothing when the system is not Chrome OS. On Chrome OS it requires the
/// release track to contain `testimage-channel`.
///
/// # Panics
///
/// Panics on Chrome OS when `CHROMEOS_RELEASE_TRACK` is missing from the
/// release file or does not name a test image (`CHECK` in C++).
pub fn crash_if_chromeos_non_test_image() {
    use chromeos_ash_s16::sys_info::{get_lsb_release_value, is_running_on_chrome_os};

    if !is_running_on_chrome_os() {
        return;
    }
    let track = match get_lsb_release_value("CHROMEOS_RELEASE_TRACK") {
        Some(track) => track,
        None => panic!("CHROMEOS_RELEASE_TRACK is missing from the release file"),
    };
    if !track.contains("testimage-channel") {
        panic!("the policy key verification switch needs a Chrome OS test image");
    }
}

/// `CloudPolicyValidatorBase::GetCurrentPolicyVerificationKey`.
///
/// `is_chromeos` selects the branch that the C++ compiles for Chrome OS only.
/// In that branch the disabling switch first calls
/// [`crash_if_chromeos_non_test_image`], as the C++ does, and then returns no
/// key.
///
/// The switch that replaces the key is for tests. `is_test` says whether this is
/// a test, as `CHECK_IS_TEST()` finds out in the C++.
///
/// # Panics
///
/// Panics if the command line gives a verification key outside of a test, or one
/// that is not valid base64 (`CHECK` in C++), and in the Chrome OS branch as described for
/// [`crash_if_chromeos_non_test_image`].
pub fn current_policy_verification_key(
    command_line: &CommandLine,
    is_chromeos: bool,
    is_test: bool,
) -> Option<Vec<u8>> {
    if is_chromeos && command_line.has_switch(switches::DISABLE_POLICY_KEY_VERIFICATION) {
        crash_if_chromeos_non_test_image();
        return None;
    }
    if command_line.has_switch(switches::POLICY_VERIFICATION_KEY) {
        assert!(
            is_test,
            "the policy verification key switch is only for tests"
        );
        let encoded = command_line.switch_value(switches::POLICY_VERIFICATION_KEY);
        return match base64_decode(encoded) {
            Some(key) => Some(key),
            None => panic!("policy verification key is not base64"),
        };
    }
    Some(get_policy_verification_key())
}

/// `IsDomainBlockedFromPolicyCache`. The C++ applies the list only in Google
/// Chrome branding, and allows custom keys in test runs (`CHECK_IS_TEST`). Here
/// `google_chrome_branding` and `key_overridden` are given by the caller.
fn is_domain_blocked_from_policy_cache(
    domain: &str,
    key_overridden: bool,
    google_chrome_branding: bool,
) -> bool {
    if !google_chrome_branding || key_overridden {
        return false;
    }
    let lower = domain.to_ascii_lowercase();
    POLICY_CACHE_BLOCKED_DOMAINS.contains(&lower.as_str())
}

/// Returns the canonical form of an email address, as the username checks do.
fn canonical_email(address: &str) -> String {
    canonicalize_email(&sanitize_email(address))
}

/// `VerifySignature`: checks the `signature` on `data` against the DER `key`,
/// with the algorithm of `signature_type`.
fn verify_signature(
    verifier: &dyn Verifier,
    data: &[u8],
    key: &[u8],
    signature: &[u8],
    signature_type: PolicyFetchRequest_SignatureType,
) -> bool {
    let algorithm = if signature_type == PolicyFetchRequest_SignatureType::SHA1_RSA {
        SignatureKind::RsaPkcs1Sha1
    } else if signature_type == PolicyFetchRequest_SignatureType::SHA256_RSA {
        SignatureKind::RsaPkcs1Sha256
    } else {
        // `NONE` is treated as unsigned blobs, which is not supported.
        return false;
    };
    verifier.verify(algorithm, key, data, signature)
}

/// A policy validator for payloads of type `P`.
///
/// Configure it with the `validate_*` methods, then call
/// [`start_validation`] or [`CloudPolicyValidator::run_validation`].
pub struct CloudPolicyValidator<P: Message> {
    status: Status,
    policy: Box<PolicyFetchResponse>,
    policy_data: Option<Box<PolicyData>>,
    payload: Box<P>,
    value_validators: Vec<Box<dyn PolicyValueValidator<P> + Send>>,
    value_validation_issues: Vec<ValueValidationIssue>,
    validation_flags: u32,
    timestamp_not_before: i64,
    timestamp_option: ValidateTimestampOption,
    dm_token_option: ValidateDmTokenOption,
    device_id_option: ValidateDeviceIdOption,
    username: String,
    gaia_id: GaiaId,
    canonicalize_user: bool,
    domain: String,
    dm_token: String,
    device_id: String,
    policy_type: String,
    settings_entity_id: String,
    key: Vec<u8>,
    cached_key: Vec<u8>,
    cached_key_signature: Vec<u8>,
    new_cached_key: Vec<u8>,
    new_cached_key_signature: Vec<u8>,
    verification_key: Option<Vec<u8>>,
    owning_domain: String,
    allow_key_rotation: bool,
    verifier: Arc<dyn Verifier + Send + Sync>,
    metric_sink: MetricSink,
    key_overridden: bool,
    google_chrome_branding: bool,
}

impl<P: Message + Send> CloudPolicyValidator<P> {
    /// Creates a validator that checks `policy_response`, which verifies its
    /// signatures with `verifier`. `verification_key` is the baked-in key that
    /// verifies policy signing keys, as [`current_policy_verification_key`]
    /// returns it; `None` skips those checks.
    ///
    /// `key_overridden` says whether the key was given on the command line,
    /// which disables the domain blocklist in test runs.
    pub fn new(
        policy_response: Box<PolicyFetchResponse>,
        verifier: Arc<dyn Verifier + Send + Sync>,
        verification_key: Option<Vec<u8>>,
    ) -> Self {
        Self {
            status: Status::Ok,
            policy: policy_response,
            policy_data: None,
            payload: Box::new(P::default()),
            value_validators: Vec::new(),
            value_validation_issues: Vec::new(),
            validation_flags: 0,
            timestamp_not_before: 0,
            timestamp_option: ValidateTimestampOption::TimestampValidated,
            dm_token_option: ValidateDmTokenOption::DmTokenRequired,
            device_id_option: ValidateDeviceIdOption::DeviceIdRequired,
            username: String::new(),
            gaia_id: GaiaId::default(),
            canonicalize_user: false,
            domain: String::new(),
            dm_token: String::new(),
            device_id: String::new(),
            policy_type: String::new(),
            settings_entity_id: String::new(),
            key: Vec::new(),
            cached_key: Vec::new(),
            cached_key_signature: Vec::new(),
            new_cached_key: Vec::new(),
            new_cached_key_signature: Vec::new(),
            verification_key,
            owning_domain: String::new(),
            allow_key_rotation: false,
            verifier,
            metric_sink: Arc::new(|_, _| {}),
            key_overridden: false,
            google_chrome_branding: false,
        }
    }

    /// Replaces the sink that receives the histogram samples.
    pub fn set_metric_sink(&mut self, sink: MetricSink) {
        self.metric_sink = sink;
    }

    /// Tells the validator that the verification key was given on the command
    /// line (see [`CloudPolicyValidator::new`]).
    pub fn set_key_overridden(&mut self, overridden: bool) {
        self.key_overridden = overridden;
    }

    /// Tells the validator whether this is a Google Chrome build, which applies
    /// the domain blocklist of the policy cache. Defaults to false.
    pub fn set_google_chrome_branding(&mut self, branding: bool) {
        self.google_chrome_branding = branding;
    }

    /// Validation status, which can be read after completion has been signaled.
    pub fn status(&self) -> Status {
        self.status
    }

    /// Whether validation succeeded.
    pub fn success(&self) -> bool {
        self.status == Status::Ok
    }

    /// The policy type being validated.
    pub fn policy_type(&self) -> &str {
        &self.policy_type
    }

    /// The policy response, which the caller may take over once validation is
    /// complete.
    pub fn policy(&mut self) -> &mut Box<PolicyFetchResponse> {
        &mut self.policy
    }

    /// The parsed policy data, set by validation.
    pub fn policy_data(&mut self) -> &mut Option<Box<PolicyData>> {
        &mut self.policy_data
    }

    /// The parsed payload, set by validation.
    pub fn payload(&mut self) -> &mut Box<P> {
        &mut self.payload
    }

    /// Adds a validator for the values of the payload.
    pub fn validate_values(&mut self, value_validator: Box<dyn PolicyValueValidator<P> + Send>) {
        self.validation_flags |= VALIDATE_VALUES;
        self.value_validators.push(value_validator);
    }

    /// `GetValidationResult`. The token comes from the policy data, which only
    /// validation sets. Here the token is empty before validation has run.
    pub fn get_validation_result(&self) -> ValidationResult {
        ValidationResult {
            status: self.status,
            value_validation_issues: self.value_validation_issues.clone(),
            policy_token: self
                .policy_data
                .as_ref()
                .map_or_else(String::new, |data| data.policy_token().to_owned()),
            policy_data_signature: self.policy.policy_data_signature().to_vec(),
        }
    }

    /// Checks that the timestamp is present and not before `not_before`, if
    /// `timestamp_option` is `TimestampValidated`.
    pub fn validate_timestamp(
        &mut self,
        not_before: Time,
        timestamp_option: ValidateTimestampOption,
    ) {
        self.validation_flags |= VALIDATE_TIMESTAMP;
        self.timestamp_not_before = (not_before - Time::UNIX_EPOCH).in_millis();
        self.timestamp_option = timestamp_option;
    }

    /// Checks that the user in the policy matches `account_id`, by GAIA id if
    /// both have one, otherwise by username.
    pub fn validate_user(&mut self, account_id: &AccountId) {
        self.validation_flags |= VALIDATE_USER;
        self.username = account_id.get_user_email().to_owned();
        self.gaia_id = account_id.get_gaia_id().clone();
        // Always canonicalize when falls back to username check, because it
        // checks only for regular users.
        self.canonicalize_user = true;
    }

    /// Checks the username against `expected_user`, and the GAIA id against
    /// `gaia_id` if the policy has one.
    pub fn validate_username_and_gaia_id(&mut self, expected_user: &str, gaia_id: &GaiaId) {
        self.validation_flags |= VALIDATE_USER;
        self.username = expected_user.to_owned();
        self.gaia_id = gaia_id.clone();
        self.canonicalize_user = false;
    }

    /// Checks the username against `expected_user`. Used for device local
    /// accounts, which have no `AccountId`.
    pub fn validate_username(&mut self, expected_user: &str) {
        self.validation_flags |= VALIDATE_USER;
        self.username = expected_user.to_owned();
        self.gaia_id = GaiaId::default();
        self.canonicalize_user = false;
    }

    /// Checks that the policy is addressed to `expected_domain`.
    pub fn validate_domain(&mut self, expected_domain: &str) {
        self.validation_flags |= VALIDATE_DOMAIN;
        self.domain = canonicalize_domain(expected_domain);
    }

    /// Checks the DM token against `expected_dm_token`, unless that is empty.
    pub fn validate_dm_token(
        &mut self,
        expected_dm_token: &str,
        dm_token_option: ValidateDmTokenOption,
    ) {
        self.validation_flags |= VALIDATE_DM_TOKEN;
        self.dm_token = expected_dm_token.to_owned();
        self.dm_token_option = dm_token_option;
    }

    /// Checks the device id against `expected_device_id`, unless that is empty.
    pub fn validate_device_id(
        &mut self,
        expected_device_id: &str,
        device_id_option: ValidateDeviceIdOption,
    ) {
        self.validation_flags |= VALIDATE_DEVICE_ID;
        self.device_id = expected_device_id.to_owned();
        self.device_id_option = device_id_option;
    }

    /// Checks the policy type.
    pub fn validate_policy_type(&mut self, policy_type: &str) {
        self.validation_flags |= VALIDATE_POLICY_TYPE;
        self.policy_type = policy_type.to_owned();
    }

    /// Checks the settings entity id.
    pub fn validate_settings_entity_id(&mut self, settings_entity_id: &str) {
        self.validation_flags |= VALIDATE_ENTITY_ID;
        self.settings_entity_id = settings_entity_id.to_owned();
    }

    /// Checks that the payload can be decoded.
    pub fn validate_payload(&mut self) {
        self.validation_flags |= VALIDATE_PAYLOAD;
    }

    /// Checks that `new_cached_key` is valid by verifying its signature. If
    /// that fails, the deprecated check of `cached_key` against
    /// `owning_domain` and the baked-in key is applied.
    pub fn validate_cached_key(
        &mut self,
        cached_key: &[u8],
        cached_key_signature: &[u8],
        owning_domain: &str,
        new_cached_key: &[u8],
        new_cached_key_signature: &[u8],
    ) {
        self.validation_flags |= VALIDATE_CACHED_KEY;
        self.set_owning_domain(owning_domain);
        self.cached_key = cached_key.to_vec();
        self.cached_key_signature = cached_key_signature.to_vec();
        self.new_cached_key = new_cached_key.to_vec();
        self.new_cached_key_signature = new_cached_key_signature.to_vec();
    }

    /// Checks the signature on the policy blob against `key`.
    pub fn validate_signature(&mut self, key: &[u8]) {
        self.validation_flags |= VALIDATE_SIGNATURE;
        debug_assert!(self.key.is_empty() || self.key == key);
        self.key = key.to_vec();
    }

    /// Checks the signature on the policy blob against `key`, allowing a key
    /// rotation that `owning_domain` certifies.
    pub fn validate_signature_allowing_rotation(&mut self, key: &[u8], owning_domain: &str) {
        self.validation_flags |= VALIDATE_SIGNATURE;
        debug_assert!(self.key.is_empty() || self.key == key);
        self.key = key.to_vec();
        self.set_owning_domain(owning_domain);
        self.allow_key_rotation = true;
    }

    /// Checks the signature of the policy blob against the new key it carries,
    /// for setup when there is no key to check against yet.
    pub fn validate_initial_key(&mut self, owning_domain: &str) {
        self.validation_flags |= VALIDATE_INITIAL_KEY;
        self.set_owning_domain(owning_domain);
    }

    /// Checks the timestamp, DM token and device id against the current
    /// policy. `policy_data` may be `None`: the timestamp lower bound is then
    /// the null `Time` (`base::Time()`, as the C++ default), and the DM token
    /// and device id are empty.
    pub fn validate_against_current_policy(
        &mut self,
        policy_data: Option<&PolicyData>,
        timestamp_option: ValidateTimestampOption,
        dm_token_option: ValidateDmTokenOption,
        device_id_option: ValidateDeviceIdOption,
    ) {
        let (last_policy_timestamp, expected_dm_token, expected_device_id) = match policy_data {
            Some(data) => (
                Time::UNIX_EPOCH + chromium_base::time::TimeDelta::from_millis(data.timestamp()),
                data.request_token().to_owned(),
                data.device_id().to_owned(),
            ),
            None => (Time::default(), String::new(), String::new()),
        };
        self.validate_timestamp(last_policy_timestamp, timestamp_option);
        self.validate_dm_token(&expected_dm_token, dm_token_option);
        self.validate_device_id(&expected_device_id, device_id_option);
    }

    /// Runs validation on the current thread.
    pub fn run_validation(&mut self) {
        self.policy_data = Some(Box::new(PolicyData::default()));
        self.run_checks();
    }

    fn set_owning_domain(&mut self, owning_domain: &str) {
        // Make sure we aren't overwriting the owning domain with a different one.
        debug_assert!(self.owning_domain.is_empty() || self.owning_domain == owning_domain);
        self.owning_domain = owning_domain.to_owned();
    }

    fn record(&self, name: &str, sample: i64) {
        (self.metric_sink)(name, sample);
    }

    fn run_checks(&mut self) {
        self.status = Status::Ok;
        if (self.policy.has_error_code() && self.policy.error_code() != 200)
            || (self.policy.has_error_message() && !self.policy.error_message().is_empty())
        {
            self.status = Status::ErrorCodePresent;
            return;
        }

        // Parse policy data.
        match PolicyData::decode(self.policy.policy_data()) {
            Ok(data) => self.policy_data = Some(Box::new(data)),
            Err(_) => {
                self.policy_data = Some(Box::new(PolicyData::default()));
                self.status = Status::PayloadParseError;
                return;
            }
        }

        // Table of checks. Sorted by descending severity of the error, so the
        // most severe check determines the status.
        type Check<P> = fn(&mut CloudPolicyValidator<P>) -> Status;
        let checks: [(u32, Check<P>); 11] = [
            (VALIDATE_SIGNATURE, Self::check_signature),
            (VALIDATE_INITIAL_KEY, Self::check_initial_key),
            (VALIDATE_CACHED_KEY, Self::check_cached_key),
            (VALIDATE_POLICY_TYPE, Self::check_policy_type),
            (VALIDATE_ENTITY_ID, Self::check_entity_id),
            (VALIDATE_DM_TOKEN, Self::check_dm_token),
            (VALIDATE_DEVICE_ID, Self::check_device_id),
            (VALIDATE_USER, Self::check_user),
            (VALIDATE_DOMAIN, Self::check_domain),
            (VALIDATE_TIMESTAMP, Self::check_timestamp),
            (VALIDATE_PAYLOAD, Self::check_payload),
        ];
        for (flag, check) in checks {
            if self.validation_flags & flag != 0 {
                self.status = check(self);
                if self.status != Status::Ok {
                    return;
                }
            }
        }
        if self.validation_flags & VALIDATE_VALUES != 0 {
            self.status = self.check_values();
        }
    }

    /// `CheckProtoPayload`, the payload hook of `CloudPolicyValidator<P>`.
    fn check_payload(&mut self) -> Status {
        let value = match &self.policy_data {
            Some(data) if data.has_policy_value() => data.policy_value().to_vec(),
            _ => return Status::PolicyParseError,
        };
        match P::decode(&value) {
            Ok(payload) => {
                *self.payload = payload;
                Status::Ok
            }
            Err(_) => Status::PolicyParseError,
        }
    }

    /// The value hook of `CloudPolicyValidator<P>`. Always OK: the value
    /// validation results do not reject the blob yet (crbug.com/794848).
    fn check_values(&mut self) -> Status {
        for value_validator in &self.value_validators {
            value_validator.validate_values(&self.payload, &mut self.value_validation_issues);
        }
        Status::Ok
    }

    /// `CheckNewPublicKeyVerificationSignature`: verifies the new public key
    /// with the baked-in key, falling back to the deprecated signature.
    fn check_new_public_key_verification_signature(&mut self) -> bool {
        let Some(verification_key) = self.verification_key.clone() else {
            // Skipped when the key is disabled on the command line.
            return true;
        };
        let policy = &self.policy;
        if policy.has_new_public_key_verification_data()
            && policy.has_new_public_key_verification_data_signature()
            && verify_signature(
                self.verifier.as_ref(),
                policy.new_public_key_verification_data(),
                &verification_key,
                policy.new_public_key_verification_data_signature(),
                PolicyFetchRequest_SignatureType::SHA256_RSA,
            )
            && self.check_public_key_verification_data(
                policy.new_public_key_verification_data(),
                policy.new_public_key(),
            )
        {
            self.record(
                METRIC_KEY_SIGNATURE_VERIFICATION,
                MetricKeySignatureVerification::Success as i64,
            );
            // Signature verification succeeded.
            return true;
        }

        // Fallback to the deprecated signature to check if that works.
        if !self
            .policy
            .has_new_public_key_verification_signature_deprecated()
        {
            self.record(
                METRIC_KEY_SIGNATURE_VERIFICATION,
                MetricKeySignatureVerification::Failed as i64,
            );
            // The policy does not contain a verification signature.
            return false;
        }
        let new_public_key = self.policy.new_public_key().to_vec();
        let deprecated_signature = self
            .policy
            .new_public_key_verification_signature_deprecated()
            .to_vec();
        if !self.check_verification_key_signature_deprecated(
            &new_public_key,
            &verification_key,
            &deprecated_signature,
        ) {
            self.record(
                METRIC_KEY_SIGNATURE_VERIFICATION,
                MetricKeySignatureVerification::Failed as i64,
            );
            return false;
        }
        self.record(
            METRIC_KEY_SIGNATURE_VERIFICATION,
            MetricKeySignatureVerification::DeprecatedSuccess as i64,
        );
        true
    }

    /// `CheckVerificationKeySignatureDeprecated`: verifies `signature` over the
    /// key and the domain it belongs to.
    fn check_verification_key_signature_deprecated(
        &self,
        key: &[u8],
        verification_key: &[u8],
        signature: &[u8],
    ) -> bool {
        // If no owning domain was supplied, use the domain of the policy itself.
        let domain = if self.owning_domain.is_empty() {
            self.extract_domain_from_policy()
        } else {
            self.owning_domain.clone()
        };
        if domain.is_empty() {
            return false;
        }
        let signed_data = DEPRECATEDPolicyPublicKeyAndDomain {
            new_public_key: Some(key.to_vec()),
            domain: Some(domain),
            ..Default::default()
        };
        let signed_data_as_string = signed_data.encode();
        verify_signature(
            self.verifier.as_ref(),
            &signed_data_as_string,
            verification_key,
            signature,
            PolicyFetchRequest_SignatureType::SHA256_RSA,
        )
    }

    /// `ExtractDomainFromPolicy`: the domain of the username in the policy, or
    /// an empty string if there is no username.
    fn extract_domain_from_policy(&self) -> String {
        match &self.policy_data {
            Some(data) if data.has_username() => {
                extract_domain_name(&canonical_email(data.username()))
            }
            _ => String::new(),
        }
    }

    /// `CheckPublicKeyVerificationData`: the data parses, certifies
    /// `expected_public_key` and names the domain of the policy.
    fn check_public_key_verification_data(
        &self,
        new_public_key_verification_data: &[u8],
        expected_public_key: &[u8],
    ) -> bool {
        let Ok(public_key_data) =
            PublicKeyVerificationData::decode(new_public_key_verification_data)
        else {
            return false;
        };
        if public_key_data.new_public_key() != expected_public_key {
            return false;
        }
        if public_key_data.domain() != self.extract_domain_from_policy() {
            return false;
        }
        true
    }

    /// `GetSignatureType`: the signature type of the policy, SHA1 if unset.
    fn get_signature_type(&self) -> PolicyFetchRequest_SignatureType {
        self.policy
            .policy_data_signature_type
            .unwrap_or(PolicyFetchRequest_SignatureType::SHA1_RSA)
    }

    /// `CheckSignature`.
    fn check_signature(&mut self) -> Status {
        let key = self.key.clone();
        let mut signature_key = key.clone();
        let signature_type = self.get_signature_type();
        if self.policy.has_new_public_key() && self.allow_key_rotation {
            signature_key = self.policy.new_public_key().to_vec();
            if !self.policy.has_new_public_key_signature()
                || !verify_signature(
                    self.verifier.as_ref(),
                    self.policy.new_public_key(),
                    &key,
                    self.policy.new_public_key_signature(),
                    signature_type,
                )
            {
                // New public key rotation signature verification failed.
                return Status::BadSignature;
            }
            if !self.check_new_public_key_verification_signature() {
                // New public key root verification failed.
                return Status::BadKeyVerificationSignature;
            }
        }

        if !self.policy.has_policy_data_signature()
            || !verify_signature(
                self.verifier.as_ref(),
                self.policy.policy_data(),
                &signature_key,
                self.policy.policy_data_signature(),
                signature_type,
            )
        {
            // Policy signature validation failed.
            return Status::BadSignature;
        }
        Status::Ok
    }

    /// `CheckInitialKey`.
    fn check_initial_key(&mut self) -> Status {
        let signature_type = self.get_signature_type();
        if !self.policy.has_new_public_key()
            || !self.policy.has_policy_data_signature()
            || !verify_signature(
                self.verifier.as_ref(),
                self.policy.policy_data(),
                self.policy.new_public_key(),
                self.policy.policy_data_signature(),
                signature_type,
            )
        {
            // Initial policy signature validation failed.
            return Status::BadInitialSignature;
        }
        if !self.check_new_public_key_verification_signature() {
            // Initial policy root signature validation failed.
            return Status::BadKeyVerificationSignature;
        }
        Status::Ok
    }

    /// `CheckCachedKey`.
    fn check_cached_key(&mut self) -> Status {
        let Some(verification_key) = self.verification_key.clone() else {
            // Skipped when the key is disabled on the command line.
            return Status::Ok;
        };
        // Blocked domains are rejected, crbug.com/579054636.
        let policy_domain = self.extract_domain_from_policy();
        for domain in [self.owning_domain.as_str(), policy_domain.as_str()] {
            if !domain.is_empty()
                && is_domain_blocked_from_policy_cache(
                    domain,
                    self.key_overridden,
                    self.google_chrome_branding,
                )
            {
                self.record(
                    METRIC_KEY_SIGNATURE_VERIFICATION,
                    MetricKeySignatureVerification::Failed as i64,
                );
                return Status::BadKeyVerificationSignature;
            }
        }

        let new_cached_key = self.new_cached_key.clone();
        let new_cached_key_signature = self.new_cached_key_signature.clone();
        let cached_key = self.cached_key.clone();
        if verify_signature(
            self.verifier.as_ref(),
            &new_cached_key,
            &verification_key,
            &new_cached_key_signature,
            PolicyFetchRequest_SignatureType::SHA256_RSA,
        ) && self.check_public_key_verification_data(&new_cached_key, &cached_key)
        {
            self.record(
                METRIC_KEY_SIGNATURE_VERIFICATION,
                MetricKeySignatureVerification::Success as i64,
            );
            // Signature verification succeeded.
            return Status::Ok;
        }

        // The new signature failed. Try the deprecated check.
        let cached_key_signature = self.cached_key_signature.clone();
        if !self.check_verification_key_signature_deprecated(
            &cached_key,
            &verification_key,
            &cached_key_signature,
        ) {
            self.record(
                METRIC_KEY_SIGNATURE_VERIFICATION,
                MetricKeySignatureVerification::Failed as i64,
            );
            return Status::BadKeyVerificationSignature;
        }
        self.record(
            METRIC_KEY_SIGNATURE_VERIFICATION,
            MetricKeySignatureVerification::DeprecatedSuccess as i64,
        );
        Status::Ok
    }

    /// `CheckPolicyType`.
    fn check_policy_type(&mut self) -> Status {
        match &self.policy_data {
            Some(data) if data.has_policy_type() && data.policy_type() == self.policy_type => {
                Status::Ok
            }
            _ => Status::WrongPolicyType,
        }
    }

    /// `CheckEntityId`.
    fn check_entity_id(&mut self) -> Status {
        match &self.policy_data {
            Some(data)
                if data.has_settings_entity_id()
                    && data.settings_entity_id() == self.settings_entity_id =>
            {
                Status::Ok
            }
            _ => Status::WrongSettingsEntityId,
        }
    }

    /// `CheckTimestamp`.
    fn check_timestamp(&mut self) -> Status {
        if self.timestamp_option == ValidateTimestampOption::TimestampNotValidated {
            return Status::Ok;
        }
        let Some(data) = &self.policy_data else {
            return Status::BadTimestamp;
        };
        if !data.has_timestamp() {
            // Policy timestamp missing.
            return Status::BadTimestamp;
        }
        if data.timestamp() < self.timestamp_not_before {
            // Policy too old.
            return Status::BadTimestamp;
        }
        Status::Ok
    }

    /// `CheckDMToken`.
    fn check_dm_token(&mut self) -> Status {
        let Some(data) = &self.policy_data else {
            return Status::BadDmToken;
        };
        if self.dm_token_option == ValidateDmTokenOption::DmTokenRequired
            && (!data.has_request_token() || data.request_token().is_empty())
        {
            return Status::BadDmToken;
        }
        if !self.dm_token.is_empty() && data.request_token() != self.dm_token {
            return Status::BadDmToken;
        }
        Status::Ok
    }

    /// `CheckDeviceId`.
    fn check_device_id(&mut self) -> Status {
        let Some(data) = &self.policy_data else {
            return Status::BadDeviceId;
        };
        if self.device_id_option == ValidateDeviceIdOption::DeviceIdRequired
            && (!data.has_device_id() || data.device_id().is_empty())
        {
            return Status::BadDeviceId;
        }
        if !self.device_id.is_empty() && data.device_id() != self.device_id {
            return Status::BadDeviceId;
        }
        Status::Ok
    }

    /// `CheckUser`.
    fn check_user(&mut self) -> Status {
        let Some(data) = self.policy_data.as_deref() else {
            return Status::BadUser;
        };
        if !data.has_username() && !data.has_gaia_id() {
            // Policy is missing user name and gaia id.
            return Status::BadUser;
        }
        if data.has_gaia_id() && !data.gaia_id().is_empty() && !self.gaia_id.empty() {
            let actual = GaiaId::new(data.gaia_id().to_owned());
            if self.gaia_id != actual {
                self.record(
                    METRIC_POLICY_USER_VERIFICATION,
                    MetricPolicyUserVerification::GaiaIdFailed as i64,
                );
                return Status::BadUser;
            }
            self.record(
                METRIC_POLICY_USER_VERIFICATION,
                MetricPolicyUserVerification::GaiaIdSucceeded as i64,
            );
        } else {
            let mut expected = self.username.clone();
            let mut actual = data.username().to_owned();
            if self.canonicalize_user {
                expected = canonical_email(&expected);
                actual = canonical_email(&actual);
            }
            if expected != actual {
                self.record(
                    METRIC_POLICY_USER_VERIFICATION,
                    MetricPolicyUserVerification::UsernameFailed as i64,
                );
                return Status::BadUser;
            }
            if self.gaia_id.empty() {
                self.record(
                    METRIC_POLICY_USER_VERIFICATION,
                    MetricPolicyUserVerification::UsernameSucceeded as i64,
                );
            } else {
                self.record(
                    METRIC_POLICY_USER_VERIFICATION,
                    MetricPolicyUserVerification::GaiaIdMissingUsernameSucceeded as i64,
                );
            }
        }
        Status::Ok
    }

    /// `CheckDomain`.
    fn check_domain(&mut self) -> Status {
        let policy_domain = self.extract_domain_from_policy();
        if policy_domain.is_empty() {
            // Policy is missing user name.
            return Status::BadUser;
        }
        if self.domain != policy_domain {
            return Status::BadUser;
        }
        Status::Ok
    }
}

/// `CloudPolicyValidatorBase::CompletionCallback`: called with the finished
/// validator, on the reply queue.
pub type CompletionCallback<P> = Box<dyn FnOnce(&mut CloudPolicyValidator<P>) + Send>;

/// `StartValidation`: runs the validation on the `background` queue, then
/// calls `completion` with the validator on the `reply` queue. The validator
/// moves between the two threads, so its verifier and value validators must be
/// `Send`.
///
/// Returns false if the background queue no longer accepts tasks, in which
/// case the validator is dropped, as with the C++ `PostTask`.
pub fn start_validation<P>(
    validator: Box<CloudPolicyValidator<P>>,
    background: &RemotePoster,
    reply: RemotePoster,
    completion: CompletionCallback<P>,
) -> bool
where
    P: Message + Send + 'static,
{
    background.post(move || {
        let mut validator = validator;
        validator.run_validation();
        reply.post(move || {
            let mut validator = validator;
            completion(&mut validator);
        });
    })
}

#[cfg(test)]
mod tests;
