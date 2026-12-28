// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cloud_policy_validator_unittest.cc`, and tests of the helpers.
//!
//! The payload is `ExternalPolicyData` in place of `CloudPolicySettings`, and
//! the signatures are those of [`FakeRsa`]. See the crate documentation.

use std::sync::{Arc, Mutex};

use chromium_base::command_line::CommandLine;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::components::policy::proto::chrome_extension_policy::ExternalPolicyData;
use chromium_proto::components::policy::proto::device_management_backend::{
    PolicyData, PolicyFetchResponse,
};
use chromium_proto::wire::Message;
use components_policy_s1::cloud_policy_constants::{
    dm_protocol, TEST_DOMAIN1, TEST_DOMAIN2, TEST_DOMAIN3,
};
use components_policy_s1::policy_switches::switches;
use components_policy_s1::policy_value_validator::Severity;
use third_party_api::crypto::{SignatureKind, Verifier};

use super::*;

/// A verifier that rejects every signature.
struct RejectAll;

impl Verifier for RejectAll {
    fn verify(&self, _kind: SignatureKind, _key: &[u8], _data: &[u8], _signature: &[u8]) -> bool {
        false
    }
}

fn validator_for(response: PolicyFetchResponse) -> CloudPolicyValidator<ExternalPolicyData> {
    CloudPolicyValidator::new(Box::new(response), Arc::new(RejectAll), None)
}

#[test]
fn blocked_domains_list() {
    // `CloudPolicyValidatorBlockedDomainsTest.BlockedDomainsList`.
    let list = components_policy_s1::cloud_policy_constants::POLICY_CACHE_BLOCKED_DOMAINS;
    assert!(list.contains(&TEST_DOMAIN1));
    assert!(list.contains(&TEST_DOMAIN2));
    assert!(list.contains(&TEST_DOMAIN3));
    assert!(!list.contains(&"google.com"));
}

#[test]
fn blocked_domains_apply_only_to_branded_builds_without_override() {
    assert!(is_domain_blocked_from_policy_cache(
        "Example.COM",
        false,
        true
    ));
    assert!(!is_domain_blocked_from_policy_cache(
        "Example.COM",
        false,
        false
    ));
    assert!(!is_domain_blocked_from_policy_cache(
        "example.com",
        true,
        true
    ));
}

#[test]
fn status_strings_match_the_cpp() {
    assert_eq!(Status::Ok.to_str(), "OK");
    assert_eq!(
        Status::BadKeyVerificationSignature.to_str(),
        "BAD_KEY_VERIFICATION_SIGNATURE"
    );
    assert_eq!(Status::ValueError.to_str(), "VALUE_ERROR");
}

#[test]
fn error_code_in_the_blob_is_reported() {
    let mut validator = validator_for(PolicyFetchResponse {
        error_code: Some(500),
        ..Default::default()
    });
    validator.run_validation();
    assert_eq!(validator.status(), Status::ErrorCodePresent);
    assert!(!validator.success());
}

#[test]
fn undecodable_policy_data_is_a_parse_error() {
    let mut validator = validator_for(PolicyFetchResponse {
        policy_data: Some(vec![0xff]),
        ..Default::default()
    });
    validator.run_validation();
    assert_eq!(validator.status(), Status::PayloadParseError);
}

#[test]
fn wrong_policy_type_is_reported() {
    let data = PolicyData {
        policy_type: Some("a".to_owned()),
        ..Default::default()
    };
    let mut validator = validator_for(PolicyFetchResponse {
        policy_data: Some(data.encode()),
        ..Default::default()
    });
    validator.validate_policy_type("b");
    validator.run_validation();
    assert_eq!(validator.status(), Status::WrongPolicyType);
}

