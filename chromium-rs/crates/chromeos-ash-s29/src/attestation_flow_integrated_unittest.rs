// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `attestation_flow_integrated_unittest.cc`: the tests of
//! [`AttestationFlowIntegrated`] and of the factory's default flow.
//!
//! The fake daemon and the recording server proxy are those of
//! `attestation_flow_unittest`. The `ChromeOS.Attestation.GetCertificateStatus`
//! histogram is read from the [`Histograms`] in the environment.

use chromeos_ash_s2::attestation_constants::AttestationStatus;
use components_user_manager_s1::account_id::{empty_account_id, AccountId};

use crate::attestation_flow::messages::{
    AcaType, CertificateProfile, DeviceSetupCertificateRequestMetadata, GetCertificateRequest,
    KeyType,
};
use crate::attestation_flow::{AttestationFlow, CertProfileSpecificData};
use crate::attestation_flow_factory::AttestationFlowFactory;
use crate::attestation_flow_integrated::{AttestationFlowIntegrated, GET_CERTIFICATE_STATUS_NAME};
use crate::attestation_flow_unittest::Fixture;
use chromeos_ash_s2::attestation_constants::AttestationCertificateProfile as Profile;

const USERNAME: &str = "username@email.com";
const LABEL: &str = "label";
const ORIGIN: &str = "origin";

/// The request that the tests allowlist, as the C++ `AllowlistCertificateRequest`
/// builds it: the ACA type is set by the helper.
fn request(
    profile: CertificateProfile,
    username: Option<&str>,
    key_type: KeyType,
    aca_type: AcaType,
) -> GetCertificateRequest {
    GetCertificateRequest {
        aca_type,
        certificate_profile: profile,
        request_origin: ORIGIN.to_owned(),
        username: username.map(str::to_owned),
        key_type,
        key_label: LABEL.to_owned(),
        shall_trigger_enrollment: false,
        forced: false,
        device_setup_certificate_request_metadata: None,
    }
}

/// The user certificate request that most tests use.
fn user_request(aca_type: AcaType) -> GetCertificateRequest {
    request(
        CertificateProfile::EnterpriseUser,
        Some(USERNAME),
        KeyType::Rsa,
        aca_type,
    )
}

fn user_account() -> AccountId {
    AccountId::from_user_email(USERNAME)
}

/// The certificate statuses that the histogram has, in order.
fn histogram_samples(f: &Fixture) -> Vec<i64> {
    f.env.histograms.samples(GET_CERTIFICATE_STATUS_NAME)
}

/// Runs the three requests of the "unique sample" tests: two forced, and one that
/// reuses the existing certificate. Returns the three results.
fn three_requests(
    f: &Fixture,
    flow: &dyn AttestationFlow,
    profile: Profile,
    account: &AccountId,
    key_type: KeyType,
    profile_specific_data: Option<CertProfileSpecificData>,
) {
    for (force_new_key, callback) in [
        (true, f.callback()),
        (true, f.callback()),
        (false, f.callback()),
    ] {
        flow.get_certificate(
            profile,
            account,
            ORIGIN,
            force_new_key,
            key_type,
            LABEL,
            profile_specific_data.clone(),
            callback,
        );
    }
    f.run_until_result_count(3);
}

/// Checks the three results of [`three_requests`]: the first two are different
/// certificates, and the third one is the second certificate again.
fn assert_three_certificates(f: &Fixture) {
    let results = f.result_list();
    assert_eq!(results.len(), 3);
    for (status, _) in &results {
        assert_eq!(*status, AttestationStatus::Success);
    }
    let (c1, c2, c3) = (&results[0].1, &results[1].1, &results[2].1);
    assert!(!c1.is_empty());
    assert!(!c2.is_empty());
    assert_ne!(c1, c2);
    assert_eq!(c2, c3);
    assert_eq!(histogram_samples(f), vec![0, 0, 0]);
}

#[test]
fn get_certificate() {
    let f = Fixture::new();
    f.client.with_state(|s| s.is_prepared = true);
    f.client
        .allowlist_certificate_request(&user_request(AcaType::Default));
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    three_requests(
        &f,
        &flow,
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        KeyType::Rsa,
        None,
    );
    assert_three_certificates(&f);
}

#[test]
fn get_certificate_with_ecc() {
    let f = Fixture::new();
    f.client.allowlist_certificate_request(&request(
        CertificateProfile::EnterpriseUser,
        Some(USERNAME),
        KeyType::Ecc,
        AcaType::Default,
    ));
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    three_requests(
        &f,
        &flow,
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        KeyType::Ecc,
        None,
    );
    assert_three_certificates(&f);
}

