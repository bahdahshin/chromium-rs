// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/u2f_command_constructor.{h,cc}`: converts CTAP2 requests into
//! U2F APDU commands.
//!
//! `crypto::hash::Sha256` is taken from the caller as a
//! [`Primitives`](crypto_s1::primitives::Primitives) argument, and the feature
//! flag as a [`FeatureList`] argument, as the other crates of this slice do.

use chromium_base::feature::FeatureList;
use components_affiliations_s1::apdu_command::{ApduCommand, APDU_MAX_RESPONSE_LENGTH};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use device_fido_s1::features::WEBAUTHN_U2F_FALLBACK_REQUIRES_PREFERRED_ES256;
use device_fido_s1::fido_constants::{
    ApplicationParameterType, CoseAlgorithmIdentifier, U2fApduInstruction, BOGUS_APP_PARAM,
    BOGUS_CHALLENGE, MAX_KEY_HANDLE_LENGTH, P1_INDIVIDUAL_ATTESTATION, P1_TUP_REQUIRED_CONSUMED,
    RP_ID_HASH_LENGTH, U2F_APPLICATION_PARAM_LENGTH, U2F_CHALLENGE_PARAM_LENGTH,
};
use device_fido_s1::fido_types::{
    AttestationConveyancePreference, CredentialType, UserVerificationRequirement,
};
use device_fido_s5::authenticator_get_info_response::AuthenticatorGetInfoResponse;
use device_fido_s6::ctap_get_assertion_request::CtapGetAssertionRequest;
use device_fido_s7::ctap_make_credential_request::CtapMakeCredentialRequest;

/// `IsEs256PreferredCommonAlgorithm` in the anonymous namespace: whether ES256
/// is the first algorithm in `request`'s pubKeyCredParams that is also in
/// `authenticator_algorithms`.
fn is_es256_preferred_common_algorithm<K>(
    request: &CtapMakeCredentialRequest<K>,
    authenticator_algorithms: &[i32],
) -> bool {
    for param in request
        .public_key_credential_params
        .public_key_credential_params()
    {
        if param.credential_type != CredentialType::PublicKey {
            continue;
        }
        if authenticator_algorithms.contains(&param.algorithm) {
            return param.algorithm == CoseAlgorithmIdentifier::Es256 as i32;
        }
    }
    // No common algorithm. MakeCredentialRequestHandler normally filters these
    // authenticators out already, so let CTAP2 report the error.
    false
}

/// `IsConvertibleToU2fRegisterCommand`.
pub fn is_convertible_to_u2f_register_command<K>(request: &CtapMakeCredentialRequest<K>) -> bool {
    if request.user_verification == UserVerificationRequirement::Required
        || request.resident_key_required
    {
        return false;
    }

    request
        .public_key_credential_params
        .public_key_credential_params()
        .iter()
        .any(|param| param.algorithm == CoseAlgorithmIdentifier::Es256 as i32)
}

/// `ShouldPreferCTAP2EvenIfItNeedsAPIN`. `features` is the
/// `base::FeatureList` of the caller.
pub fn should_prefer_ctap2_even_if_it_needs_apin<K>(
    features: &FeatureList,
    request: &CtapMakeCredentialRequest<K>,
    device_info: &AuthenticatorGetInfoResponse,
) -> bool {
    // U2F devices can only support `kEnterpriseApprovedByBrowser` so
    // `kEnterpriseIfRPListedOnAuthenticator` should go over CTAP2.
    if request.hmac_secret
        || request.attestation_preference
            == AttestationConveyancePreference::EnterpriseIfRpListedOnAuthenticator
    {
        return true;
    }
    features.is_enabled(&WEBAUTHN_U2F_FALLBACK_REQUIRES_PREFERRED_ES256)
        && device_info
            .algorithms
            .as_ref()
            .is_some_and(|algorithms| !is_es256_preferred_common_algorithm(request, algorithms))
}

/// `IsConvertibleToU2fSignCommand`.
pub fn is_convertible_to_u2f_sign_command(request: &CtapGetAssertionRequest) -> bool {
    request.user_verification != UserVerificationRequirement::Required
        && !request.allow_list.is_empty()
}