#[test]
fn verification_key_comes_from_the_command_line() {
    let mut command_line = CommandLine::from_argv(["chrome"]);
    command_line.append_switch(switches::POLICY_VERIFICATION_KEY, "YWJj");
    assert_eq!(
        current_policy_verification_key(&command_line, false, true),
        Some(b"abc".to_vec())
    );
    // The Chrome OS switch that disables the key is honoured only on Chrome OS.
    command_line.append_switch(switches::DISABLE_POLICY_KEY_VERIFICATION, "");
    assert_eq!(
        current_policy_verification_key(&command_line, false, true),
        Some(b"abc".to_vec())
    );
    assert_eq!(
        current_policy_verification_key(&command_line, true, true),
        None
    );
}

#[test]
#[should_panic(expected = "only for tests")]
fn verification_key_switch_is_refused_outside_of_tests() {
    let mut command_line = CommandLine::from_argv(["chrome"]);
    command_line.append_switch(switches::POLICY_VERIFICATION_KEY, "YWJj");
    current_policy_verification_key(&command_line, false, false);
}

const FAKE_DEVICE_ID: &str = "device-id";
const FAKE_DOMAIN: &str = "example.com";
const FAKE_GAIA_ID: &str = "0000111111";
const FAKE_TIMESTAMP: i64 = 365 * 24 * 60 * 60 * 1000;
const FAKE_TOKEN: &str = "token";
const FAKE_USERNAME: &str = "username@example.com";

const SIGNING_KEY: &[u8] = b"signing key";
const NEW_SIGNING_KEY: &[u8] = b"new signing key";
const VERIFICATION_KEY: &[u8] = b"verification key";

/// A signature scheme for tests. The signature names the kind, the key and the
/// data, so it verifies only for exactly these three.
struct FakeRsa;

fn sign(kind: SignatureKind, key: &[u8], data: &[u8]) -> Vec<u8> {
    format!("{kind:?}|{key:?}|{data:?}").into_bytes()
}

impl Verifier for FakeRsa {
    fn verify(&self, kind: SignatureKind, key: &[u8], data: &[u8], signature: &[u8]) -> bool {
        signature == sign(kind, key, data)
    }
}

/// `PolicyBuilder::GetTestSigningKeySignature` and
/// `GetTestOtherSigningKeySignature`: the deprecated signature over a key and
/// the domain.
fn deprecated_key_signature(key: &[u8]) -> Vec<u8> {
    let signed = DEPRECATEDPolicyPublicKeyAndDomain {
        new_public_key: Some(key.to_vec()),
        domain: Some(FAKE_DOMAIN.to_owned()),
        ..Default::default()
    };
    sign(
        SignatureKind::RsaPkcs1Sha256,
        VERIFICATION_KEY,
        &signed.encode(),
    )
}

/// `PolicyBuilder`.
struct PolicyBuilder {
    policy: PolicyFetchResponse,
    policy_data: PolicyData,
    payload: Option<ExternalPolicyData>,
    signing_key: Option<&'static [u8]>,
    new_signing_key: Option<&'static [u8]>,
    signature_type: PolicyFetchRequest_SignatureType,
}

impl PolicyBuilder {
    fn new() -> Self {
        Self {
            policy: PolicyFetchResponse::default(),
            policy_data: PolicyData {
                policy_type: Some(user_policy_type().to_owned()),
                timestamp: Some(FAKE_TIMESTAMP),
                gaia_id: Some(FAKE_GAIA_ID.to_owned()),
                request_token: Some(FAKE_TOKEN.to_owned()),
                username: Some(FAKE_USERNAME.to_owned()),
                device_id: Some(FAKE_DEVICE_ID.to_owned()),
                ..Default::default()
            },
            payload: Some(ExternalPolicyData {
                download_url: Some("https://policy.test/".to_owned()),
                ..Default::default()
            }),
            signing_key: Some(SIGNING_KEY),
            new_signing_key: None,
            signature_type: PolicyFetchRequest_SignatureType::SHA256_RSA,
        }
    }

    fn unset_signing_keys(&mut self) {
        self.signing_key = None;
        self.new_signing_key = None;
    }

    fn kind(&self) -> SignatureKind {
        if self.signature_type == PolicyFetchRequest_SignatureType::SHA1_RSA {
            SignatureKind::RsaPkcs1Sha1
        } else {
            SignatureKind::RsaPkcs1Sha256
        }
    }

