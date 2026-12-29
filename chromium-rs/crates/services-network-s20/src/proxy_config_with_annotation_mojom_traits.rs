// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/proxy_config_with_annotation_mojom_traits.{h,cc}`:
//! the `StructTraits` of `net::ProxyConfigWithAnnotation`.
//!
//! The conversion is ported in `services-network-s15`, which owns the file's
//! logic. These functions call it, with the same names as the C++ getters and
//! the `Read`.

use chromium_mojom::services::network::public::mojom::proxy_config_with_annotation::ProxyConfigWithAnnotation as Wire;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_proxy_resolution_s1::proxy_config::ProxyConfig;
use net_proxy_resolution_s1::proxy_config_with_annotation::ProxyConfigWithAnnotation;
use services_network_s15::proxy_config_mojom_traits::ProxyMojomConverters;
use services_network_s15::proxy_config_with_annotation_mojom_traits as traits;

/// `StructTraits<ProxyConfigWithAnnotationDataView, ProxyConfigWithAnnotation>::value`.
pub fn value(config: &ProxyConfigWithAnnotation) -> &ProxyConfig {
    config.value()
}

/// `StructTraits<ProxyConfigWithAnnotationDataView, ProxyConfigWithAnnotation>::traffic_annotation`.
pub fn traffic_annotation(config: &ProxyConfigWithAnnotation) -> NetworkTrafficAnnotationTag {
    config.traffic_annotation()
}

/// `StructTraits<ProxyConfigWithAnnotationDataView, ProxyConfigWithAnnotation>::Read`.
pub fn read(
    data: Wire,
    converters: &dyn ProxyMojomConverters,
) -> Option<ProxyConfigWithAnnotation> {
    traits::proxy_config_with_annotation_from_mojom(data, converters)
}
