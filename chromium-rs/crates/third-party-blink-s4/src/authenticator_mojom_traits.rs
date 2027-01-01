// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/mojom/authenticator_mojom_traits.h` and
//! `.cc`: the conversions between the WebAuthn types of `device/fido` and the
//! Blink mojom types of `webauthn/authenticator.mojom`.
//!
//! The C++ `EnumTraits` and `StructTraits` are written as functions. The
//! `ToMojom` direction builds the generated mojom value, and the `Read`
//! direction reads the generated value back and returns `None` where the C++
//! `Read` returns false. The generated Rust mojom types are already plain data
//! whose enum values were checked when they were decoded, so the enum
//! conversions from mojom are total. The byte encoding of the messages is not
//! part of this module; it belongs to `chromium-mojom`.

use std::collections::BTreeSet;

use chrome_installer_s1::device::fido::public::authenticator_selection_criteria::AuthenticatorSelectionCriteria;
use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator as mojom;
use device_fido_s1::fido_transport_protocol::{FidoTransportProtocol, FidoTransportProtocolSet};
use device_fido_s1::fido_types::{
    AttestationConveyancePreference, AuthenticatorAttachment, CredentialType, LargeBlobSupport,
    ResidentKeyRequirement, UserVerificationRequirement,
};
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
use device_fido_s5::public_key_credential_params::CredentialInfo;
use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;

/// `EnumTraits<AuthenticatorTransport, FidoTransportProtocol>::ToMojom`.
/// `kDeprecatedAoa` is sent as `HYBRID`.
pub fn transport_to_mojom(input: FidoTransportProtocol) -> mojom::AuthenticatorTransport {
    match input {
        FidoTransportProtocol::UsbHumanInterfaceDevice => mojom::AuthenticatorTransport::USB,
        FidoTransportProtocol::NearFieldCommunication => mojom::AuthenticatorTransport::NFC,
        FidoTransportProtocol::BluetoothLowEnergy => mojom::AuthenticatorTransport::BLE,
        FidoTransportProtocol::Hybrid => mojom::AuthenticatorTransport::HYBRID,
        FidoTransportProtocol::Internal => mojom::AuthenticatorTransport::INTERNAL,
        FidoTransportProtocol::SmartCard => mojom::AuthenticatorTransport::SMART_CARD,
        FidoTransportProtocol::DeprecatedAoa => mojom::AuthenticatorTransport::HYBRID,
    }
}

/// `EnumTraits<AuthenticatorTransport, FidoTransportProtocol>::FromMojom`.
pub fn transport_from_mojom(input: mojom::AuthenticatorTransport) -> FidoTransportProtocol {
    match input {
        mojom::AuthenticatorTransport::USB => FidoTransportProtocol::UsbHumanInterfaceDevice,
        mojom::AuthenticatorTransport::NFC => FidoTransportProtocol::NearFieldCommunication,
        mojom::AuthenticatorTransport::BLE => FidoTransportProtocol::BluetoothLowEnergy,
        mojom::AuthenticatorTransport::HYBRID => FidoTransportProtocol::Hybrid,
        mojom::AuthenticatorTransport::INTERNAL => FidoTransportProtocol::Internal,
        mojom::AuthenticatorTransport::SMART_CARD => FidoTransportProtocol::SmartCard,
    }
}

/// `EnumTraits<PublicKeyCredentialType, CredentialType>::ToMojom`.
pub fn credential_type_to_mojom(input: CredentialType) -> mojom::PublicKeyCredentialType {
    match input {
        CredentialType::PublicKey => mojom::PublicKeyCredentialType::PUBLIC_KEY,
    }
}

/// `EnumTraits<PublicKeyCredentialType, CredentialType>::FromMojom`.
pub fn credential_type_from_mojom(input: mojom::PublicKeyCredentialType) -> CredentialType {
    match input {
        mojom::PublicKeyCredentialType::PUBLIC_KEY => CredentialType::PublicKey,
    }
}

/// `EnumTraits<AuthenticatorAttachment, AuthenticatorAttachment>::ToMojom`.
pub fn authenticator_attachment_to_mojom(
    input: AuthenticatorAttachment,
) -> mojom::AuthenticatorAttachment {
    match input {
        AuthenticatorAttachment::Any => mojom::AuthenticatorAttachment::NO_PREFERENCE,
        AuthenticatorAttachment::Platform => mojom::AuthenticatorAttachment::PLATFORM,
        AuthenticatorAttachment::CrossPlatform => mojom::AuthenticatorAttachment::CROSS_PLATFORM,
    }
}