    fn build(&mut self) {
        if let Some(payload) = &self.payload {
            self.policy_data.policy_value = Some(payload.encode());
        }
        let kind = self.kind();
        let data = self.policy_data.encode();
        let policy = &mut self.policy;
        policy.policy_data_signature = None;
        let key = if let Some(new_key) = self.new_signing_key {
            policy.new_public_key = Some(new_key.to_vec());
            policy.new_public_key_verification_signature_deprecated =
                Some(deprecated_key_signature(new_key));
            let verification_data = PublicKeyVerificationData {
                new_public_key: Some(new_key.to_vec()),
                domain: Some(FAKE_DOMAIN.to_owned()),
                new_public_key_version: Some(1),
                ..Default::default()
            }
            .encode();
            policy.new_public_key_verification_data_signature = Some(sign(
                SignatureKind::RsaPkcs1Sha256,
                VERIFICATION_KEY,
                &verification_data,
            ));
            policy.new_public_key_verification_data = Some(verification_data);
            if let Some(key) = self.signing_key {
                policy.new_public_key_signature = Some(sign(kind, key, new_key));
            }
            Some(new_key)
        } else {
            policy.new_public_key = None;
            policy.new_public_key_verification_signature_deprecated = None;
            policy.new_public_key_signature = None;
            policy.new_public_key_verification_data = None;
            policy.new_public_key_verification_data_signature = None;
            self.signing_key
        };
        if let Some(key) = key {
            policy.policy_data_signature = Some(sign(kind, key, &data));
            policy.policy_data_signature_type = Some(self.signature_type);
        }
        policy.policy_data = Some(data);
    }
}

fn user_policy_type() -> &'static str {
    dm_protocol::get_chrome_user_policy_type(dm_protocol::BuildPlatform::Linux)
}

struct FakeUserPolicyValueValidator;

impl PolicyValueValidator<ExternalPolicyData> for FakeUserPolicyValueValidator {
    fn validate_values(
        &self,
        _payload: &ExternalPolicyData,
        issues: &mut Vec<ValueValidationIssue>,
    ) -> bool {
        issues.push(ValueValidationIssue {
            policy_name: "fake-policy-name".to_owned(),
            severity: Severity::Error,
            message: "fake-message".to_owned(),
        });
        false
    }
}

/// `CloudPolicyValidatorTest`.
struct Fixture {
    timestamp_option: ValidateTimestampOption,
    dm_token_option: ValidateDmTokenOption,
    device_id_option: ValidateDeviceIdOption,
    allow_key_rotation: bool,
    existing_dm_token: &'static str,
    existing_device_id: &'static str,
    owning_domain: &'static str,
    cached_key_signature: Vec<u8>,
    validate_by_gaia_id: bool,
    validate_values: bool,
    verification_key: Option<Vec<u8>>,
    google_chrome_branding: bool,
    policy: PolicyBuilder,
}

impl Fixture {
    fn new() -> Self {
        let mut policy = PolicyBuilder::new();
        policy.new_signing_key = Some(NEW_SIGNING_KEY);
        Self {
            timestamp_option: ValidateTimestampOption::TimestampValidated,
            dm_token_option: ValidateDmTokenOption::DmTokenRequired,
            device_id_option: ValidateDeviceIdOption::DeviceIdRequired,
            allow_key_rotation: true,
            existing_dm_token: FAKE_TOKEN,
            existing_device_id: FAKE_DEVICE_ID,
            owning_domain: FAKE_DOMAIN,
            cached_key_signature: deprecated_key_signature(SIGNING_KEY),
            validate_by_gaia_id: true,
            validate_values: false,
            verification_key: Some(VERIFICATION_KEY.to_vec()),
            google_chrome_branding: false,
            policy,
        }
    }

