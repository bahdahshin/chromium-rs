// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/public/public_key_credential_descriptor.h` and `.cc`: a
//! credential descriptor, used in the exclude list of a make request and the
//! allow list of an assertion request.

use components_cbor_s1::values::{MapValue, Value};
use device_fido_s1::fido_constants::{credential_type_to_string, PUBLIC_KEY};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocolSet;
use device_fido_s1::fido_types::CredentialType;

/// The CBOR key of the credential ID.
const CREDENTIAL_ID_KEY: &str = "id";
/// The CBOR key of the credential type.
const CREDENTIAL_TYPE_KEY: &str = "type";

/// A credential type and credential ID, as in the CTAP spec.
///
/// `had_other_keys` records whether, when the descriptor was parsed from CBOR,
/// the map had keys other than `id` and `type`. It is only used to test that
/// crbug.com/1270757 does not come back.
#[derive(Clone, Debug)]
pub struct PublicKeyCredentialDescriptor {
    pub credential_type: CredentialType,
    pub id: Vec<u8>,
    pub transports: FidoTransportProtocolSet,
    pub had_other_keys: bool,
}

impl Default for PublicKeyCredentialDescriptor {
    /// `PublicKeyCredentialDescriptor()`. The default descriptor has the
    /// credential type `PublicKey`, the only credential type.
    fn default() -> Self {
        Self {
            credential_type: CredentialType::PublicKey,
            id: Vec::new(),
            transports: FidoTransportProtocolSet::new(),
            had_other_keys: false,
        }
    }
}

impl PartialEq for PublicKeyCredentialDescriptor {
    /// `PublicKeyCredentialDescriptor::operator==`. Compares the type, the ID and
    /// the transports, not `had_other_keys`.
    fn eq(&self, other: &Self) -> bool {
        self.credential_type == other.credential_type
            && self.id == other.id
            && self.transports == other.transports
    }
}

impl Eq for PublicKeyCredentialDescriptor {}

impl PublicKeyCredentialDescriptor {
    /// `PublicKeyCredentialDescriptor::PublicKeyCredentialDescriptor`, with no
    /// transports.
    pub fn new(credential_type: CredentialType, id: Vec<u8>) -> Self {
        Self::with_transports(credential_type, id, FidoTransportProtocolSet::new())
    }

    /// `PublicKeyCredentialDescriptor::PublicKeyCredentialDescriptor`, with the
    /// transports.
    pub fn with_transports(
        credential_type: CredentialType,
        id: Vec<u8>,
        transports: FidoTransportProtocolSet,
    ) -> Self {
        Self {
            credential_type,
            id,
            transports,
            had_other_keys: false,
        }
    }

    /// `PublicKeyCredentialDescriptor::CreateFromCBORValue`. Parses a descriptor
    /// map. Transports are not read.
    pub fn create_from_cbor_value(cbor: &Value) -> Option<Self> {
        let Value::Map(map) = cbor else {
            return None;
        };
        match map.get(&Value::from(CREDENTIAL_TYPE_KEY))? {
            Value::String(kind) if kind == PUBLIC_KEY => {}
            _ => return None,
        }
        let id = match map.get(&Value::from(CREDENTIAL_ID_KEY))? {
            Value::ByteString(id) => id.clone(),
            _ => return None,
        };
        let mut descriptor = Self::new(CredentialType::PublicKey, id);
        // Some security keys appear to have a parsing bug when there are other
        // keys in the map. See crbug.com/1270757.
        descriptor.had_other_keys = map.len() > 2;
        Some(descriptor)
    }
}

/// `AsCBOR(const PublicKeyCredentialDescriptor&)`: a map with the ID and the
/// type. Transports are omitted, since some devices refuse to parse them.
pub fn as_cbor(desc: &PublicKeyCredentialDescriptor) -> Value {
    let mut cbor_descriptor_map = MapValue::new();
    cbor_descriptor_map.insert(Value::from(CREDENTIAL_ID_KEY), Value::from(desc.id.clone()));
    cbor_descriptor_map.insert(
        Value::from(CREDENTIAL_TYPE_KEY),
        Value::from(credential_type_to_string(desc.credential_type)),
    );
    Value::from(cbor_descriptor_map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor_map(extra: bool) -> Value {
        let mut map = MapValue::new();
        map.insert(Value::from("id"), Value::from(vec![1u8, 2, 3]));
        map.insert(Value::from("type"), Value::from("public-key"));
        if extra {
            map.insert(
                Value::from("transports"),
                Value::from(vec![Value::from("usb")]),
            );
        }
        Value::from(map)
    }

    #[test]
    fn create_reads_id_and_type() {
        let descriptor =
            PublicKeyCredentialDescriptor::create_from_cbor_value(&descriptor_map(false))
                .expect("a valid descriptor");
        assert_eq!(descriptor.id, vec![1, 2, 3]);
        assert!(!descriptor.had_other_keys);
    }

    #[test]
    fn create_records_other_keys() {
        let descriptor =
            PublicKeyCredentialDescriptor::create_from_cbor_value(&descriptor_map(true))
                .expect("a valid descriptor");
        assert!(descriptor.had_other_keys);
    }

    #[test]
    fn create_rejects_other_types() {
        let mut map = MapValue::new();
        map.insert(Value::from("id"), Value::from(vec![1u8]));
        map.insert(Value::from("type"), Value::from("password"));
        assert!(PublicKeyCredentialDescriptor::create_from_cbor_value(&Value::from(map)).is_none());
        assert!(
            PublicKeyCredentialDescriptor::create_from_cbor_value(&Value::Integer(1)).is_none()
        );
    }

    #[test]
    fn as_cbor_omits_transports() {
        let descriptor = PublicKeyCredentialDescriptor::with_transports(
            CredentialType::PublicKey,
            vec![9],
            FidoTransportProtocolSet::new(),
        );
        assert_eq!(as_cbor(&descriptor), {
            let mut map = MapValue::new();
            map.insert(Value::from("id"), Value::from(vec![9u8]));
            map.insert(Value::from("type"), Value::from("public-key"));
            Value::from(map)
        });
    }
}
