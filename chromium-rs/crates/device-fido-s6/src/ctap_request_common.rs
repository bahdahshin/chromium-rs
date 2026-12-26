// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/ctap_request_common.h` and `device/fido/ctap_request_common.cc`:
//! the inputs of the hmac-secret and hmac-secret-mc extensions.

use components_cbor_s1::values::{MapValue, Value};
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{PinUvAuthProtocol, P256_X962_LENGTH};
use device_fido_s3::pin::{encode_cose_public_key, KeyAgreementResponse};

use crate::device_response_converter::to_pin_uv_auth_protocol;

/// `HMACSecret`: the inputs to the hmac-secret extension of a
/// authenticatorGetAssertion request, or the hmac-secret-mc extension of a
/// authenticatorMakeCredential request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HmacSecret {
    /// The ephemeral public key of the platform, as an uncompressed X9.62
    /// point.
    pub public_key_x962: [u8; P256_X962_LENGTH],
    /// The encrypted salts.
    pub encrypted_salts: Vec<u8>,
    /// The authentication code of the salts.
    pub salts_auth: Vec<u8>,
    /// Ignored when serialising. The PIN protocol of the request is used.
    pub pin_protocol: Option<PinUvAuthProtocol>,
}

impl HmacSecret {
    /// `HMACSecret::HMACSecret`. The byte slices are copied.
    pub fn new(
        public_key_x962: [u8; P256_X962_LENGTH],
        encrypted_salts: &[u8],
        salts_auth: &[u8],
        pin_protocol: Option<PinUvAuthProtocol>,
    ) -> Self {
        Self {
            public_key_x962,
            encrypted_salts: encrypted_salts.to_vec(),
            salts_auth: salts_auth.to_vec(),
            pin_protocol,
        }
    }

    /// `HMACSecret::Parse`. Decodes the following CTAP extensions:
    /// - the hmac-secret extension in a CTAP2 authenticatorGetAssertion request.
    /// - the hmac-secret-mc extension in a CTAP2 authenticatorMakeCredential
    ///   request.
    ///
    /// The COSE key at 1 is parsed with `lib`. Returns `None` if any field is
    /// missing or has the wrong type, or if the PIN protocol is not 1 or 2.
    pub fn parse<L: KeyLibrary>(lib: &L, hmac_extension: &MapValue) -> Option<Self> {
        let key_value = hmac_extension.get(&Value::Integer(1))?;
        if !key_value.is_map() {
            return None;
        }
        let key = KeyAgreementResponse::<L::Key>::parse_from_cose(lib, key_value.get_map())?;

        let salts_value = hmac_extension.get(&Value::Integer(2))?;
        if !salts_value.is_bytestring() {
            return None;
        }
        let encrypted_salts = salts_value.get_bytestring();

        let salts_auth_value = hmac_extension.get(&Value::Integer(3))?;
        if !salts_auth_value.is_bytestring() {
            return None;
        }
        let salts_auth = salts_auth_value.get_bytestring();

        let pin_protocol = match hmac_extension.get(&Value::Integer(4)) {
            None => None,
            Some(value) => {
                if !value.is_unsigned() || value.get_unsigned() > i64::from(u8::MAX) {
                    return None;
                }
                Some(to_pin_uv_auth_protocol(value.get_unsigned())?)
            }
        };

        Some(Self::new(
            key.x962(lib),
            encrypted_salts,
            salts_auth,
            pin_protocol,
        ))
    }

    /// `HMACSecret::AsCBORMapValue`. The PIN protocol of the request is
    /// written as key 4 only if it is 2 or higher. The protocol of this value
    /// is not used.
    pub fn as_cbor_map_value(&self, request_pin_protocol: Option<PinUvAuthProtocol>) -> MapValue {
        let mut hmac_extension = MapValue::new();
        hmac_extension.insert(
            Value::Integer(1),
            Value::Map(encode_cose_public_key(&self.public_key_x962)),
        );
        hmac_extension.insert(
            Value::Integer(2),
            Value::ByteString(self.encrypted_salts.clone()),
        );
        hmac_extension.insert(
            Value::Integer(3),
            Value::ByteString(self.salts_auth.clone()),
        );
        // If the request is using a PIN protocol other than v1, it must be
        // specified here too. See the CTAP 2.2 hmac-secret extension.
        if let Some(protocol) = request_pin_protocol {
            if (protocol as u8) >= 2 {
                hmac_extension.insert(Value::Integer(4), Value::Integer(i64::from(protocol as u8)));
            }
        }
        hmac_extension
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_protocol_is_written_only_from_version_two() {
        let secret = HmacSecret::new([0x04; P256_X962_LENGTH], &[1, 2], &[3], None);
        let v1 = secret.as_cbor_map_value(Some(PinUvAuthProtocol::V1));
        assert_eq!(v1.get(&Value::Integer(4)), None);
        assert_eq!(
            v1.get(&Value::Integer(2)),
            Some(&Value::ByteString(vec![1, 2]))
        );
        assert_eq!(
            v1.get(&Value::Integer(3)),
            Some(&Value::ByteString(vec![3]))
        );
        assert!(v1.get(&Value::Integer(1)).is_some_and(Value::is_map));

        let v2 = secret.as_cbor_map_value(Some(PinUvAuthProtocol::V2));
        assert_eq!(v2.get(&Value::Integer(4)), Some(&Value::Integer(2)));
        assert_eq!(v2.len(), 4);
    }
}