// The same as `get_certificate`, with the flow made by the factory.
#[test]
fn get_certificate_created_by_factory() {
    let f = Fixture::new();
    f.client
        .allowlist_certificate_request(&user_request(AcaType::Default));
    let mut factory = AttestationFlowFactory::new(f.env.clone(), "");
    // The integrated flow does not use the server proxy. The proxy records any
    // call, so the test can check there is none.
    factory.initialize(Box::new(f.proxy(true)));
    let flow = factory.get_default();
    for (force_new_key, callback) in [
        (true, f.callback()),
        (true, f.callback()),
        (false, f.callback()),
    ] {
        flow.get_certificate(
            Profile::ProfileEnterpriseUserCertificate,
            &user_account(),
            ORIGIN,
            force_new_key,
            KeyType::Rsa,
            LABEL,
            None,
            callback,
        );
    }
    f.run_until_result_count(3);

    assert!(f.server_calls().is_empty());
    assert_three_certificates(&f);
}

#[test]
fn get_certificate_failed() {
    let f = Fixture::new();
    // Nothing is allowlisted, so the daemon fails the request.
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        ORIGIN,
        true,
        KeyType::Rsa,
        LABEL,
        None,
        f.callback(),
    );
    f.run_until_result();

    let results = f.result_list();
    assert_eq!(results.len(), 1);
    assert_ne!(results[0].0, AttestationStatus::Success);
    // The failure is recorded once, and not as a success.
    assert_eq!(f.env.histograms.count(GET_CERTIFICATE_STATUS_NAME, 0), 0);
    assert_eq!(f.env.histograms.total(GET_CERTIFICATE_STATUS_NAME), 1);
}

// `CAST_CERTIFICATE` is a proto value that has no `AttestationCertificateProfile`.
// The C++ casts it to the ash enum, and the default branch of
// `ProfileToAttestationProtoEnum` then fails the request. The Rust enum has no
// such value, and `to_proto_profile` covers every variant, so the case cannot
// be built and is not ported.

#[test]
fn get_certificate_attestation_not_prepared() {
    let f = Fixture::new();
    f.client
        .with_state(|s| s.preparation_sequence = std::collections::VecDeque::from([false, true]));
    f.client
        .allowlist_certificate_request(&user_request(AcaType::Default));
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    flow.set_retry_delay_for_testing(chromium_base::time::TimeDelta::from_millis(10));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        ORIGIN,
        true,
        KeyType::Rsa,
        LABEL,
        None,
        f.callback(),
    );
    f.run_until_result();

    let results = f.result_list();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, AttestationStatus::Success);
    assert!(!results[0].1.is_empty());
    assert_eq!(histogram_samples(&f), vec![0]);
}

#[test]
fn get_certificate_attestation_never_prepared() {
    let f = Fixture::new();
    f.client.with_state(|s| s.is_prepared = false);
    f.client
        .allowlist_certificate_request(&user_request(AcaType::Default));
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    flow.set_ready_timeout_for_testing(chromium_base::time::TimeDelta::from_millis(10));
    flow.set_retry_delay_for_testing(chromium_base::time::TimeDelta::from_millis(3));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        ORIGIN,
        true,
        KeyType::Rsa,
        LABEL,
        None,
        f.callback(),
    );
    f.run_until_result();

    let results = f.result_list();
    assert_eq!(results.len(), 1);
    assert_ne!(results[0].0, AttestationStatus::Success);
    assert!(histogram_samples(&f).is_empty());
}

#[test]
fn get_certificate_attestation_not_available() {
    let f = Fixture::new();
    f.client.with_state(|s| {
        s.is_prepared = false;
        s.features_reply.is_available = false;
    });
    f.client
        .allowlist_certificate_request(&user_request(AcaType::Default));
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    flow.set_ready_timeout_for_testing(chromium_base::time::TimeDelta::from_millis(10));
    flow.set_retry_delay_for_testing(chromium_base::time::TimeDelta::from_millis(3));
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        ORIGIN,
        true,
        KeyType::Rsa,
        LABEL,
        None,
        f.callback(),
    );
    f.run_until_result();

    assert_eq!(
        f.result_list(),
        vec![(AttestationStatus::NotAvailable, String::new())]
    );
    assert!(histogram_samples(&f).is_empty());
}

