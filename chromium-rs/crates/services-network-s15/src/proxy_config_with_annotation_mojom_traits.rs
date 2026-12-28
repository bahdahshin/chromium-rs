// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/proxy_config_with_annotation_mojom_traits.h`
//! and `.cc`, and of `services/network/public/cpp/mutable_network_traffic_annotation_tag_mojom_traits.h`,
//! which the first one uses: the `StructTraits` of `net::ProxyConfigWithAnnotation`
//! and of the mutable traffic annotation tag.
//!
//! The annotation is written as its hash code, which the wire struct keeps as an
//! unsigned 32-bit value, as the C++ traits do: the bits are the same.

use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag as wire_tag;
use chromium_mojom::services::network::public::mojom::proxy_config_with_annotation as wire;
use net_log_s1::network_traffic_annotation::{
    MutableNetworkTrafficAnnotationTag, NetworkTrafficAnnotationTag,
};
use net_proxy_resolution_s1::proxy_config::ProxyConfig;
use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;

use crate::proxy_config_mojom_traits::{
    proxy_config_from_mojom, proxy_config_to_mojom, ProxyMojomConverters,
};

/// `StructTraits<MutableNetworkTrafficAnnotationTagDataView, MutableNetworkTrafficAnnotationTag>`:
/// the hash code of the tag, as a wire struct.
pub fn mutable_network_traffic_annotation_tag_to_mojom(
    tag: &NetworkTrafficAnnotationTag,
) -> wire_tag::MutableNetworkTrafficAnnotationTag {
    wire_tag::MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// `StructTraits<MutableNetworkTrafficAnnotationTagDataView, MutableNetworkTrafficAnnotationTag>::Read`:
/// reads the hash code. The read always succeeds.
pub fn mutable_network_traffic_annotation_tag_from_mojom(
    data: wire_tag::MutableNetworkTrafficAnnotationTag,
) -> MutableNetworkTrafficAnnotationTag {
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: data.unique_id_hash_code as i32,
    }
}

/// `StructTraits<ProxyConfigWithAnnotationDataView, ProxyConfigWithAnnotation>`:
/// the `value` and the `traffic_annotation` getters, as a wire struct. `None` if
/// the proxy config cannot be written.
pub fn proxy_config_with_annotation_to_mojom(
    config: &ProxyConfigWithAnnotation,
    converters: &dyn ProxyMojomConverters,
) -> Option<wire::ProxyConfigWithAnnotation> {
    Some(wire::ProxyConfigWithAnnotation {
        value: proxy_config_to_mojom(config.value(), converters)?,
        traffic_annotation: mutable_network_traffic_annotation_tag_to_mojom(
            &config.traffic_annotation(),
        ),
    })
}

/// `StructTraits<ProxyConfigWithAnnotationDataView, ProxyConfigWithAnnotation>::Read`:
/// the proxy config is read first, and a failed read fails the whole. The
/// annotation is then read, and the config is made with it.
pub fn proxy_config_with_annotation_from_mojom(
    data: wire::ProxyConfigWithAnnotation,
    converters: &dyn ProxyMojomConverters,
) -> Option<ProxyConfigWithAnnotation> {
    let mut config = ProxyConfig::new();
    if !proxy_config_from_mojom(data.value, converters, &mut config) {
        return None;
    }
    let traffic_annotation =
        mutable_network_traffic_annotation_tag_from_mojom(data.traffic_annotation).to_tag();
    Some(ProxyConfigWithAnnotation::new(config, traffic_annotation))
}
