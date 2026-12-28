// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/network_param_mojom_traits.h` and
//! `.cc`: the mojom traits of the network parameter types `net::HttpVersion`,
//! `net::ResolveErrorInfo`, `net::HostPortPair`, `net::ProxyServer`,
//! `net::ProxyChain`, `net::SSLCertRequestInfo` and `net::NetLogSource`.
//!
//! A `Read` that fails in C++ returns `None` here. The C++ `scoped_refptr`
//! of `SSLCertRequestInfo` is a plain value here, since the traits never share
//! it. A null `SSLCertRequestInfo` (`IsNull` in C++) is the `None` of the
//! caller.
//!
//! Text in the mojom types is a Rust `String`, but the C++ certificate
//! authorities are `std::string` bytes (DER names), which may hold any bytes.
//! [`ssl_cert_request_info_to_mojom`] refuses an authority that is not UTF-8,
//! because the wire type cannot hold it. The read keeps the bytes exactly.

use chromium_mojom::services::network::public::mojom::network_param as wire;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::proxy_server::{ProxyServer, Scheme};
use net_dns_s1::resolve_error_info::ResolveErrorInfo;
use net_http_s1::http_version::HttpVersion;
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;

/// `net::OK`.
const NET_OK: i32 = 0;

/// `StructTraits<HttpVersionDataView, net::HttpVersion>::Read`.
pub fn http_version_from_mojom(input: &wire::HttpVersion) -> HttpVersion {
    HttpVersion::new(input.major_value, input.minor_value)
}

/// `StructTraits<HttpVersionDataView, net::HttpVersion>`: the getters.
pub fn http_version_to_mojom(version: HttpVersion) -> wire::HttpVersion {
    wire::HttpVersion {
        major_value: version.major_value(),
        minor_value: version.minor_value(),
    }
}

/// `StructTraits<ResolveErrorInfoDataView, net::ResolveErrorInfo>::Read`. A
/// secure network error with no error code is refused.
pub fn resolve_error_info_from_mojom(input: &wire::ResolveErrorInfo) -> Option<ResolveErrorInfo> {
    if input.error == NET_OK && input.is_secure_network_error {
        return None;
    }
    Some(ResolveErrorInfo::new(
        input.error,
        input.is_secure_network_error,
    ))
}

/// `StructTraits<ResolveErrorInfoDataView, net::ResolveErrorInfo>`: the getters.
pub fn resolve_error_info_to_mojom(info: &ResolveErrorInfo) -> wire::ResolveErrorInfo {
    wire::ResolveErrorInfo {
        error: info.error,
        is_secure_network_error: info.is_secure_network_error,
    }
}

/// `StructTraits<HostPortPairDataView, net::HostPortPair>::Read`.
pub fn host_port_pair_from_mojom(input: &wire::HostPortPair) -> HostPortPair {
    HostPortPair::new(input.host.clone(), input.port)
}

/// `StructTraits<HostPortPairDataView, net::HostPortPair>`: the getters.
pub fn host_port_pair_to_mojom(pair: &HostPortPair) -> wire::HostPortPair {
    wire::HostPortPair {
        host: pair.host().to_owned(),
        port: pair.port(),
    }
}

/// `EnumTraits<ProxyScheme, net::ProxyServer::Scheme>::ToMojom`.
pub fn proxy_scheme_to_mojom(scheme: Scheme) -> wire::ProxyScheme {
    match scheme {
        Scheme::Invalid => wire::ProxyScheme::kInvalid,
        Scheme::Http => wire::ProxyScheme::kHttp,
        Scheme::Socks4 => wire::ProxyScheme::kSocks4,
        Scheme::Socks5 => wire::ProxyScheme::kSocks5,
        Scheme::Https => wire::ProxyScheme::kHttps,
        Scheme::Quic => wire::ProxyScheme::kQuic,
    }
}

/// `EnumTraits<ProxyScheme, net::ProxyServer::Scheme>::FromMojom`.
pub fn proxy_scheme_from_mojom(scheme: wire::ProxyScheme) -> Scheme {
    match scheme {
        wire::ProxyScheme::kInvalid => Scheme::Invalid,
        wire::ProxyScheme::kHttp => Scheme::Http,
        wire::ProxyScheme::kSocks4 => Scheme::Socks4,
        wire::ProxyScheme::kSocks5 => Scheme::Socks5,
        wire::ProxyScheme::kHttps => Scheme::Https,
        wire::ProxyScheme::kQuic => Scheme::Quic,
    }
}