    fn create_validator(&self) -> CloudPolicyValidator<ExternalPolicyData> {
        let response = self.policy.policy.clone();
        let data = response.new_public_key_verification_data().to_vec();
        let data_signature = response
            .new_public_key_verification_data_signature()
            .to_vec();
        let mut v = CloudPolicyValidator::new(
            Box::new(response),
            Arc::new(FakeRsa),
            self.verification_key.clone(),
        );
        v.set_google_chrome_branding(self.google_chrome_branding);
        v.validate_timestamp(
            Time::UNIX_EPOCH + TimeDelta::from_millis(FAKE_TIMESTAMP),
            self.timestamp_option,
        );
        if self.validate_by_gaia_id {
            v.validate_username_and_gaia_id("", &GaiaId::new(FAKE_GAIA_ID.to_owned()));
        } else {
            v.validate_username(FAKE_USERNAME);
        }
        if !self.owning_domain.is_empty() {
            v.validate_domain(self.owning_domain);
        }
        v.validate_dm_token(self.existing_dm_token, self.dm_token_option);
        v.validate_device_id(self.existing_device_id, self.device_id_option);
        v.validate_policy_type(user_policy_type());
        v.validate_payload();
        v.validate_cached_key(
            SIGNING_KEY,
            &self.cached_key_signature,
            self.owning_domain,
            &data,
            &data_signature,
        );
        if self.allow_key_rotation {
            v.validate_signature_allowing_rotation(SIGNING_KEY, self.owning_domain);
            v.validate_initial_key(self.owning_domain);
        } else {
            v.validate_signature(SIGNING_KEY);
        }
        if self.validate_values {
            v.validate_values(Box::new(FakeUserPolicyValueValidator));
        }
        v
    }

    /// `ValidatePolicy` with the policy as it is.
    fn status(&self) -> Status {
        let mut v = self.create_validator();
        v.run_validation();
        v.status()
    }

    /// `Validate`: builds the policy first.
    fn build_status(&mut self) -> Status {
        self.policy.build();
        self.status()
    }

    /// `Validate` with `CheckSuccessfulValidation`.
    fn check_success(&mut self) {
        self.policy.build();
        let mut v = self.create_validator();
        v.run_validation();
        assert_eq!(v.status(), Status::Ok);
        assert!(v.success());
        assert_eq!(v.policy().encode(), self.policy.policy.encode());
        let data = v.policy_data().as_ref().map(|data| data.encode());
        assert_eq!(data, Some(self.policy.policy_data.encode()));
        let payload = self.policy.payload.as_ref().map(|p| p.encode());
        assert_eq!(Some(v.payload().encode()), payload);
    }
}

#[test]
fn successful_validation_with_disabled_key_verification() {
    let mut f = Fixture::new();
    // The key that `current_policy_verification_key` gives on a test image.
    f.verification_key = None;
    f.check_success();
}

#[test]
fn successful_validation() {
    let mut f = Fixture::new();
    f.policy.build();
    let background = TaskQueue::default();
    let reply = TaskQueue::default();
    let status = Arc::new(Mutex::new(None));
    let seen = status.clone();
    assert!(start_validation(
        Box::new(f.create_validator()),
        &background.remote_poster(),
        reply.remote_poster(),
        Box::new(move |v| *seen.lock().unwrap() = Some(v.status())),
    ));
    background.run_until_idle();
    assert_eq!(*status.lock().unwrap(), None);
    reply.run_until_idle();
    assert_eq!(*status.lock().unwrap(), Some(Status::Ok));
}

#[test]
fn successful_run_validation() {
    let mut f = Fixture::new();
    f.check_success();
}

#[test]
fn successful_run_validation_with_no_existing_dm_token() {
    let mut f = Fixture::new();
    f.existing_dm_token = "";
    f.check_success();
}

#[test]
fn successful_run_validation_with_no_dm_tokens() {
    let mut f = Fixture::new();
    f.existing_dm_token = "";
    f.policy.policy_data.request_token = None;
    f.dm_token_option = ValidateDmTokenOption::DmTokenNotRequired;
    f.check_success();
}

#[test]
fn successful_run_validation_with_no_existing_device_id() {
    let mut f = Fixture::new();
    f.existing_device_id = "";
    f.check_success();
}

