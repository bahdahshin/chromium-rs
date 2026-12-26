// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::NetLogSourceType` from `net/log/net_log_source_type_list.h` and
//! `net/log/net_log_source_type.h`.
//!
//! The list is one macro call, as in the C++ list. [`NetLogSourceType::label`]
//! gives the C++ name.

macro_rules! source_types {
    ($($variant:ident = $label:literal,)*) => {
        /// `net::NetLogSourceType`. The discriminants are the positions in the
        /// C++ list, as in C++.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u32)]
        pub enum NetLogSourceType {
            $(
                #[doc = $label]
                $variant,
            )*
        }

        impl NetLogSourceType {
            /// Every source type, in the order of the C++ list.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// `NetLogSourceType::COUNT`.
            pub const COUNT: usize = Self::ALL.len();

            /// The C++ name, as `NetLog::SourceTypeToString` gives it.
            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)*
                }
            }
        }
    };
}

source_types! {
    None = "NONE",
    UrlRequest = "URL_REQUEST",
    PacFileDecider = "PAC_FILE_DECIDER",
    HttpProxyConnectJob = "HTTP_PROXY_CONNECT_JOB",
    SocksConnectJob = "SOCKS_CONNECT_JOB",
    SslConnectJob = "SSL_CONNECT_JOB",
    TransportConnectJob = "TRANSPORT_CONNECT_JOB",
    TcpConnectJob = "TCP_CONNECT_JOB",
    TcpStreamAttempt = "TCP_STREAM_ATTEMPT",
    TlsStreamAttempt = "TLS_STREAM_ATTEMPT",
    Socket = "SOCKET",
    Http2Session = "HTTP2_SESSION",
    QuicConnectionMigration = "QUIC_CONNECTION_MIGRATION",
    QuicSession = "QUIC_SESSION",
    HostResolverImplJob = "HOST_RESOLVER_IMPL_JOB",
    DiskCacheEntry = "DISK_CACHE_ENTRY",
    MemoryCacheEntry = "MEMORY_CACHE_ENTRY",
    HttpStreamJob = "HTTP_STREAM_JOB",
    HttpStreamPool = "HTTP_STREAM_POOL",
    HttpStreamPoolJob = "HTTP_STREAM_POOL_JOB",
    HttpStreamPoolGroup = "HTTP_STREAM_POOL_GROUP",
    HttpStreamPoolAttemptManager = "HTTP_STREAM_POOL_ATTEMPT_MANAGER",
    HttpStreamPoolQuicAttempt = "HTTP_STREAM_POOL_QUIC_ATTEMPT",
    ExponentialBackoffThrottling = "EXPONENTIAL_BACKOFF_THROTTLING",
    UdpSocket = "UDP_SOCKET",
    CertVerifyProcCreated = "CERT_VERIFY_PROC_CREATED",
    CertVerifierJob = "CERT_VERIFIER_JOB",
    CertVerifier2qwacJob = "CERT_VERIFIER_2QWAC_JOB",
    CertVerifierTask = "CERT_VERIFIER_TASK",
    ProxyClientSocket = "PROXY_CLIENT_SOCKET",
    BidirectionalStream = "BIDIRECTIONAL_STREAM",
    NetworkQualityEstimator = "NETWORK_QUALITY_ESTIMATOR",
    HttpStreamJobController = "HTTP_STREAM_JOB_CONTROLLER",
    CtTreeStateTracker = "CT_TREE_STATE_TRACKER",
    QuicSessionPoolAsyncDnsJob = "QUIC_SESSION_POOL_ASYNC_DNS_JOB",
    QuicSessionPoolDirectJob = "QUIC_SESSION_POOL_DIRECT_JOB",
    QuicSessionPoolProxyJob = "QUIC_SESSION_POOL_PROXY_JOB",
    HttpServerProperties = "HTTP_SERVER_PROPERTIES",
    HostCachePersistenceManager = "HOST_CACHE_PERSISTENCE_MANAGER",
    CookieStore = "COOKIE_STORE",
    HttpAuthController = "HTTP_AUTH_CONTROLLER",
    Http3Session = "HTTP3_SESSION",
    WebTransportClient = "WEB_TRANSPORT_CLIENT",
    NetworkServiceHostResolver = "NETWORK_SERVICE_HOST_RESOLVER",
    DnsOverHttps = "DNS_OVER_HTTPS",
    DnsTransaction = "DNS_TRANSACTION",
    DnsTransactionPlatformAttempt = "DNS_TRANSACTION_PLATFORM_ATTEMPT",
    NetworkChangeNotifier = "NETWORK_CHANGE_NOTIFIER",
    QuicSessionPool = "QUIC_SESSION_POOL",
    UdpClientSocket = "UDP_CLIENT_SOCKET",
    QuicProxyDatagramClientSocket = "QUIC_PROXY_DATAGRAM_CLIENT_SOCKET",
    ProxyOverrideHostResolution = "PROXY_OVERRIDE_HOST_RESOLUTION",
    CanaryDomainService = "CANARY_DOMAIN_SERVICE",
    WebsocketChannel = "WEBSOCKET_CHANNEL",
    EnterpriseProxyService = "ENTERPRISE_PROXY_SERVICE",
    SystemProxyResolution = "SYSTEM_PROXY_RESOLUTION",
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_the_cpp_names() {
        assert_eq!(NetLogSourceType::None.label(), "NONE");
        assert_eq!(NetLogSourceType::UrlRequest.label(), "URL_REQUEST");
        assert_eq!(NetLogSourceType::ALL.len(), NetLogSourceType::COUNT);
        assert_eq!(NetLogSourceType::COUNT, 56);
    }

    #[test]
    fn discriminants_follow_the_list() {
        assert_eq!(NetLogSourceType::None as u32, 0);
        assert_eq!(NetLogSourceType::UrlRequest as u32, 1);
    }
}