/// `ConvertToU2fRegisterCommand`. The application parameter is
/// `SHA-256(rp.id)`, computed with `primitives`.
pub fn convert_to_u2f_register_command<K>(
    primitives: &dyn Primitives,
    request: &CtapMakeCredentialRequest<K>,
) -> Option<Vec<u8>> {
    if !is_convertible_to_u2f_register_command(request) {
        return None;
    }

    if request
        .pin_auth
        .as_ref()
        .is_some_and(|pin_auth| pin_auth.is_empty())
    {
        // An empty pin_auth in CTAP2 indicates that the device should just wait
        // for a touch.
        return Some(construct_bogus_u2f_registration_command());
    }

    let is_individual_attestation = request.attestation_preference
        == AttestationConveyancePreference::EnterpriseApprovedByBrowser;
    Some(construct_u2f_register_command(
        &sha256(primitives, request.rp.id.as_bytes()),
        &request.client_data_hash,
        is_individual_attestation,
    ))
}

/// `ConvertToU2fSignCommandWithBogusChallenge`.
pub fn convert_to_u2f_sign_command_with_bogus_challenge<K>(
    primitives: &dyn Primitives,
    request: &CtapMakeCredentialRequest<K>,
    key_handle: &[u8],
) -> Option<Vec<u8>> {
    construct_u2f_sign_command(
        &sha256(primitives, request.rp.id.as_bytes()),
        &BOGUS_CHALLENGE,
        key_handle,
    )
}

/// `ConvertToU2fSignCommand`. The application parameter is `SHA-256(rp_id)`
/// for the primary type, and the alternative application parameter of the
/// request, or all zeros, for the other type.
pub fn convert_to_u2f_sign_command(
    primitives: &dyn Primitives,
    request: &CtapGetAssertionRequest,
    application_parameter_type: ApplicationParameterType,
    key_handle: &[u8],
) -> Option<Vec<u8>> {
    if !is_convertible_to_u2f_sign_command(request) {
        return None;
    }

    let application_parameter = match application_parameter_type {
        ApplicationParameterType::Primary => sha256(primitives, request.rp_id.as_bytes()),
        ApplicationParameterType::Alternative => request
            .alternative_application_parameter
            .unwrap_or([0u8; RP_ID_HASH_LENGTH]),
    };

    construct_u2f_sign_command(
        &application_parameter,
        &request.client_data_hash,
        key_handle,
    )
}

/// `ConstructU2fRegisterCommand`: the APDU encoded U2F register command.
pub fn construct_u2f_register_command(
    application_parameter: &[u8; U2F_APPLICATION_PARAM_LENGTH],
    challenge_parameter: &[u8; U2F_CHALLENGE_PARAM_LENGTH],
    is_individual_attestation: bool,
) -> Vec<u8> {
    let mut data = Vec::with_capacity(U2F_CHALLENGE_PARAM_LENGTH + U2F_APPLICATION_PARAM_LENGTH);
    data.extend_from_slice(challenge_parameter);
    data.extend_from_slice(application_parameter);

    let mut command = ApduCommand::default();
    command.set_ins(U2fApduInstruction::Register as u8);
    command.set_p1(
        P1_TUP_REQUIRED_CONSUMED
            | if is_individual_attestation {
                P1_INDIVIDUAL_ATTESTATION
            } else {
                0
            },
    );
    command.set_data(data);
    command.set_response_length(APDU_MAX_RESPONSE_LENGTH);
    command.get_encoded_command()
}

/// `ConstructU2fSignCommand`. `None` when the key handle is longer than
/// `MAX_KEY_HANDLE_LENGTH`.
pub fn construct_u2f_sign_command(
    application_parameter: &[u8; U2F_APPLICATION_PARAM_LENGTH],
    challenge_parameter: &[u8; U2F_CHALLENGE_PARAM_LENGTH],
    key_handle: &[u8],
) -> Option<Vec<u8>> {
    if key_handle.len() > MAX_KEY_HANDLE_LENGTH {
        return None;
    }

    let mut data = Vec::with_capacity(
        U2F_CHALLENGE_PARAM_LENGTH + U2F_APPLICATION_PARAM_LENGTH + 1 + key_handle.len(),
    );
    data.extend_from_slice(challenge_parameter);
    data.extend_from_slice(application_parameter);
    // `key_handle.len()` is at most MAX_KEY_HANDLE_LENGTH, which fits in a byte.
    data.push(u8::try_from(key_handle.len()).ok()?);
    data.extend_from_slice(key_handle);

    let mut command = ApduCommand::default();
    command.set_ins(U2fApduInstruction::Sign as u8);
    command.set_p1(P1_TUP_REQUIRED_CONSUMED);
    command.set_data(data);
    command.set_response_length(APDU_MAX_RESPONSE_LENGTH);
    Some(command.get_encoded_command())
}