#[test]
fn successful_run_validation_with_no_device_id() {
    let mut f = Fixture::new();
    f.existing_device_id = "";
    f.policy.policy_data.device_id = None;
    f.device_id_option = ValidateDeviceIdOption::DeviceIdNotRequired;
    f.check_success();
}

#[test]
fn successful_run_validation_with_timestamp_from_the_future() {
    let mut f = Fixture::new();
    f.policy.policy_data.timestamp = Some(FAKE_TIMESTAMP + 3 * 60 * 60 * 1000);
    assert_eq!(f.build_status(), Status::Ok);
}

#[test]
fn successful_validation_with_signature_type_sha1() {
    let mut f = Fixture::new();
    f.policy.signature_type = PolicyFetchRequest_SignatureType::SHA1_RSA;
    f.policy.policy_data.policy_type =
        Some(dm_protocol::CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE.to_owned());
    f.policy.build();
    let mut v = f.create_validator();
    v.validate_policy_type(dm_protocol::CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE);
    v.run_validation();
    assert_eq!(v.status(), Status::Ok);
}

#[test]
fn successful_validation_with_missing_signature_type() {
    let mut f = Fixture::new();
    f.policy.signature_type = PolicyFetchRequest_SignatureType::SHA1_RSA;
    f.policy.policy_data.policy_type =
        Some(dm_protocol::CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE.to_owned());
    f.policy.build();
    f.policy.policy.policy_data_signature_type = None;
    let mut v = f.create_validator();
    v.validate_policy_type(dm_protocol::CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE);
    v.run_validation();
    assert_eq!(v.status(), Status::Ok);
}

#[test]
fn successful_validation_with_signature_type_sha256() {
    let mut f = Fixture::new();
    f.policy.signature_type = PolicyFetchRequest_SignatureType::SHA256_RSA;
    f.policy.policy_data.policy_type =
        Some(dm_protocol::CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE.to_owned());
    f.policy.build();
    let mut v = f.create_validator();
    v.validate_policy_type(dm_protocol::CHROME_MACHINE_LEVEL_USER_CLOUD_POLICY_TYPE);
    v.run_validation();
    assert_eq!(v.status(), Status::Ok);
}

#[test]
fn failed_validation_with_signature_type_none() {
    let mut f = Fixture::new();
    f.policy.signature_type = PolicyFetchRequest_SignatureType::SHA1_RSA;
    f.policy.policy_data.policy_type = Some(user_policy_type().to_owned());
    f.policy.build();
    f.policy.policy.policy_data_signature_type = Some(PolicyFetchRequest_SignatureType::NONE);
    let mut v = f.create_validator();
    v.validate_policy_type(user_policy_type());
    v.run_validation();
    assert_eq!(v.status(), Status::BadSignature);
}

#[test]
fn username_canonicalization() {
    let mut f = Fixture::new();
    f.policy.policy_data.username = Some(FAKE_USERNAME.to_ascii_uppercase());
    assert_eq!(f.build_status(), Status::Ok);
}

#[test]
fn error_no_policy_type() {
    let mut f = Fixture::new();
    f.policy.policy_data.policy_type = None;
    assert_eq!(f.build_status(), Status::WrongPolicyType);
}

#[test]
fn error_wrong_policy_type() {
    let mut f = Fixture::new();
    f.policy.policy_data.policy_type = Some("invalid".to_owned());
    assert_eq!(f.build_status(), Status::WrongPolicyType);
}

#[test]
fn error_no_timestamp() {
    let mut f = Fixture::new();
    f.policy.policy_data.timestamp = None;
    assert_eq!(f.build_status(), Status::BadTimestamp);
}

#[test]
fn ignore_missing_timestamp() {
    let mut f = Fixture::new();
    f.timestamp_option = ValidateTimestampOption::TimestampNotValidated;
    f.policy.policy_data.timestamp = None;
    assert_eq!(f.build_status(), Status::Ok);
}

#[test]
fn error_old_timestamp() {
    let mut f = Fixture::new();
    f.policy.policy_data.timestamp = Some(FAKE_TIMESTAMP - 5 * 60 * 1000);
    assert_eq!(f.build_status(), Status::BadTimestamp);
}

