// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/proxy_resolution/proxy_config_with_annotation.h` and
//! `proxy_config_with_annotation.cc`.
//!
//! The annotation's proto text is not used by the C++ code either, so it is
//! not copied here.

use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, MutableNetworkTrafficAnnotationTag,
    NetworkTrafficAnnotationTag, StringLiteralToHash,
};

use crate::proxy_config::ProxyConfig;

/// `kDirectProxyTrafficAnnotation`: the annotation for a direct connection.
/// It is a placeholder, since no network request is sent for it.
pub const DIRECT_PROXY_TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag =
    define_network_traffic_annotation(StringLiteralToHash::new("proxy_config_direct"), "");

/// `net::ProxyConfigWithAnnotation`: a proxy config and the annotation of the
/// traffic that fetched it.
#[derive(Debug, PartialEq)]
pub struct ProxyConfigWithAnnotation {
    value: ProxyConfig,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
}

impl Default for ProxyConfigWithAnnotation {
    /// `ProxyConfigWithAnnotation()`: a direct config, with the direct annotation.
    fn default() -> Self {
        ProxyConfigWithAnnotation {
            value: ProxyConfig::create_direct(),
            traffic_annotation: MutableNetworkTrafficAnnotationTag::from(
                DIRECT_PROXY_TRAFFIC_ANNOTATION,
            ),
        }
    }
}

impl ProxyConfigWithAnnotation {
    /// `ProxyConfigWithAnnotation(config, annotation)`.
    pub fn new(
        proxy_config: ProxyConfig,
        traffic_annotation: NetworkTrafficAnnotationTag,
    ) -> ProxyConfigWithAnnotation {
        ProxyConfigWithAnnotation {
            value: proxy_config,
            traffic_annotation: MutableNetworkTrafficAnnotationTag::from(traffic_annotation),
        }
    }

    /// `CreateDirect`.
    pub fn create_direct() -> ProxyConfigWithAnnotation {
        ProxyConfigWithAnnotation::default()
    }

    /// `traffic_annotation()`: the annotation as a complete tag.
    pub fn traffic_annotation(&self) -> NetworkTrafficAnnotationTag {
        self.traffic_annotation.to_tag()
    }

    /// `value()`: the proxy config.
    pub fn value(&self) -> &ProxyConfig {
        &self.value
    }
}