/// `ConstructBogusU2fRegistrationCommand`: a register command with the bogus
/// application parameter and challenge, used to wait for a touch.
pub fn construct_bogus_u2f_registration_command() -> Vec<u8> {
    construct_u2f_register_command(&BOGUS_APP_PARAM, &BOGUS_CHALLENGE, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;
    use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
    use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
    use device_fido_s5::public_key_credential_params::{CredentialInfo, PublicKeyCredentialParams};
    use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;

    // The test data of `device/fido/fido_test_data.h`, copied from the C++ header.
    const CHALLENGE_PARAMETER: &[u8] = &[
        0x8d, 0xd8, 0x74, 0x4d, 0x79, 0x03, 0xb0, 0xa3, 0x53, 0x8a, 0x49, 0xea, 0xfa, 0xae, 0xc8,
        0x33, 0xac, 0xbf, 0xd2, 0x85, 0xa5, 0xdf, 0x44, 0x03, 0xa2, 0x0e, 0x4e, 0x13, 0xe3, 0xd5,
        0x3e, 0x50,
    ];

    const APPLICATION_PARAMETER: &[u8] = &[
        0x11, 0x94, 0x22, 0x8d, 0xa8, 0xfd, 0xbd, 0xee, 0xfd, 0x26, 0x1b, 0xd7, 0xb6, 0x59, 0x5c,
        0xfd, 0x70, 0xa5, 0x0d, 0x70, 0xc6, 0x40, 0x7b, 0xcf, 0x01, 0x3d, 0xe9, 0x6d, 0x4e, 0xfb,
        0x17, 0xde,
    ];

    const USER_ID: &[u8] = &[0x10, 0x98, 0x23, 0x72, 0x35, 0x40, 0x98, 0x72];

    const U2F_SIGN_KEY_HANDLE: &[u8] = &[
        0x3e, 0xbd, 0x89, 0xbf, 0x77, 0xec, 0x50, 0x97, 0x55, 0xee, 0x9c, 0x26, 0x35, 0xef, 0xaa,
        0xac, 0x7b, 0x2b, 0x9c, 0x5c, 0xef, 0x17, 0x36, 0xc3, 0x71, 0x7d, 0xa4, 0x85, 0x34, 0xc8,
        0xc6, 0xb6, 0x54, 0xd7, 0xff, 0x94, 0x5f, 0x50, 0xb5, 0xcc, 0x4e, 0x78, 0x05, 0x5b, 0xdd,
        0x39, 0x6b, 0x64, 0xf7, 0x8d, 0xa2, 0xc5, 0xf9, 0x62, 0x00, 0xcc, 0xd4, 0x15, 0xcd, 0x08,
        0xfe, 0x42, 0x00, 0x38,
    ];

    const U2F_REGISTER_COMMAND_APDU: &[u8] = &[
        0x00, 0x01, 0x03, 0x00, 0x00, 0x00, 0x40, 0x8d, 0xd8, 0x74, 0x4d, 0x79, 0x03, 0xb0, 0xa3,
        0x53, 0x8a, 0x49, 0xea, 0xfa, 0xae, 0xc8, 0x33, 0xac, 0xbf, 0xd2, 0x85, 0xa5, 0xdf, 0x44,
        0x03, 0xa2, 0x0e, 0x4e, 0x13, 0xe3, 0xd5, 0x3e, 0x50, 0x11, 0x94, 0x22, 0x8d, 0xa8, 0xfd,
        0xbd, 0xee, 0xfd, 0x26, 0x1b, 0xd7, 0xb6, 0x59, 0x5c, 0xfd, 0x70, 0xa5, 0x0d, 0x70, 0xc6,
        0x40, 0x7b, 0xcf, 0x01, 0x3d, 0xe9, 0x6d, 0x4e, 0xfb, 0x17, 0xde, 0x00, 0x00,
    ];

    const U2F_REGISTER_COMMAND_APDU_WITH_INDIVIDUAL_ATTESTATION: &[u8] = &[
        0x00, 0x01, 0x83, 0x00, 0x00, 0x00, 0x40, 0x8d, 0xd8, 0x74, 0x4d, 0x79, 0x03, 0xb0, 0xa3,
        0x53, 0x8a, 0x49, 0xea, 0xfa, 0xae, 0xc8, 0x33, 0xac, 0xbf, 0xd2, 0x85, 0xa5, 0xdf, 0x44,
        0x03, 0xa2, 0x0e, 0x4e, 0x13, 0xe3, 0xd5, 0x3e, 0x50, 0x11, 0x94, 0x22, 0x8d, 0xa8, 0xfd,
        0xbd, 0xee, 0xfd, 0x26, 0x1b, 0xd7, 0xb6, 0x59, 0x5c, 0xfd, 0x70, 0xa5, 0x0d, 0x70, 0xc6,
        0x40, 0x7b, 0xcf, 0x01, 0x3d, 0xe9, 0x6d, 0x4e, 0xfb, 0x17, 0xde, 0x00, 0x00,
    ];

    const U2F_SIGN_COMMAND_APDU: &[u8] = &[
        0x00, 0x02, 0x03, 0x00, 0x00, 0x00, 0x81, 0x8d, 0xd8, 0x74, 0x4d, 0x79, 0x03, 0xb0, 0xa3,
        0x53, 0x8a, 0x49, 0xea, 0xfa, 0xae, 0xc8, 0x33, 0xac, 0xbf, 0xd2, 0x85, 0xa5, 0xdf, 0x44,
        0x03, 0xa2, 0x0e, 0x4e, 0x13, 0xe3, 0xd5, 0x3e, 0x50, 0x11, 0x94, 0x22, 0x8d, 0xa8, 0xfd,
        0xbd, 0xee, 0xfd, 0x26, 0x1b, 0xd7, 0xb6, 0x59, 0x5c, 0xfd, 0x70, 0xa5, 0x0d, 0x70, 0xc6,
        0x40, 0x7b, 0xcf, 0x01, 0x3d, 0xe9, 0x6d, 0x4e, 0xfb, 0x17, 0xde, 0x40, 0x3e, 0xbd, 0x89,
        0xbf, 0x77, 0xec, 0x50, 0x97, 0x55, 0xee, 0x9c, 0x26, 0x35, 0xef, 0xaa, 0xac, 0x7b, 0x2b,
        0x9c, 0x5c, 0xef, 0x17, 0x36, 0xc3, 0x71, 0x7d, 0xa4, 0x85, 0x34, 0xc8, 0xc6, 0xb6, 0x54,
        0xd7, 0xff, 0x94, 0x5f, 0x50, 0xb5, 0xcc, 0x4e, 0x78, 0x05, 0x5b, 0xdd, 0x39, 0x6b, 0x64,
        0xf7, 0x8d, 0xa2, 0xc5, 0xf9, 0x62, 0x00, 0xcc, 0xd4, 0x15, 0xcd, 0x08, 0xfe, 0x42, 0x00,
        0x38, 0x00, 0x00,
    ];

    const CLIENT_DATA_JSON: &str = r#"{"challenge":"foobar","new_keys_may_be_added_here":"do not compare clientDataJSON against a template. See https://goo.gl/yabPex","origin":"https://google.com","type":"webauthn.create"}"#;

    fn construct_make_credential_request() -> CtapMakeCredentialRequest<()> {
        let mut rp = PublicKeyCredentialRpEntity::new("acme.com".to_owned());
        rp.name = Some("acme.com".to_owned());

        let mut user = PublicKeyCredentialUserEntity::new(USER_ID.to_vec());
        user.name = Some("johnpsmith@example.com".to_owned());
        user.display_name = Some("John P. Smith".to_owned());

        CtapMakeCredentialRequest::new(
            &ReferencePrimitives,
            CLIENT_DATA_JSON.to_owned(),
            rp,
            user,
            PublicKeyCredentialParams::new(vec![CredentialInfo::default(); 1]),
        )
    }

    fn construct_get_assertion_request() -> CtapGetAssertionRequest {
        CtapGetAssertionRequest::new(
            &ReferencePrimitives,
            "acme.com".to_owned(),
            CLIENT_DATA_JSON.to_owned(),
        )
    }

    fn allow_list_with_sign_key_handle() -> Vec<PublicKeyCredentialDescriptor> {
        vec![PublicKeyCredentialDescriptor::new(
            CredentialType::PublicKey,
            U2F_SIGN_KEY_HANDLE.to_vec(),
        )]
    }

    #[test]
    fn test_create_u2f_register_command() {
        let register_command_without_individual_attestation = construct_u2f_register_command(
            &APPLICATION_PARAMETER.try_into().unwrap(),
            &CHALLENGE_PARAMETER.try_into().unwrap(),
            false,
        );
        assert_eq!(
            register_command_without_individual_attestation,
            U2F_REGISTER_COMMAND_APDU
        );

        let register_command_with_individual_attestation = construct_u2f_register_command(
            &APPLICATION_PARAMETER.try_into().unwrap(),
            &CHALLENGE_PARAMETER.try_into().unwrap(),
            true,
        );
        assert_eq!(
            register_command_with_individual_attestation,
            U2F_REGISTER_COMMAND_APDU_WITH_INDIVIDUAL_ATTESTATION
        );
    }

    #[test]
    fn test_convert_ctap_make_credential_to_u2f_register() {
        let make_credential_param = construct_make_credential_request();

        assert!(is_convertible_to_u2f_register_command(
            &make_credential_param
        ));

        let u2f_register_command =
            convert_to_u2f_register_command(&ReferencePrimitives, &make_credential_param);
        assert_eq!(
            u2f_register_command.as_deref(),
            Some(U2F_REGISTER_COMMAND_APDU)
        );
    }

    #[test]
    fn test_u2f_register_credential_algorithm_requirement() {
        let mut rp = PublicKeyCredentialRpEntity::new("acme.com".to_owned());
        rp.name = Some("acme.com".to_owned());

        let mut user = PublicKeyCredentialUserEntity::new(USER_ID.to_vec());
        user.name = Some("johnpsmith@example.com".to_owned());
        user.display_name = Some("John P. Smith".to_owned());

        let make_credential_param: CtapMakeCredentialRequest<()> = CtapMakeCredentialRequest::new(
            &ReferencePrimitives,
            CLIENT_DATA_JSON.to_owned(),
            rp,
            user,
            PublicKeyCredentialParams::new(vec![CredentialInfo {
                credential_type: CredentialType::PublicKey,
                algorithm: -257,
            }]),
        );

        assert!(!is_convertible_to_u2f_register_command(
            &make_credential_param
        ));
    }

    #[test]
    fn test_u2f_register_user_verification_requirement() {
        let mut make_credential_param = construct_make_credential_request();
        make_credential_param.user_verification = UserVerificationRequirement::Required;

        assert!(!is_convertible_to_u2f_register_command(
            &make_credential_param
        ));
    }

    #[test]
    fn test_u2f_register_resident_key_requirement() {
        let mut make_credential_param = construct_make_credential_request();
        make_credential_param.resident_key_required = true;

        assert!(!is_convertible_to_u2f_register_command(
            &make_credential_param
        ));
    }

    #[test]
    fn test_create_sign_apdu_command() {
        let encoded_sign = construct_u2f_sign_command(
            &APPLICATION_PARAMETER.try_into().unwrap(),
            &CHALLENGE_PARAMETER.try_into().unwrap(),
            U2F_SIGN_KEY_HANDLE,
        );
        assert_eq!(encoded_sign.as_deref(), Some(U2F_SIGN_COMMAND_APDU));
    }

    #[test]
    fn test_convert_ctap_get_assertion_to_u2f_sign_request() {
        let mut get_assertion_req = construct_get_assertion_request();
        get_assertion_req.allow_list = allow_list_with_sign_key_handle();

        let u2f_sign_command = convert_to_u2f_sign_command(
            &ReferencePrimitives,
            &get_assertion_req,
            ApplicationParameterType::Primary,
            U2F_SIGN_KEY_HANDLE,
        );

        assert!(is_convertible_to_u2f_sign_command(&get_assertion_req));
        assert_eq!(u2f_sign_command.as_deref(), Some(U2F_SIGN_COMMAND_APDU));
    }

    #[test]
    fn test_u2f_sign_allow_list_requirement() {
        let get_assertion_req = construct_get_assertion_request();
        assert!(!is_convertible_to_u2f_sign_command(&get_assertion_req));
    }

    #[test]
    fn test_u2f_sign_user_verification_requirement() {
        let mut get_assertion_req = construct_get_assertion_request();
        get_assertion_req.allow_list = allow_list_with_sign_key_handle();
        get_assertion_req.user_verification = UserVerificationRequirement::Required;

        assert!(!is_convertible_to_u2f_sign_command(&get_assertion_req));
    }

    #[test]
    fn test_create_sign_with_incorrect_key_handle() {
        // Same as the C++ `{0x01}` and `{0x02}` initializers: the first byte
        // is set and the rest is zero.
        let mut application_parameter = [0u8; U2F_APPLICATION_PARAM_LENGTH];
        application_parameter[0] = 0x01;
        let mut challenge_parameter = [0u8; U2F_CHALLENGE_PARAM_LENGTH];
        challenge_parameter[0] = 0x02;
        let mut key_handle = vec![0xffu8; MAX_KEY_HANDLE_LENGTH];

        let valid_sign_command =
            construct_u2f_sign_command(&application_parameter, &challenge_parameter, &key_handle);
        assert!(valid_sign_command.is_some());

        key_handle.push(0xff);
        let invalid_sign_command =
            construct_u2f_sign_command(&application_parameter, &challenge_parameter, &key_handle);
        assert!(invalid_sign_command.is_none());
    }
}