/// `StructTraits<ProxyServerDataView, net::ProxyServer>::host_and_port`: the
/// host and port, or `None` for the invalid scheme.
pub fn proxy_server_to_mojom(server: &ProxyServer) -> wire::ProxyServer {
    let host_and_port = if server.scheme() == Scheme::Invalid {
        None
    } else {
        Some(host_port_pair_to_mojom(server.host_port_pair()))
    };
    wire::ProxyServer {
        scheme: proxy_scheme_to_mojom(server.scheme()),
        host_and_port,
    }
}

/// `StructTraits<ProxyServerDataView, net::ProxyServer>::Read`. The invalid
/// scheme takes no host and port, every other scheme takes one.
pub fn proxy_server_from_mojom(input: &wire::ProxyServer) -> Option<ProxyServer> {
    let scheme = proxy_scheme_from_mojom(input.scheme);
    let host_and_port = input.host_and_port.as_ref().map(host_port_pair_from_mojom);
    if scheme == Scheme::Invalid {
        if host_and_port.is_some() {
            return None;
        }
        return Some(ProxyServer::new(
            scheme,
            HostPortPair::new(String::new(), 0),
        ));
    }
    Some(ProxyServer::new(scheme, host_and_port?))
}

/// `StructTraits<ProxyChainDataView, net::ProxyChain>::proxy_servers`: the
/// servers of a valid chain, `None` for an invalid one.
pub fn proxy_chain_to_mojom(chain: &ProxyChain) -> wire::ProxyChain {
    let proxy_servers = chain
        .proxy_servers_if_valid()
        .map(|servers| servers.iter().map(proxy_server_to_mojom).collect());
    wire::ProxyChain { proxy_servers }
}

/// `StructTraits<ProxyChainDataView, net::ProxyChain>::Read`. A list of servers
/// that does not make a valid chain is refused. An absent list is the invalid
/// chain `net::ProxyChain()`.
pub fn proxy_chain_from_mojom(input: &wire::ProxyChain) -> Option<ProxyChain> {
    match &input.proxy_servers {
        None => Some(ProxyChain::new()),
        Some(servers) => {
            let servers = servers
                .iter()
                .map(proxy_server_from_mojom)
                .collect::<Option<Vec<ProxyServer>>>()?;
            let chain = ProxyChain::from_list(servers);
            chain.is_valid().then_some(chain)
        }
    }
}

/// `StructTraits<SSLCertRequestInfoDataView, ...>::Read`.
pub fn ssl_cert_request_info_from_mojom(input: &wire::SSLCertRequestInfo) -> SSLCertRequestInfo {
    SSLCertRequestInfo {
        host_and_port: host_port_pair_from_mojom(&input.host_and_port),
        is_proxy: input.is_proxy,
        cert_authorities: input
            .cert_authorities
            .iter()
            .map(|name| name.as_bytes().to_vec())
            .collect(),
        signature_algorithms: input.signature_algorithms.clone(),
    }
}

/// `StructTraits<SSLCertRequestInfoDataView, ...>`: the getters. `None` if a
/// certificate authority is not UTF-8, since the wire text cannot hold it.
pub fn ssl_cert_request_info_to_mojom(
    info: &SSLCertRequestInfo,
) -> Option<wire::SSLCertRequestInfo> {
    let cert_authorities = info
        .cert_authorities
        .iter()
        .map(|name| String::from_utf8(name.clone()).ok())
        .collect::<Option<Vec<String>>>()?;
    Some(wire::SSLCertRequestInfo {
        host_and_port: host_port_pair_to_mojom(&info.host_and_port),
        is_proxy: info.is_proxy,
        cert_authorities,
        signature_algorithms: info.signature_algorithms.clone(),
    })
}

