// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_stream_pool_request_info.{h,cc}`.

use chromium_base::feature::FeatureList;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::privacy_mode::PrivacyMode;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s3::alternative_service::AlternativeServiceInfo;
use net_http_s4::alternate_protocol_usage::AdvertisedAltSvcState;
use net_proxy_resolution_s1::proxy_info::ProxyInfo;
use net_socket_s1::socket_tag::SocketTag;
use net_ssl_s1::next_proto::NextProtoSet;
use net_ssl_s1::secure_dns_policy::SecureDnsPolicy;
use url_s3::scheme_host_port::SchemeHostPort;

/// Information to request a stream, or a preconnect, from the HttpStreamPool.
///
/// The struct is move-only, as in C++. It has no `Clone`.
#[derive(Debug)]
pub struct HttpStreamPoolRequestInfo<'a> {
    pub destination: SchemeHostPort,
    pub privacy_mode: PrivacyMode,
    pub socket_tag: SocketTag,
    pub network_anonymization_key: NetworkAnonymizationKey,
    pub secure_dns_policy: SecureDnsPolicy,
    pub disable_cert_network_fetches: bool,
    pub alternative_service_info: AlternativeServiceInfo,
    pub advertised_alt_svc_state: AdvertisedAltSvcState,
    pub allowed_alpns: NextProtoSet,
    pub load_flags: i32,
    pub proxy_info: ProxyInfo,
    /// The network to bind to. `INVALID_NETWORK_HANDLE` is the default network.
    pub target_network: NetworkHandle,
    pub factory_job_controller_net_log: NetLogWithSource<'a>,
}

impl<'a> HttpStreamPoolRequestInfo<'a> {
    /// The C++ constructor. `features` is the global feature list that
    /// `NetworkAnonymizationKey::IsPartitioningEnabled()` reads in C++. The
    /// network anonymization key is kept only when partitioning is enabled, and
    /// is the empty key otherwise.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        destination: SchemeHostPort,
        privacy_mode: PrivacyMode,
        socket_tag: SocketTag,
        network_anonymization_key: NetworkAnonymizationKey,
        secure_dns_policy: SecureDnsPolicy,
        disable_cert_network_fetches: bool,
        alternative_service_info: AlternativeServiceInfo,
        advertised_alt_svc_state: AdvertisedAltSvcState,
        allowed_alpns: NextProtoSet,
        load_flags: i32,
        proxy_info: ProxyInfo,
        target_network: NetworkHandle,
        factory_job_controller_net_log: NetLogWithSource<'a>,
        features: &FeatureList,
    ) -> Self {
        let network_anonymization_key =
            if NetworkAnonymizationKey::is_partitioning_enabled(features) {
                network_anonymization_key
            } else {
                NetworkAnonymizationKey::default()
            };
        Self {
            destination,
            privacy_mode,
            socket_tag,
            network_anonymization_key,
            secure_dns_policy,
            disable_cert_network_fetches,
            alternative_service_info,
            advertised_alt_svc_state,
            allowed_alpns,
            load_flags,
            proxy_info,
            target_network,
            factory_job_controller_net_log,
        }
    }
}
