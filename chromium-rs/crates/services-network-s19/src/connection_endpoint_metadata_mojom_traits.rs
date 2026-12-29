// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/connection_endpoint_metadata_mojom_traits.{h,cc}`:
//! the `StructTraits` of `net::ConnectionEndpointMetadata`.
//!
//! The C++ getters are the functions [`supported_protocol_alpns`],
//! [`ech_config_list`] and [`target_name`]. The C++ `Read` returns false when
//! one of its three fields does not read. In Rust the mojom struct already has
//! typed fields, so [`read`] cannot fail and returns the value.

use chromium_mojom::services::network::public::mojom::connection_endpoint_metadata::ConnectionEndpointMetadata as WireMetadata;
use net_base_s5::connection_endpoint_metadata::ConnectionEndpointMetadata;

/// `StructTraits<..., net::ConnectionEndpointMetadata>::supported_protocol_alpns`.
pub fn supported_protocol_alpns(obj: &ConnectionEndpointMetadata) -> &[String] {
    &obj.supported_protocol_alpns
}

/// `StructTraits<..., net::ConnectionEndpointMetadata>::ech_config_list`. The
/// bytes are kept as they are.
pub fn ech_config_list(obj: &ConnectionEndpointMetadata) -> &[u8] {
    &obj.ech_config_list
}

/// `StructTraits<..., net::ConnectionEndpointMetadata>::target_name`.
pub fn target_name(obj: &ConnectionEndpointMetadata) -> &str {
    &obj.target_name
}

/// `StructTraits<..., net::ConnectionEndpointMetadata>::Read`.
pub fn read(data: &WireMetadata) -> ConnectionEndpointMetadata {
    ConnectionEndpointMetadata {
        supported_protocol_alpns: data.supported_protocol_alpns.clone(),
        ech_config_list: data.ech_config_list.clone(),
        target_name: data.target_name.clone(),
    }
}

/// The mojom struct of the metadata, built from the getters above.
pub fn to_mojom(obj: &ConnectionEndpointMetadata) -> WireMetadata {
    WireMetadata {
        supported_protocol_alpns: supported_protocol_alpns(obj).to_vec(),
        ech_config_list: ech_config_list(obj).to_vec(),
        target_name: target_name(obj).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_all_three_fields() {
        let metadata = ConnectionEndpointMetadata::new(
            vec!["h2".to_string(), "h3".to_string()],
            vec![0x00, 0xff, 0x7f],
            "target.test".to_string(),
        );
        let back = read(&to_mojom(&metadata));
        assert_eq!(back, metadata);
        assert_eq!(supported_protocol_alpns(&back), ["h2", "h3"]);
        assert_eq!(ech_config_list(&back), [0x00, 0xff, 0x7f]);
        assert_eq!(target_name(&back), "target.test");
    }

    #[test]
    fn empty_metadata_reads_empty() {
        let metadata = read(&WireMetadata {
            supported_protocol_alpns: Vec::new(),
            ech_config_list: Vec::new(),
            target_name: String::new(),
        });
        assert!(supported_protocol_alpns(&metadata).is_empty());
        assert!(ech_config_list(&metadata).is_empty());
        assert_eq!(target_name(&metadata), "");
    }
}
