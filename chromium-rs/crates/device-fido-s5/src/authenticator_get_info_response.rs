// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/authenticator_get_info_response.h` and `.cc`: the response to
//! the `authenticatorGetInfo` command, and its CBOR encoding.

use std::collections::BTreeSet;

use components_cbor_s1::values::{ArrayValue, MapValue, Value};
use components_cbor_s1::writer::Writer;
use device_fido_s1::fido_constants::{
    PinUvAuthProtocol, AAGUID_LENGTH, CTAP2_1_VERSION, CTAP2_2_VERSION, CTAP2_VERSION, U2F_VERSION,
};
use device_fido_s1::fido_transport_protocol::{to_string, FidoTransportProtocolSet};
use device_fido_s1::fido_types::{Ctap2Version, ProtocolVersion};

use crate::authenticator_supported_options::{as_cbor, AuthenticatorSupportedOptions};

/// `ToArrayValue`: the items of `items` as a CBOR array.
fn to_array_value<I, T>(items: I) -> Value
where
    I: IntoIterator<Item = T>,
    T: Into<Value>,
{
    Value::Array(items.into_iter().map(Into::into).collect())
}

/// `device::AuthenticatorGetInfoResponse`.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthenticatorGetInfoResponse {
    pub versions: BTreeSet<ProtocolVersion>,
    pub ctap2_versions: BTreeSet<Ctap2Version>,
    pub aaguid: [u8; AAGUID_LENGTH],
    pub max_msg_size: Option<u32>,
    pub max_credential_count_in_list: Option<u32>,
    pub max_credential_id_length: Option<u32>,
    pub pin_protocols: Option<BTreeSet<PinUvAuthProtocol>>,
    pub extensions: Option<Vec<String>>,
    pub algorithms: Option<Vec<i32>>,
    pub max_serialized_large_blob_array: Option<u32>,
    pub remaining_discoverable_credentials: Option<u32>,
    pub force_pin_change: Option<bool>,
    pub min_pin_length: Option<u32>,
    pub transports: Option<FidoTransportProtocolSet>,
    pub options: AuthenticatorSupportedOptions,
}

impl AuthenticatorGetInfoResponse {
    /// `AuthenticatorGetInfoResponse(versions, ctap2_versions, aaguid)`. The
    /// CTAP2 protocol and the set of CTAP2 versions must agree: the C++ DCHECK
    /// is a `debug_assert!`.
    pub fn new(
        versions: BTreeSet<ProtocolVersion>,
        ctap2_versions: BTreeSet<Ctap2Version>,
        aaguid: [u8; AAGUID_LENGTH],
    ) -> Self {
        debug_assert_ne!(
            versions.contains(&ProtocolVersion::Ctap2),
            ctap2_versions.is_empty()
        );
        AuthenticatorGetInfoResponse {
            versions,
            ctap2_versions,
            aaguid,
            max_msg_size: None,
            max_credential_count_in_list: None,
            max_credential_id_length: None,
            pin_protocols: None,
            extensions: None,
            algorithms: None,
            max_serialized_large_blob_array: None,
            remaining_discoverable_credentials: None,
            force_pin_change: None,
            min_pin_length: None,
            transports: None,
            options: AuthenticatorSupportedOptions::default(),
        }
    }