/// `EnumTraits<AuthenticatorAttachment, AuthenticatorAttachment>::FromMojom`.
pub fn authenticator_attachment_from_mojom(
    input: mojom::AuthenticatorAttachment,
) -> AuthenticatorAttachment {
    match input {
        mojom::AuthenticatorAttachment::NO_PREFERENCE => AuthenticatorAttachment::Any,
        mojom::AuthenticatorAttachment::PLATFORM => AuthenticatorAttachment::Platform,
        mojom::AuthenticatorAttachment::CROSS_PLATFORM => AuthenticatorAttachment::CrossPlatform,
    }
}

/// `EnumTraits<ResidentKeyRequirement, ResidentKeyRequirement>::ToMojom`.
pub fn resident_key_requirement_to_mojom(
    input: ResidentKeyRequirement,
) -> mojom::ResidentKeyRequirement {
    match input {
        ResidentKeyRequirement::Discouraged => mojom::ResidentKeyRequirement::DISCOURAGED,
        ResidentKeyRequirement::Preferred => mojom::ResidentKeyRequirement::PREFERRED,
        ResidentKeyRequirement::Required => mojom::ResidentKeyRequirement::REQUIRED,
    }
}

/// `EnumTraits<ResidentKeyRequirement, ResidentKeyRequirement>::FromMojom`.
pub fn resident_key_requirement_from_mojom(
    input: mojom::ResidentKeyRequirement,
) -> ResidentKeyRequirement {
    match input {
        mojom::ResidentKeyRequirement::DISCOURAGED => ResidentKeyRequirement::Discouraged,
        mojom::ResidentKeyRequirement::PREFERRED => ResidentKeyRequirement::Preferred,
        mojom::ResidentKeyRequirement::REQUIRED => ResidentKeyRequirement::Required,
    }
}

/// `EnumTraits<UserVerificationRequirement, UserVerificationRequirement>::ToMojom`.
pub fn user_verification_requirement_to_mojom(
    input: UserVerificationRequirement,
) -> mojom::UserVerificationRequirement {
    match input {
        UserVerificationRequirement::Required => mojom::UserVerificationRequirement::REQUIRED,
        UserVerificationRequirement::Preferred => mojom::UserVerificationRequirement::PREFERRED,
        UserVerificationRequirement::Discouraged => mojom::UserVerificationRequirement::DISCOURAGED,
    }
}

/// `EnumTraits<UserVerificationRequirement, UserVerificationRequirement>::FromMojom`.
pub fn user_verification_requirement_from_mojom(
    input: mojom::UserVerificationRequirement,
) -> UserVerificationRequirement {
    match input {
        mojom::UserVerificationRequirement::REQUIRED => UserVerificationRequirement::Required,
        mojom::UserVerificationRequirement::PREFERRED => UserVerificationRequirement::Preferred,
        mojom::UserVerificationRequirement::DISCOURAGED => UserVerificationRequirement::Discouraged,
    }
}

/// `EnumTraits<LargeBlobSupport, LargeBlobSupport>::ToMojom`.
pub fn large_blob_support_to_mojom(input: LargeBlobSupport) -> mojom::LargeBlobSupport {
    match input {
        LargeBlobSupport::NotRequested => mojom::LargeBlobSupport::NOT_REQUESTED,
        LargeBlobSupport::Required => mojom::LargeBlobSupport::REQUIRED,
        LargeBlobSupport::Preferred => mojom::LargeBlobSupport::PREFERRED,
    }
}

/// `EnumTraits<LargeBlobSupport, LargeBlobSupport>::FromMojom`.
pub fn large_blob_support_from_mojom(input: mojom::LargeBlobSupport) -> LargeBlobSupport {
    match input {
        mojom::LargeBlobSupport::NOT_REQUESTED => LargeBlobSupport::NotRequested,
        mojom::LargeBlobSupport::REQUIRED => LargeBlobSupport::Required,
        mojom::LargeBlobSupport::PREFERRED => LargeBlobSupport::Preferred,
    }
}