#[test]
fn error_no_dm_token() {
    let mut f = Fixture::new();
    f.policy.policy_data.request_token = None;
    assert_eq!(f.build_status(), Status::BadDmToken);
}

#[test]
fn error_no_dm_token_not_required() {
    let mut f = Fixture::new();
    // The existing policy has a token, so the new one must have it too.
    f.policy.policy_data.request_token = None;
    f.dm_token_option = ValidateDmTokenOption::DmTokenNotRequired;
    assert_eq!(f.build_status(), Status::BadDmToken);
}

#[test]
fn error_no_dm_token_no_token_passed() {
    let mut f = Fixture::new();
    f.existing_dm_token = "";
    f.policy.policy_data.request_token = None;
    assert_eq!(f.build_status(), Status::BadDmToken);
}

#[test]
fn error_invalid_dm_token() {
    let mut f = Fixture::new();
    f.policy.policy_data.request_token = Some("invalid".to_owned());
    assert_eq!(f.build_status(), Status::BadDmToken);
}

#[test]
fn error_no_device_id() {
    let mut f = Fixture::new();
    f.policy.policy_data.device_id = None;
    assert_eq!(f.build_status(), Status::BadDeviceId);
}

#[test]
fn error_no_device_id_not_required() {
    let mut f = Fixture::new();
    f.policy.policy_data.device_id = None;
    f.device_id_option = ValidateDeviceIdOption::DeviceIdNotRequired;
    assert_eq!(f.build_status(), Status::BadDeviceId);
}

#[test]
fn error_no_device_id_no_device_id_passed() {
    let mut f = Fixture::new();
    f.existing_device_id = "";
    f.policy.policy_data.device_id = None;
    assert_eq!(f.build_status(), Status::BadDeviceId);
}

#[test]
fn error_invalid_device_id() {
    let mut f = Fixture::new();
    f.policy.policy_data.device_id = Some("invalid".to_owned());
    assert_eq!(f.build_status(), Status::BadDeviceId);
}

#[test]
fn error_no_policy_value() {
    let mut f = Fixture::new();
    f.policy.payload = None;
    assert_eq!(f.build_status(), Status::PolicyParseError);
}

#[test]
fn error_invalid_policy_value() {
    let mut f = Fixture::new();
    f.policy.payload = None;
    f.policy.policy_data.policy_value = Some(b"invalid".to_vec());
    assert_eq!(f.build_status(), Status::PolicyParseError);
}

#[test]
fn error_no_username() {
    let mut f = Fixture::new();
    f.validate_by_gaia_id = false;
    f.policy.policy_data.username = None;
    assert_eq!(f.build_status(), Status::BadUser);
}

#[test]
fn error_invalid_username() {
    let mut f = Fixture::new();
    f.validate_by_gaia_id = false;
    f.policy.policy_data.username = Some("invalid@example.com".to_owned());
    assert_eq!(f.build_status(), Status::BadUser);
}

#[test]
fn successful_by_username() {
    let mut f = Fixture::new();
    f.validate_by_gaia_id = false;
    f.policy.policy_data.gaia_id = None;
    assert_eq!(f.build_status(), Status::Ok);
}

#[test]
fn error_no_gaia_id() {
    let mut f = Fixture::new();
    f.policy.policy_data.gaia_id = None;
    assert_eq!(f.build_status(), Status::BadUser);
}

#[test]
fn error_invalid_gaia_id() {
    let mut f = Fixture::new();
    f.policy.policy_data.gaia_id = Some("other-gaia-id".to_owned());
    assert_eq!(f.build_status(), Status::BadUser);
}

#[test]
fn error_error_message() {
    let mut f = Fixture::new();
    f.policy.policy.error_message = Some("error".to_owned());
    assert_eq!(f.build_status(), Status::ErrorCodePresent);
}

#[test]
fn error_error_code() {
    let mut f = Fixture::new();
    f.policy.policy.error_code = Some(42);
    assert_eq!(f.build_status(), Status::ErrorCodePresent);
}

