// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/public/public_key_credential_params.h` and `.cc`: the
//! `pubKeyCredParams` of a credential creation request.

use components_cbor_s1::values::{ArrayValue, MapValue, Value};
use device_fido_s1::fido_constants::{
    credential_type_to_string, CoseAlgorithmIdentifier, CREDENTIAL_ALGORITHM_MAP_KEY,
    CREDENTIAL_TYPE_MAP_KEY, PUBLIC_KEY,
};
use device_fido_s1::fido_types::CredentialType;

/// `PublicKeyCredentialParams::CredentialInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CredentialInfo {
    pub credential_type: CredentialType,
    pub algorithm: i32,
}

impl Default for CredentialInfo {
    /// The defaults of `CredentialInfo`: a public key credential with ES256.
    fn default() -> Self {
        CredentialInfo {
            credential_type: CredentialType::PublicKey,
            algorithm: CoseAlgorithmIdentifier::Es256 as i32,
        }
    }
}

/// `device::PublicKeyCredentialParams`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKeyCredentialParams {
    public_key_credential_params: Vec<CredentialInfo>,
}

impl PublicKeyCredentialParams {
    /// `PublicKeyCredentialParams::CreateFromCBORValue`. Each element must be
    /// a map of exactly two entries: a `type` of `public-key` and an integer
    /// `alg` that fits in an `i32`.
    pub fn create_from_cbor_value(cbor_value: &Value) -> Option<PublicKeyCredentialParams> {
        let Value::Array(array) = cbor_value else {
            return None;
        };
        let mut credential_params = Vec::new();
        for credential in array {
            let Value::Map(credential_map) = credential else {
                return None;
            };
            if credential_map.len() != 2 {
                return None;
            }
            let credential_type = credential_map.get(&Value::from(CREDENTIAL_TYPE_MAP_KEY));
            let algorithm_type = credential_map.get(&Value::from(CREDENTIAL_ALGORITHM_MAP_KEY));
            let (Some(Value::String(credential_type)), Some(algorithm_type)) =
                (credential_type, algorithm_type)
            else {
                return None;
            };
            if credential_type != PUBLIC_KEY || !algorithm_type.is_integer() {
                return None;
            }
            let algorithm = i32::try_from(algorithm_type.get_integer()).ok()?;
            credential_params.push(CredentialInfo {
                credential_type: CredentialType::PublicKey,
                algorithm,
            });
        }
        Some(PublicKeyCredentialParams::new(credential_params))
    }

    /// `PublicKeyCredentialParams(std::vector<CredentialInfo>)`.
    pub fn new(credential_params: Vec<CredentialInfo>) -> Self {
        PublicKeyCredentialParams {
            public_key_credential_params: credential_params,
        }
    }

    /// `public_key_credential_params()`.
    pub fn public_key_credential_params(&self) -> &[CredentialInfo] {
        &self.public_key_credential_params
    }
}

/// `AsCBOR(const PublicKeyCredentialParams&)`.
pub fn as_cbor(params: &PublicKeyCredentialParams) -> Value {
    let credential_param_array: ArrayValue = params
        .public_key_credential_params()
        .iter()
        .map(|credential| {
            let mut cbor_credential_map = MapValue::new();
            cbor_credential_map.insert(
                Value::from(CREDENTIAL_TYPE_MAP_KEY),
                Value::from(credential_type_to_string(credential.credential_type)),
            );
            cbor_credential_map.insert(
                Value::from(CREDENTIAL_ALGORITHM_MAP_KEY),
                Value::from(credential.algorithm),
            );
            Value::Map(cbor_credential_map)
        })
        .collect();
    Value::Array(credential_param_array)
}
