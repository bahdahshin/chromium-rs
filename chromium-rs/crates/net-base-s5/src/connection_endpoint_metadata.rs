// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/connection_endpoint_metadata.h` and
//! `net/base/connection_endpoint_metadata.cc`.

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::value::Value;

const SUPPORTED_PROTOCOL_ALPNS_KEY: &str = "supported_protocol_alpns";
const ECH_CONFIG_LIST_KEY: &str = "ech_config_list";
const TARGET_NAME_KEY: &str = "target_name";

/// Metadata about a connection endpoint, such as the ALPNs and ECH config that
/// a DNS record advertises for it.
///
/// The fields are ordered as in the C++ class, so the derived order is the
/// same as `operator<=>`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnectionEndpointMetadata {
    pub supported_protocol_alpns: Vec<String>,
    pub ech_config_list: Vec<u8>,
    pub target_name: String,
}

impl ConnectionEndpointMetadata {
    /// Makes metadata from its three parts.
    pub fn new(
        supported_protocol_alpns: Vec<String>,
        ech_config_list: Vec<u8>,
        target_name: String,
    ) -> Self {
        Self {
            supported_protocol_alpns,
            ech_config_list,
            target_name,
        }
    }

    /// Returns true if this endpoint is an alternative: one that advertises
    /// protocols.
    pub fn is_alternative(&self) -> bool {
        !self.supported_protocol_alpns.is_empty()
    }

    /// Returns the metadata as a dictionary. The ECH config list is base64
    /// encoded, and `target_name` is left out when it is empty.
    pub fn to_value(&self) -> Value {
        let mut dict = chromium_base::value::Dict::new();
        let alpns: Vec<Value> = self
            .supported_protocol_alpns
            .iter()
            .map(|alpn| Value::String(alpn.clone()))
            .collect();
        dict.insert(SUPPORTED_PROTOCOL_ALPNS_KEY.to_string(), Value::List(alpns));
        dict.insert(
            ECH_CONFIG_LIST_KEY.to_string(),
            Value::String(base64_encode(&self.ech_config_list)),
        );
        if !self.target_name.is_empty() {
            dict.insert(
                TARGET_NAME_KEY.to_string(),
                Value::String(self.target_name.clone()),
            );
        }
        Value::Dict(dict)
    }

    /// Reads metadata from a dictionary made by [`Self::to_value`]. Returns
    /// `None` if `value` is not a dictionary, if the ALPN list or the ECH
    /// config list is missing, if an ALPN is not a string, or if the ECH config
    /// list is not base64. A missing or non-string `target_name` is empty.
    pub fn from_value(value: &Value) -> Option<Self> {
        let Value::Dict(dict) = value else {
            return None;
        };
        let alpns_list = match dict.get(SUPPORTED_PROTOCOL_ALPNS_KEY) {
            Some(Value::List(list)) => Some(list),
            _ => None,
        };
        let ech_config_list_value = match dict.get(ECH_CONFIG_LIST_KEY) {
            Some(Value::String(text)) => Some(text),
            _ => None,
        };
        let target_name_value = match dict.get(TARGET_NAME_KEY) {
            Some(Value::String(text)) => Some(text),
            _ => None,
        };
        let (alpns_list, ech_config_list_value) = (alpns_list?, ech_config_list_value?);

        let mut metadata = Self::default();
        for alpn in alpns_list {
            let Value::String(text) = alpn else {
                return None;
            };
            metadata.supported_protocol_alpns.push(text.clone());
        }
        metadata.ech_config_list = base64_decode(ech_config_list_value)?;
        if let Some(target_name) = target_name_value {
            metadata.target_name = target_name.clone();
        }
        Some(metadata)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn set() {
        let metadatas = [
            ConnectionEndpointMetadata::new(vec!["h2".to_string()], vec![], "a.test".to_string()),
            ConnectionEndpointMetadata::new(vec!["h3".to_string()], vec![], "a.test".to_string()),
            ConnectionEndpointMetadata::new(
                vec!["h2".to_string()],
                vec![0x01],
                "a.test".to_string(),
            ),
            ConnectionEndpointMetadata::new(
                vec!["h2".to_string()],
                vec![0x02],
                "a.test".to_string(),
            ),
            ConnectionEndpointMetadata::new(vec!["h2".to_string()], vec![], "b.test".to_string()),
        ];
        let set: BTreeSet<ConnectionEndpointMetadata> = metadatas.iter().cloned().collect();
        assert_eq!(metadatas.len(), set.len());
    }

    #[test]
    fn round_trip_and_alternative() {
        let metadata = ConnectionEndpointMetadata::new(
            vec!["h2".to_string(), "h3".to_string()],
            vec![1, 2, 3],
            "a.test".to_string(),
        );
        assert!(metadata.is_alternative());
        assert!(!ConnectionEndpointMetadata::default().is_alternative());
        let parsed = ConnectionEndpointMetadata::from_value(&metadata.to_value());
        assert_eq!(parsed, Some(metadata));
    }

    #[test]
    fn empty_target_name_is_left_out() {
        let metadata = ConnectionEndpointMetadata::default();
        let Value::Dict(dict) = metadata.to_value() else {
            panic!("expected a dictionary");
        };
        assert!(!dict.contains_key(TARGET_NAME_KEY));
        assert_eq!(
            ConnectionEndpointMetadata::from_value(&Value::Dict(dict)),
            Some(metadata)
        );
    }

    #[test]
    fn from_value_rejects_bad_input() {
        assert_eq!(ConnectionEndpointMetadata::from_value(&Value::Int(1)), None);
        let mut dict = chromium_base::value::Dict::new();
        dict.insert(
            ECH_CONFIG_LIST_KEY.to_string(),
            Value::String(String::new()),
        );
        assert_eq!(
            ConnectionEndpointMetadata::from_value(&Value::Dict(dict.clone())),
            None,
            "the ALPN list is missing"
        );
        dict.insert(
            SUPPORTED_PROTOCOL_ALPNS_KEY.to_string(),
            Value::List(vec![Value::Int(5)]),
        );
        assert_eq!(
            ConnectionEndpointMetadata::from_value(&Value::Dict(dict.clone())),
            None,
            "an ALPN is not a string"
        );
        dict.insert(
            SUPPORTED_PROTOCOL_ALPNS_KEY.to_string(),
            Value::List(vec![]),
        );
        dict.insert(
            ECH_CONFIG_LIST_KEY.to_string(),
            Value::String("not base64!".to_string()),
        );
        assert_eq!(
            ConnectionEndpointMetadata::from_value(&Value::Dict(dict)),
            None,
            "the ECH config list is not base64"
        );
    }
}
