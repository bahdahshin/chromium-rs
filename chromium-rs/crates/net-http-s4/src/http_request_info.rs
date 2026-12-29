// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_request_info.{h,cc}`.

use std::sync::Arc;

use net_base_s3::idempotency::Idempotency;
use net_base_s3::network_handle::{NetworkHandle, INVALID_NETWORK_HANDLE};
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s4::upload_data_stream::UploadDataStreamInternal;
use net_base_s5::privacy_mode::PrivacyMode;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_log_s1::network_traffic_annotation::MutableNetworkTrafficAnnotationTag;
use net_socket_s1::socket_tag::SocketTag;
use net_ssl_s1::secure_dns_policy::SecureDnsPolicy;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::external::{ConnectionManagementConfig, SharedDictionary, SharedDictionaryIsolationKey};

/// `kDefaultPriorityIncremental` in `net/base/request_priority.h`.
pub const DEFAULT_PRIORITY_INCREMENTAL: bool = true;

/// `SharedDictionaryGetter` (`net/shared_dictionary/shared_dictionary_getter.h`):
/// finds the shared dictionary for an isolation key and a URL.
pub type SharedDictionaryGetter = Arc<
    dyn Fn(Option<&dyn SharedDictionaryIsolationKey>, &GURL) -> Option<Arc<dyn SharedDictionary>>,
>;

/// `net::HttpRequestInfo`: one request to the HTTP stack.
#[derive(Clone)]
pub struct HttpRequestInfo {
    pub url: GURL,
    pub method: String,
    pub network_isolation_key: NetworkIsolationKey,
    pub network_anonymization_key: NetworkAnonymizationKey,
    pub is_subframe_document_resource: bool,
    pub is_main_frame_navigation: bool,
    pub extra_headers: HttpRequestHeaders,
    /// `raw_ptr<UploadDataStream>`: not owned by this object. The caller
    /// keeps the stream alive while the request is in flight.
    pub upload_data_stream: Option<Arc<dyn UploadDataStreamInternal>>,
    pub load_flags: i32,
    pub priority_incremental: bool,
    pub privacy_mode: PrivacyMode,
    pub may_include_credentials: bool,
    pub secure_dns_policy: SecureDnsPolicy,
    pub socket_tag: SocketTag,
    pub traffic_annotation: MutableNetworkTrafficAnnotationTag,
    pub reporting_upload_depth: i32,
    pub possibly_top_frame_origin: Option<Origin>,
    pub frame_origin: Option<Origin>,
    pub initiator: Option<Origin>,
    pub idempotency: Idempotency,
    pub dictionary_getter: Option<SharedDictionaryGetter>,
    pub connection_management_config: Option<Arc<dyn ConnectionManagementConfig>>,
    pub is_shared_resource: bool,
    pub target_network: NetworkHandle,
}

impl Default for HttpRequestInfo {
    /// `HttpRequestInfo::HttpRequestInfo`, with the default member values.
    fn default() -> Self {
        Self {
            url: GURL::default(),
            method: String::new(),
            network_isolation_key: NetworkIsolationKey::default(),
            network_anonymization_key: NetworkAnonymizationKey::default(),
            is_subframe_document_resource: false,
            is_main_frame_navigation: false,
            extra_headers: HttpRequestHeaders::new(),
            upload_data_stream: None,
            load_flags: 0,
            priority_incremental: DEFAULT_PRIORITY_INCREMENTAL,
            privacy_mode: PrivacyMode::Disabled,
            may_include_credentials: true,
            secure_dns_policy: SecureDnsPolicy::Allow,
            socket_tag: SocketTag,
            traffic_annotation: MutableNetworkTrafficAnnotationTag::default(),
            reporting_upload_depth: 0,
            possibly_top_frame_origin: None,
            frame_origin: None,
            initiator: None,
            idempotency: Idempotency::default(),
            dictionary_getter: None,
            connection_management_config: None,
            is_shared_resource: false,
            target_network: INVALID_NETWORK_HANDLE,
        }
    }
}

impl HttpRequestInfo {
    /// `IsConsistent`: the network anonymization key is the one that the
    /// network isolation key gives.
    pub fn is_consistent(&self) -> bool {
        self.network_anonymization_key
            == NetworkAnonymizationKey::create_from_network_isolation_key(
                &self.network_isolation_key,
            )
    }
}

#[cfg(test)]
mod tests {
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s1::schemeful_site::SchemefulSite;
    use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
    use url_parse_s1::{gurl, Url};

    use super::*;

    /// `HTTPRequestInfoTest.IsConsistent`.
    #[test]
    fn is_consistent() {
        let suffixes = RuleList::new(&[], &[]);
        let site = |url| SchemefulSite::from_url(&Url::default(), &suffixes, &gurl(url));
        let site_a = site("http://a.test/");
        let site_b = site("http://b.test/");
        let key = || {
            NetworkIsolationKey::new(
                site_a.clone(),
                site_b.clone(),
                None,
                NetworkIsolationPartition::General,
            )
            .expect("no nonce")
        };
        let with_anon_nak = HttpRequestInfo {
            network_isolation_key: key(),
            ..HttpRequestInfo::default()
        };
        assert!(!with_anon_nak.is_consistent());
        let cross_site = HttpRequestInfo {
            network_isolation_key: key(),
            network_anonymization_key: NetworkAnonymizationKey::create_cross_site(site_a.clone()),
            ..HttpRequestInfo::default()
        };
        assert!(cross_site.is_consistent());
    }
}