    /// `AuthenticatorGetInfoResponse::EncodeToCBOR`.
    ///
    /// # Panics
    ///
    /// Panics if a protocol version is `Unknown` (`NOTREACHED` in C++). Panics
    /// if the device info map does not encode.
    pub fn encode_to_cbor(response: &AuthenticatorGetInfoResponse) -> Vec<u8> {
        let mut version_array: ArrayValue = Vec::new();
        for version in &response.versions {
            match version {
                ProtocolVersion::Ctap2 => {
                    for ctap2_version in &response.ctap2_versions {
                        match ctap2_version {
                            Ctap2Version::Ctap20 => version_array.push(Value::from(CTAP2_VERSION)),
                            Ctap2Version::Ctap21 => {
                                version_array.push(Value::from(CTAP2_1_VERSION));
                            }
                            Ctap2Version::Ctap22 => {
                                version_array.push(Value::from(CTAP2_2_VERSION));
                            }
                        }
                    }
                }
                ProtocolVersion::U2f => version_array.push(Value::from(U2F_VERSION)),
                ProtocolVersion::Unknown => panic!("NOTREACHED: unknown protocol version"),
            }
        }

        let mut device_info_map = MapValue::new();
        device_info_map.insert(Value::from(0x01), Value::Array(version_array));
        if let Some(extensions) = &response.extensions {
            device_info_map.insert(
                Value::from(0x02),
                to_array_value(extensions.iter().map(|extension| extension.as_str())),
            );
        }
        device_info_map.insert(Value::from(0x03), Value::from(response.aaguid.as_slice()));
        device_info_map.insert(Value::from(0x04), as_cbor(&response.options));
        if let Some(max_msg_size) = response.max_msg_size {
            device_info_map.insert(Value::from(0x05), Value::from(i64::from(max_msg_size)));
        }
        if let Some(pin_protocols) = &response.pin_protocols {
            let values: ArrayValue = pin_protocols
                .iter()
                .map(|p| Value::from(*p as i32))
                .collect();
            device_info_map.insert(Value::from(0x06), Value::Array(values));
        }
        if let Some(max_credential_count_in_list) = response.max_credential_count_in_list {
            device_info_map.insert(
                Value::from(0x07),
                Value::from(i64::from(max_credential_count_in_list)),
            );
        }
        if let Some(max_credential_id_length) = response.max_credential_id_length {
            device_info_map.insert(
                Value::from(0x08),
                Value::from(i64::from(max_credential_id_length)),
            );
        }
        if let Some(transports) = &response.transports {
            let values: ArrayValue = transports
                .iter()
                .map(|transport| Value::from(to_string(*transport)))
                .collect();
            device_info_map.insert(Value::from(0x09), Value::Array(values));
        }
        if let Some(remaining) = response.remaining_discoverable_credentials {
            device_info_map.insert(Value::from(0x14), Value::from(i64::from(remaining)));
        }
        if let Some(algorithms) = &response.algorithms {
            let algorithms_cbor: ArrayValue = algorithms
                .iter()
                .map(|algorithm| {
                    // Entries are PublicKeyCredentialParameters
                    // https://w3c.github.io/webauthn/#dictdef-publickeycredentialparameters
                    let mut entry = MapValue::new();
                    entry.insert(Value::from("type"), Value::from("public-key"));
                    entry.insert(Value::from("alg"), Value::from(*algorithm));
                    Value::Map(entry)
                })
                .collect();
            device_info_map.insert(Value::from(0x0a), Value::Array(algorithms_cbor));
        }
        if let Some(max_serialized_large_blob_array) = response.max_serialized_large_blob_array {
            device_info_map.insert(
                Value::from(0x0b),
                Value::from(i64::from(max_serialized_large_blob_array)),
            );
        }
        if let Some(force_pin_change) = response.force_pin_change {
            device_info_map.insert(Value::from(0x0c), Value::from(force_pin_change));
        }
        if let Some(min_pin_length) = response.min_pin_length {
            device_info_map.insert(Value::from(0x0d), Value::from(i64::from(min_pin_length)));
        }
        if let Some(max_cred_blob_length) = response.options.max_cred_blob_length {
            device_info_map.insert(
                Value::from(0x0f),
                Value::from(i64::from(max_cred_blob_length)),
            );
        }

        Writer::write(
            components_cbor_s1::values::ValueView::from(&Value::Map(device_info_map)),
            components_cbor_s1::writer::DEFAULT_MAX_NESTING_DEPTH,
        )
        .unwrap_or_else(|| panic!("the device info map does not encode"))
    }

    /// `SupportsAtLeast`: true if there is a CTAP2 version in `ctap2_versions`
    /// greater than or equal to `ctap2_version`.
    pub fn supports_at_least(&self, ctap2_version: Ctap2Version) -> bool {
        self.ctap2_versions
            .iter()
            .any(|version| *version >= ctap2_version)
    }
}