/// `StructTraits<NetLogSourceDataView, net::NetLogSource>::Read`. A source type
/// at or above `COUNT` is refused.
pub fn net_log_source_from_mojom(input: &wire::NetLogSource) -> Option<NetLogSource> {
    let source_type = NetLogSourceType::ALL.get(usize::try_from(input.source_type).ok()?)?;
    Some(NetLogSource::with_start_time(
        *source_type,
        input.source_id,
        input.start_time,
    ))
}

/// `StructTraits<NetLogSourceDataView, net::NetLogSource>`: the getters.
pub fn net_log_source_to_mojom(source: &NetLogSource) -> wire::NetLogSource {
    wire::NetLogSource {
        source_type: NetLogSourceType::ALL
            .iter()
            .position(|candidate| *candidate == source.r#type)
            .unwrap_or(NetLogSourceType::COUNT) as u32,
        source_id: source.id,
        start_time: source.start_time,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeTicks;

    fn host_port(host: &str, port: u16) -> HostPortPair {
        HostPortPair::new(host, port)
    }

    fn https(host: &str, port: u16) -> ProxyServer {
        ProxyServer::new(Scheme::Https, host_port(host, port))
    }

    fn round_trip(chain: &ProxyChain) -> Option<ProxyChain> {
        proxy_chain_from_mojom(&proxy_chain_to_mojom(chain))
    }

    #[test]
    fn proxy_chain_serialize_and_deserialize_invalid() {
        let original = ProxyChain::new();
        let copied = round_trip(&original).expect("readable");
        assert_eq!(original, copied);
    }

    #[test]
    fn proxy_chain_serialize_and_deserialize() {
        let chains = [
            ProxyChain::direct(),
            ProxyChain::from_server(https("foo1", 80)),
            ProxyChain::from_list(vec![https("foo1", 80), https("foo2", 80)]),
        ];
        for original in chains {
            assert!(original.is_valid());
            let copied = round_trip(&original).expect("readable");
            assert_eq!(original, copied);
        }
    }

    #[test]
    fn proxy_chain_with_invalid_state_is_refused() {
        // A server with the invalid scheme and an empty host cannot be in a
        // valid chain, so the read refuses the whole chain.
        let input = wire::ProxyChain {
            proxy_servers: Some(vec![proxy_server_to_mojom(&ProxyServer::default())]),
        };
        assert_eq!(proxy_chain_from_mojom(&input), None);
    }

    #[test]
    fn resolve_error_info_secure_error_without_error_is_refused() {
        let input = wire::ResolveErrorInfo {
            error: NET_OK,
            is_secure_network_error: true,
        };
        assert_eq!(resolve_error_info_from_mojom(&input), None);
    }

    #[test]
    fn proxy_server_invalid_scheme_takes_no_host() {
        let input = wire::ProxyServer {
            scheme: wire::ProxyScheme::kInvalid,
            host_and_port: Some(host_port_pair_to_mojom(&host_port("a.test", 1))),
        };
        assert_eq!(proxy_server_from_mojom(&input), None);
        let server = proxy_server_from_mojom(&wire::ProxyServer {
            scheme: wire::ProxyScheme::kInvalid,
            host_and_port: None,
        });
        assert!(server.is_some());
    }

    #[test]
    fn net_log_source_rejects_unknown_type() {
        let input = wire::NetLogSource {
            source_type: NetLogSourceType::COUNT as u32,
            source_id: 1,
            start_time: TimeTicks::default(),
        };
        assert_eq!(net_log_source_from_mojom(&input), None);
    }

    #[test]
    fn net_log_source_round_trips() {
        let source = NetLogSource::with_start_time(NetLogSourceType::None, 9, TimeTicks::default());
        let copied =
            net_log_source_from_mojom(&net_log_source_to_mojom(&source)).expect("readable");
        assert_eq!(copied.r#type, source.r#type);
        assert_eq!(copied.id, source.id);
        assert_eq!(copied.start_time, source.start_time);
    }

    #[test]
    fn non_utf8_certificate_authority_is_refused_on_write() {
        let info = SSLCertRequestInfo {
            host_and_port: host_port("a.test", 443),
            is_proxy: false,
            cert_authorities: vec![vec![0xff, 0x00]],
            signature_algorithms: vec![],
        };
        assert_eq!(ssl_cert_request_info_to_mojom(&info), None);
    }
}