/// `EnumTraits<AttestationConveyancePreference, AttestationConveyancePreference>::ToMojom`.
/// Both enterprise values are sent as `ENTERPRISE`.
pub fn attestation_conveyance_preference_to_mojom(
    input: AttestationConveyancePreference,
) -> mojom::AttestationConveyancePreference {
    match input {
        AttestationConveyancePreference::None => mojom::AttestationConveyancePreference::NONE,
        AttestationConveyancePreference::Indirect => {
            mojom::AttestationConveyancePreference::INDIRECT
        }
        AttestationConveyancePreference::Direct => mojom::AttestationConveyancePreference::DIRECT,
        AttestationConveyancePreference::EnterpriseIfRpListedOnAuthenticator
        | AttestationConveyancePreference::EnterpriseApprovedByBrowser => {
            mojom::AttestationConveyancePreference::ENTERPRISE
        }
    }
}

/// `EnumTraits<AttestationConveyancePreference, AttestationConveyancePreference>::FromMojom`.
pub fn attestation_conveyance_preference_from_mojom(
    input: mojom::AttestationConveyancePreference,
) -> AttestationConveyancePreference {
    match input {
        mojom::AttestationConveyancePreference::NONE => AttestationConveyancePreference::None,
        mojom::AttestationConveyancePreference::INDIRECT => {
            AttestationConveyancePreference::Indirect
        }
        mojom::AttestationConveyancePreference::DIRECT => AttestationConveyancePreference::Direct,
        mojom::AttestationConveyancePreference::ENTERPRISE => {
            AttestationConveyancePreference::EnterpriseIfRpListedOnAuthenticator
        }
    }
}

/// `StructTraits<PublicKeyCredentialParametersDataView, CredentialInfo>`, the
/// `ToMojom` direction: `type` and `algorithm_identifier`.
pub fn credential_info_to_mojom(input: &CredentialInfo) -> mojom::PublicKeyCredentialParameters {
    mojom::PublicKeyCredentialParameters {
        r#type: credential_type_to_mojom(input.credential_type),
        algorithm_identifier: input.algorithm,
    }
}