#[test]
fn get_certificate_attestation_test_aca() {
    let f = Fixture::new();
    f.client
        .allowlist_certificate_request(&user_request(AcaType::Test));
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Test);
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        ORIGIN,
        true,
        KeyType::Rsa,
        LABEL,
        None,
        f.callback(),
    );
    f.run_until_result();

    let results = f.result_list();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, AttestationStatus::Success);
    assert!(!results[0].1.is_empty());
    assert_eq!(histogram_samples(&f), vec![0]);
}

#[test]
fn get_certificate_aca_type_from_commandline() {
    let f = Fixture::new();
    f.client
        .allowlist_certificate_request(&user_request(AcaType::Test));
    // The `attestation-server` switch is set to "test".
    let flow = AttestationFlowIntegrated::new(f.env.clone(), "test");
    flow.get_certificate(
        Profile::ProfileEnterpriseUserCertificate,
        &user_account(),
        ORIGIN,
        true,
        KeyType::Rsa,
        LABEL,
        None,
        f.callback(),
    );
    f.run_until_result();

    let results = f.result_list();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, AttestationStatus::Success);
    assert!(!results[0].1.is_empty());
    assert_eq!(histogram_samples(&f), vec![0]);
}

#[test]
fn get_machine_certificate() {
    let f = Fixture::new();
    f.client.allowlist_certificate_request(&request(
        CertificateProfile::EnterpriseMachine,
        None,
        KeyType::Rsa,
        AcaType::Default,
    ));
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    flow.get_certificate(
        Profile::ProfileEnterpriseMachineCertificate,
        empty_account_id(),
        ORIGIN,
        true,
        KeyType::Rsa,
        LABEL,
        None,
        f.callback(),
    );
    f.run_until_result();

    let results = f.result_list();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, AttestationStatus::Success);
    assert!(!results[0].1.is_empty());
    assert_eq!(histogram_samples(&f), vec![0]);
}

// The same as `get_certificate`, but for `DEVICE_SETUP_CERTIFICATE`.
#[test]
fn get_device_setup_certificate() {
    let f = Fixture::new();
    let metadata = DeviceSetupCertificateRequestMetadata {
        id: b"random_id".to_vec(),
        content_binding: b"content_binding".to_vec(),
    };
    let mut allowed = request(
        CertificateProfile::DeviceSetup,
        None,
        KeyType::Rsa,
        AcaType::Default,
    );
    allowed.device_setup_certificate_request_metadata = Some(metadata.clone());
    f.client.allowlist_certificate_request(&allowed);
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    three_requests(
        &f,
        &flow,
        Profile::ProfileDeviceSetupCertificate,
        empty_account_id(),
        KeyType::Rsa,
        Some(CertProfileSpecificData::DeviceSetup(metadata)),
    );
    assert_three_certificates(&f);
}

// There used to be an incidence that a non-empty username was sent when
// requesting a device key certificate. The username is removed in the flow,
// although it is not valid input.
#[test]
fn get_machine_certificate_with_account_id() {
    let f = Fixture::new();
    f.client.allowlist_certificate_request(&request(
        CertificateProfile::EnterpriseMachine,
        None,
        KeyType::Rsa,
        AcaType::Default,
    ));
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    flow.get_certificate(
        Profile::ProfileEnterpriseMachineCertificate,
        &AccountId::from_user_email("username@gmail.com"),
        ORIGIN,
        true,
        KeyType::Rsa,
        LABEL,
        None,
        f.callback(),
    );
    f.run_until_result();

    let results = f.result_list();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, AttestationStatus::Success);
    assert!(!results[0].1.is_empty());
    assert_eq!(histogram_samples(&f), vec![0]);
}

// C++ `EXPECT_DCHECK_DEATH`: the DCHECK for the missing profile data ends the
// process in a debug build.
#[test]
#[should_panic(expected = "profile_specific_data must be provided")]
fn get_device_setup_certificate_with_incorrect_params() {
    let f = Fixture::new();
    // Nothing is set up for `profile_specific_data`.
    f.client.allowlist_certificate_request(&request(
        CertificateProfile::DeviceSetup,
        None,
        KeyType::Rsa,
        AcaType::Default,
    ));
    let flow = AttestationFlowIntegrated::with_aca_type(f.env.clone(), AcaType::Default);
    flow.get_certificate(
        Profile::ProfileDeviceSetupCertificate,
        empty_account_id(),
        ORIGIN,
        true,
        KeyType::Rsa,
        LABEL,
        None,
        Box::new(|_, _| {}),
    );
    f.run_until_idle();
}
