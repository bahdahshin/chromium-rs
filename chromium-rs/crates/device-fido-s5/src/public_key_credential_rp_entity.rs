// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/public/public_key_credential_rp_entity.h` and `.cc`: the
//! relying party entity of a credential request.

use components_cbor_s1::values::{MapValue, Value};
use device_fido_s1::fido_constants::{ENTITY_ID_MAP_KEY, ENTITY_NAME_MAP_KEY};

/// `device::PublicKeyCredentialRpEntity`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicKeyCredentialRpEntity {
    pub id: String,
    pub name: Option<String>,
}

impl PublicKeyCredentialRpEntity {
    /// `PublicKeyCredentialRpEntity::CreateFromCBORValue`. Every key must be a
    /// string and be `id` or `name`, every value must be a string, and `id`
    /// must be present.
    pub fn create_from_cbor_value(cbor: &Value) -> Option<PublicKeyCredentialRpEntity> {
        let Value::Map(rp_map) = cbor else {
            return None;
        };
        for (key, value) in rp_map.iter() {
            let (Value::String(key), Value::String(_)) = (key, value) else {
                return None;
            };
            if key != ENTITY_ID_MAP_KEY && key != ENTITY_NAME_MAP_KEY {
                return None;
            }
        }
        let Some(Value::String(id)) = rp_map.get(&Value::from(ENTITY_ID_MAP_KEY)) else {
            return None;
        };
        let mut rp = PublicKeyCredentialRpEntity::new(id.clone());
        if let Some(Value::String(name)) = rp_map.get(&Value::from(ENTITY_NAME_MAP_KEY)) {
            rp.name = Some(name.clone());
        }
        Some(rp)
    }

    /// `PublicKeyCredentialRpEntity(std::string id)`.
    pub fn new(id: String) -> Self {
        PublicKeyCredentialRpEntity { id, name: None }
    }

    /// `PublicKeyCredentialRpEntity(std::string id, std::optional<std::string>
    /// name)`.
    pub fn with_name(id: String, name: Option<String>) -> Self {
        PublicKeyCredentialRpEntity { id, name }
    }
}

/// `AsCBOR(const PublicKeyCredentialRpEntity&)`.
pub fn as_cbor(entity: &PublicKeyCredentialRpEntity) -> Value {
    let mut rp_map = MapValue::new();
    rp_map.insert(
        Value::from(ENTITY_ID_MAP_KEY),
        Value::from(entity.id.as_str()),
    );
    if let Some(name) = &entity.name {
        rp_map.insert(Value::from(ENTITY_NAME_MAP_KEY), Value::from(name.as_str()));
    }
    Value::Map(rp_map)
}