/// `StructTraits<PublicKeyCredentialParametersDataView, CredentialInfo>::Read`.
/// The algorithm is read first, then the type, as in the C++.
pub fn credential_info_read(data: &mojom::PublicKeyCredentialParameters) -> Option<CredentialInfo> {
    Some(CredentialInfo {
        algorithm: data.algorithm_identifier,
        credential_type: credential_type_from_mojom(data.r#type),
    })
}

/// `StructTraits<PublicKeyCredentialDescriptorDataView, PublicKeyCredentialDescriptor>`,
/// the `ToMojom` direction. The transports are sent in the order of the set,
/// which is the order of the enum values.
pub fn public_key_credential_descriptor_to_mojom(
    input: &PublicKeyCredentialDescriptor,
) -> mojom::PublicKeyCredentialDescriptor {
    mojom::PublicKeyCredentialDescriptor {
        r#type: credential_type_to_mojom(input.credential_type),
        id: input.id.clone(),
        transports: input
            .transports
            .iter()
            .map(|&protocol| transport_to_mojom(protocol))
            .collect(),
    }
}

/// `StructTraits<PublicKeyCredentialDescriptorDataView, PublicKeyCredentialDescriptor>::Read`.
/// The transports are put into a set, so a repeated value is kept once.
pub fn public_key_credential_descriptor_read(
    data: &mojom::PublicKeyCredentialDescriptor,
) -> Option<PublicKeyCredentialDescriptor> {
    let credential_type = credential_type_from_mojom(data.r#type);
    let mut transports: FidoTransportProtocolSet = BTreeSet::new();
    for &transport in &data.transports {
        transports.insert(transport_from_mojom(transport));
    }
    Some(PublicKeyCredentialDescriptor::with_transports(
        credential_type,
        data.id.clone(),
        transports,
    ))
}

/// `StructTraits<AuthenticatorSelectionCriteriaDataView, AuthenticatorSelectionCriteria>`,
/// the `ToMojom` direction.
pub fn authenticator_selection_criteria_to_mojom(
    input: &AuthenticatorSelectionCriteria,
) -> mojom::AuthenticatorSelectionCriteria {
    mojom::AuthenticatorSelectionCriteria {
        authenticator_attachment: authenticator_attachment_to_mojom(input.authenticator_attachment),
        resident_key: resident_key_requirement_to_mojom(input.resident_key),
        user_verification: user_verification_requirement_to_mojom(
            input.user_verification_requirement,
        ),
    }
}

/// `StructTraits<AuthenticatorSelectionCriteriaDataView, AuthenticatorSelectionCriteria>::Read`.
pub fn authenticator_selection_criteria_read(
    data: &mojom::AuthenticatorSelectionCriteria,
) -> Option<AuthenticatorSelectionCriteria> {
    Some(AuthenticatorSelectionCriteria::new(
        authenticator_attachment_from_mojom(data.authenticator_attachment),
        resident_key_requirement_from_mojom(data.resident_key),
        user_verification_requirement_from_mojom(data.user_verification),
    ))
}

/// `StructTraits<PublicKeyCredentialRpEntityDataView, PublicKeyCredentialRpEntity>`,
/// the `ToMojom` direction. The mojom `name` is not optional: a missing name
/// cannot be sent, so `None` is returned. The C++ test says the same about a
/// `std::nullopt` name.
pub fn public_key_credential_rp_entity_to_mojom(
    input: &PublicKeyCredentialRpEntity,
) -> Option<mojom::PublicKeyCredentialRpEntity> {
    Some(mojom::PublicKeyCredentialRpEntity {
        id: input.id.clone(),
        name: input.name.clone()?,
    })
}

/// `StructTraits<PublicKeyCredentialRpEntityDataView, PublicKeyCredentialRpEntity>::Read`.
pub fn public_key_credential_rp_entity_read(
    data: &mojom::PublicKeyCredentialRpEntity,
) -> Option<PublicKeyCredentialRpEntity> {
    Some(PublicKeyCredentialRpEntity::with_name(
        data.id.clone(),
        Some(data.name.clone()),
    ))
}

/// `StructTraits<PublicKeyCredentialUserEntityDataView, PublicKeyCredentialUserEntity>`,
/// the `ToMojom` direction. As for the RP entity, a missing name or display
/// name cannot be sent, so `None` is returned.
pub fn public_key_credential_user_entity_to_mojom(
    input: &PublicKeyCredentialUserEntity,
) -> Option<mojom::PublicKeyCredentialUserEntity> {
    Some(mojom::PublicKeyCredentialUserEntity {
        id: input.id.clone(),
        name: input.name.clone()?,
        display_name: input.display_name.clone()?,
    })
}

/// `StructTraits<PublicKeyCredentialUserEntityDataView, PublicKeyCredentialUserEntity>::Read`.
pub fn public_key_credential_user_entity_read(
    data: &mojom::PublicKeyCredentialUserEntity,
) -> Option<PublicKeyCredentialUserEntity> {
    Some(PublicKeyCredentialUserEntity::with_names(
        data.id.clone(),
        Some(data.name.clone()),
        Some(data.display_name.clone()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use device_fido_s1::fido_constants::CoseAlgorithmIdentifier;

    const DESCRIPTOR_ID: &[u8] = b"desc";
    const RP_ID: &str = "google.com";
    const RP_NAME: &str = "Google";

    /// The C++ test serializes and deserializes through Mojo and checks that
    /// the copy equals the original. Here the value is converted to the mojom
    /// type and read back, which covers the same two traits.
    #[test]
    fn serialize_credential_params() {
        let success_cases = vec![CredentialInfo {
            credential_type: CredentialType::PublicKey,
            algorithm: CoseAlgorithmIdentifier::Es256 as i32,
        }];
        for original in success_cases {
            let wire = credential_info_to_mojom(&original);
            let copied = credential_info_read(&wire).expect("read");
            assert_eq!(original, copied);
        }
    }

    #[test]
    fn serialize_credential_descriptors() {
        let mut second =
            PublicKeyCredentialDescriptor::new(CredentialType::PublicKey, DESCRIPTOR_ID.to_vec());
        second.transports.insert(FidoTransportProtocol::Internal);
        let mut third =
            PublicKeyCredentialDescriptor::new(CredentialType::PublicKey, DESCRIPTOR_ID.to_vec());
        third.transports.insert(FidoTransportProtocol::Internal);
        third
            .transports
            .insert(FidoTransportProtocol::UsbHumanInterfaceDevice);
        third
            .transports
            .insert(FidoTransportProtocol::NearFieldCommunication);
        third.transports.insert(FidoTransportProtocol::Hybrid);
        third
            .transports
            .insert(FidoTransportProtocol::BluetoothLowEnergy);
        let success_cases = vec![
            PublicKeyCredentialDescriptor::new(CredentialType::PublicKey, DESCRIPTOR_ID.to_vec()),
            second,
            third,
        ];
        for original in success_cases {
            let wire = public_key_credential_descriptor_to_mojom(&original);
            let copied = public_key_credential_descriptor_read(&wire).expect("read");
            assert_eq!(original.credential_type, copied.credential_type);
            assert_eq!(original.id, copied.id);
            assert_eq!(original.transports, copied.transports);
        }
    }

    #[test]
    fn serialize_authenticator_selection_criteria() {
        let success_cases = vec![
            AuthenticatorSelectionCriteria::new(
                AuthenticatorAttachment::Any,
                ResidentKeyRequirement::Required,
                UserVerificationRequirement::Required,
            ),
            AuthenticatorSelectionCriteria::new(
                AuthenticatorAttachment::Platform,
                ResidentKeyRequirement::Preferred,
                UserVerificationRequirement::Preferred,
            ),
            AuthenticatorSelectionCriteria::new(
                AuthenticatorAttachment::Platform,
                ResidentKeyRequirement::Discouraged,
                UserVerificationRequirement::Preferred,
            ),
            AuthenticatorSelectionCriteria::new(
                AuthenticatorAttachment::CrossPlatform,
                ResidentKeyRequirement::Required,
                UserVerificationRequirement::Discouraged,
            ),
        ];
        for original in success_cases {
            let wire = authenticator_selection_criteria_to_mojom(&original);
            let copied = authenticator_selection_criteria_read(&wire).expect("read");
            assert_eq!(original, copied);
        }
    }

    #[test]
    fn serialize_public_key_credential_rp_entity() {
        let success_cases = vec![
            PublicKeyCredentialRpEntity::with_name(RP_ID.to_string(), Some(RP_NAME.to_string())),
            PublicKeyCredentialRpEntity::with_name(RP_ID.to_string(), Some(RP_NAME.to_string())),
        ];
        for original in success_cases {
            let wire = public_key_credential_rp_entity_to_mojom(&original).expect("name");
            let copied = public_key_credential_rp_entity_read(&wire).expect("read");
            assert_eq!(original, copied);
        }
    }

    #[test]
    fn serialize_public_key_credential_user_entity() {
        let success_cases = vec![
            PublicKeyCredentialUserEntity::with_names(
                DESCRIPTOR_ID.to_vec(),
                Some(RP_NAME.to_string()),
                Some(RP_NAME.to_string()),
            ),
            PublicKeyCredentialUserEntity::with_names(
                DESCRIPTOR_ID.to_vec(),
                Some(RP_NAME.to_string()),
                Some(RP_NAME.to_string()),
            ),
        ];
        for original in success_cases {
            let wire = public_key_credential_user_entity_to_mojom(&original).expect("names");
            let copied = public_key_credential_user_entity_read(&wire).expect("read");
            assert_eq!(original.id, copied.id);
            assert_eq!(original.name, copied.name);
            assert_eq!(original.display_name, copied.display_name);
        }
    }

    #[test]
    fn rp_entity_without_name_is_not_sent() {
        let entity = PublicKeyCredentialRpEntity::with_name(RP_ID.to_string(), None);
        assert!(public_key_credential_rp_entity_to_mojom(&entity).is_none());
    }

    #[test]
    fn transports_deprecated_aoa_is_sent_as_hybrid() {
        assert_eq!(
            transport_to_mojom(FidoTransportProtocol::DeprecatedAoa),
            mojom::AuthenticatorTransport::HYBRID
        );
        assert_eq!(
            transport_from_mojom(mojom::AuthenticatorTransport::SMART_CARD),
            FidoTransportProtocol::SmartCard
        );
    }

    #[test]
    fn attestation_enterprise_values_are_sent_as_enterprise() {
        assert_eq!(
            attestation_conveyance_preference_to_mojom(
                AttestationConveyancePreference::EnterpriseApprovedByBrowser
            ),
            mojom::AttestationConveyancePreference::ENTERPRISE
        );
        assert_eq!(
            attestation_conveyance_preference_from_mojom(
                mojom::AttestationConveyancePreference::ENTERPRISE
            ),
            AttestationConveyancePreference::EnterpriseIfRpListedOnAuthenticator
        );
    }

    #[test]
    fn large_blob_support_round_trips() {
        for value in [
            LargeBlobSupport::NotRequested,
            LargeBlobSupport::Required,
            LargeBlobSupport::Preferred,
        ] {
            assert_eq!(
                large_blob_support_from_mojom(large_blob_support_to_mojom(value)),
                value
            );
        }
    }
}