#[test]
fn error_no_signature() {
    let mut f = Fixture::new();
    f.policy.unset_signing_keys();
    f.policy.policy.policy_data_signature = None;
    assert_eq!(f.build_status(), Status::BadSignature);
    // The C++ builds after the change, which clears the field. The change also
    // has to fail when it is made to the finished policy.
    let mut f = Fixture::new();
    f.policy.build();
    f.policy.policy.policy_data_signature = None;
    assert_ne!(f.status(), Status::Ok);
}

#[test]
fn error_invalid_signature() {
    let mut f = Fixture::new();
    f.policy.unset_signing_keys();
    f.policy.policy.policy_data_signature = Some(b"invalid".to_vec());
    assert_eq!(f.build_status(), Status::BadSignature);
    // The C++ builds after the change, which clears the field. The change also
    // has to fail when it is made to the finished policy.
    let mut f = Fixture::new();
    f.policy.build();
    f.policy.policy.policy_data_signature = Some(b"invalid".to_vec());
    assert_ne!(f.status(), Status::Ok);
}

#[test]
fn error_no_public_key() {
    let mut f = Fixture::new();
    f.policy.unset_signing_keys();
    f.policy.policy.new_public_key = None;
    assert_eq!(f.build_status(), Status::BadSignature);
    // The C++ builds after the change, which clears the field. The change also
    // has to fail when it is made to the finished policy.
    let mut f = Fixture::new();
    f.policy.build();
    f.policy.policy.new_public_key = None;
    assert_ne!(f.status(), Status::Ok);
}

#[test]
fn error_invalid_public_key() {
    let mut f = Fixture::new();
    f.policy.unset_signing_keys();
    f.policy.policy.new_public_key = Some(b"invalid".to_vec());
    assert_eq!(f.build_status(), Status::BadSignature);
    // The C++ builds after the change, which clears the field. The change also
    // has to fail when it is made to the finished policy.
    let mut f = Fixture::new();
    f.policy.build();
    f.policy.policy.new_public_key = Some(b"invalid".to_vec());
    assert_ne!(f.status(), Status::Ok);
}

#[test]
fn error_no_public_key_signature() {
    let mut f = Fixture::new();
    f.policy.unset_signing_keys();
    f.policy.policy.new_public_key_signature = None;
    assert_eq!(f.build_status(), Status::BadSignature);
    // The C++ builds after the change, which clears the field. The change also
    // has to fail when it is made to the finished policy.
    let mut f = Fixture::new();
    f.policy.build();
    f.policy.policy.new_public_key_signature = None;
    assert_ne!(f.status(), Status::Ok);
}

#[test]
fn error_invalid_public_key_signature() {
    let mut f = Fixture::new();
    f.policy.unset_signing_keys();
    f.policy.policy.new_public_key_signature = Some(b"invalid".to_vec());
    assert_eq!(f.build_status(), Status::BadSignature);
    // The C++ builds after the change, which clears the field. The change also
    // has to fail when it is made to the finished policy.
    let mut f = Fixture::new();
    f.policy.build();
    f.policy.policy.new_public_key_signature = Some(b"invalid".to_vec());
    assert_ne!(f.status(), Status::Ok);
}

#[test]
fn error_invalid_public_key_verification_signature() {
    let mut f = Fixture::new();
    f.policy.build();
    f.policy
        .policy
        .new_public_key_verification_signature_deprecated = Some(b"invalid".to_vec());
    f.policy.policy.new_public_key_verification_data_signature = Some(b"invalid".to_vec());
    assert_eq!(f.status(), Status::BadKeyVerificationSignature);
}

#[test]
fn good_new_signature_empty_deprecated_signature() {
    let mut f = Fixture::new();
    f.policy.build();
    f.policy
        .policy
        .new_public_key_verification_signature_deprecated = Some(Vec::new());
    assert_eq!(f.status(), Status::Ok);
}

#[test]
fn error_verification_data_key_mismatch() {
    let mut f = Fixture::new();
    f.policy.build();
    let mut other = PolicyBuilder::new();
    other.new_signing_key = Some(SIGNING_KEY);
    other.signing_key = None;
    other.build();
    assert_ne!(other.policy.new_public_key, f.policy.policy.new_public_key);
    let certified = &f.policy.policy;
    other.policy.new_public_key_verification_data =
        certified.new_public_key_verification_data.clone();
    other.policy.new_public_key_verification_data_signature =
        certified.new_public_key_verification_data_signature.clone();
    other
        .policy
        .new_public_key_verification_signature_deprecated = None;
    let mut v: CloudPolicyValidator<ExternalPolicyData> = CloudPolicyValidator::new(
        Box::new(other.policy),
        Arc::new(FakeRsa),
        Some(VERIFICATION_KEY.to_vec()),
    );
    v.validate_initial_key(FAKE_DOMAIN);
    v.run_validation();
    assert_eq!(v.status(), Status::BadKeyVerificationSignature);
}

#[test]
fn error_domain_mismatch_for_key_verification() {
    let mut f = Fixture::new();
    f.policy.build();
    f.policy.policy.new_public_key_verification_data = Some(b"invalid".to_vec());
    f.owning_domain = "invalid.com";
    assert_eq!(f.status(), Status::BadKeyVerificationSignature);
}

#[test]
fn error_domain_extracted_from_username_mismatch() {
    let mut f = Fixture::new();
    f.policy.policy_data.username = Some("wonky@invalid.com".to_owned());
    f.owning_domain = "";
    assert_eq!(f.build_status(), Status::BadKeyVerificationSignature);
}

#[test]
fn error_no_cached_key_signature() {
    let mut f = Fixture::new();
    f.policy.build();
    f.cached_key_signature = Vec::new();
    f.policy.policy.new_public_key_verification_data = Some(b"invalid".to_vec());
    assert_eq!(f.status(), Status::BadKeyVerificationSignature);
}

#[test]
fn error_invalid_cached_key_signature() {
    let mut f = Fixture::new();
    f.policy.build();
    f.cached_key_signature = deprecated_key_signature(NEW_SIGNING_KEY);
    f.policy.policy.new_public_key_verification_data = Some(b"invalid".to_vec());
    assert_eq!(f.status(), Status::BadKeyVerificationSignature);
}

#[test]
fn successful_no_domain_validation() {
    let mut f = Fixture::new();
    f.owning_domain = "";
    f.check_success();
}

#[test]
fn success_when_deprecated_key_signature_invalid() {
    let mut f = Fixture::new();
    f.policy.build();
    f.policy
        .policy
        .new_public_key_verification_signature_deprecated = Some(b"invalid".to_vec());
    assert_eq!(f.status(), Status::Ok);
}

#[test]
fn success_when_new_key_signature_invalid() {
    let mut f = Fixture::new();
    f.policy.build();
    f.policy.policy.new_public_key_verification_data_signature = Some(b"invalid".to_vec());
    assert_eq!(f.status(), Status::Ok);
}

#[test]
fn error_no_rotation_allowed() {
    let mut f = Fixture::new();
    f.allow_key_rotation = false;
    assert_eq!(f.build_status(), Status::BadSignature);
}

#[test]
fn no_rotation() {
    let mut f = Fixture::new();
    f.allow_key_rotation = false;
    f.policy.new_signing_key = None;
    assert_eq!(f.build_status(), Status::Ok);
}

#[test]
fn value_validation() {
    let mut f = Fixture::new();
    f.validate_values = true;
    f.policy.build();
    let mut v = f.create_validator();
    v.run_validation();
    let issues = v.get_validation_result().value_validation_issues;
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].policy_name, "fake-policy-name");
    assert_eq!(issues[0].severity, Severity::Error);
    assert_eq!(issues[0].message, "fake-message");
}

#[test]
fn blocklist_cached_key_validation_in_branded_build() {
    let mut f = Fixture::new();
    f.google_chrome_branding = true;
    for domain in POLICY_CACHE_BLOCKED_DOMAINS {
        f.owning_domain = domain;
        assert_eq!(f.build_status(), Status::BadKeyVerificationSignature);
    }
}
