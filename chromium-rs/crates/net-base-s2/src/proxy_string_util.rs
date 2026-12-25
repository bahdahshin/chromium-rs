// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/proxy_string_util.h` and `net/base/proxy_string_util.cc`.
//!
//! These convert the proxy strings of PAC files (`PROXY foo:80`) and the
//! non-standard proxy URIs (`socks5://foo:1080`) to and from proxies.
//!
//! Functions that C++ fails on with `NOTREACHED()` return `Option`.

use chromium_base::strings::trim_ascii_whitespace;
use http_util::http_util::is_lws;

use crate::proxy_chain::{ProxyChain, ENABLE_BRACKETED_PROXY_URIS, ENABLE_QUIC_PROXY_SUPPORT};
use crate::proxy_server::{ProxyDeps, ProxyServer, Scheme};

/// Trims the leading and trailing linear white space (space and tab), as
/// `HttpUtil::TrimLWS` does.
fn trim_lws_str(input: &str) -> &str {
    input.trim_matches(|c: char| c.is_ascii() && is_lws(c as u8))
}

/// Parses the proxy type of a PAC string, which is case-insensitive. Returns
/// `Invalid` if the type is not known.
fn get_scheme_from_pac_type_internal(proxy_type: &str) -> Scheme {
    if proxy_type.eq_ignore_ascii_case("proxy") {
        return Scheme::Http;
    }
    if proxy_type.eq_ignore_ascii_case("socks") {
        // SOCKS means SOCKS4 for compatibility: SOCKS4 was the only one before
        // SOCKS5 had a name.
        return Scheme::Socks4;
    }
    if proxy_type.eq_ignore_ascii_case("socks4") {
        return Scheme::Socks4;
    }
    if proxy_type.eq_ignore_ascii_case("socks5") {
        return Scheme::Socks5;
    }
    if proxy_type.eq_ignore_ascii_case("https") {
        return Scheme::Https;
    }
    Scheme::Invalid
}

/// `ConstructHostPortString`: `host:port`, where an IPv6 host is bracketed.
fn construct_host_port_string(hostname: &str, port: u16) -> String {
    format!("{hostname}:{port}")
}

/// Splits a PAC result element into its type and its `host[:port]`. The
/// host part keeps its leading white space.
fn pac_result_element_to_scheme_and_host_port(pac_result_element: &str) -> (&str, &str) {
    let element = trim_lws_str(pac_result_element);
    let space = element
        .find(|c: char| c.is_ascii() && is_lws(c as u8))
        .unwrap_or(element.len());
    (&element[..space], &element[space..])
}

/// `net::PacResultElementToProxyChain`. A PAC string names one proxy. `DIRECT`
/// is a direct connection.
pub fn pac_result_element_to_proxy_chain(
    deps: &dyn ProxyDeps,
    pac_result_element: &str,
) -> ProxyChain {
    // Proxy chains are not supported in PAC strings.
    let (proxy_type, host_and_port) =
        pac_result_element_to_scheme_and_host_port(pac_result_element);
    if proxy_type.eq_ignore_ascii_case("direct") && host_and_port.is_empty() {
        return ProxyChain::direct();
    }
    ProxyChain::from_server(pac_result_element_to_proxy_server(deps, pac_result_element))
}

/// `net::PacResultElementToProxyServer`. Returns an invalid proxy if the string
/// is not valid.
pub fn pac_result_element_to_proxy_server(
    deps: &dyn ProxyDeps,
    pac_result_element: &str,
) -> ProxyServer {
    let (proxy_type, host_and_port) =
        pac_result_element_to_scheme_and_host_port(pac_result_element);
    let scheme = get_scheme_from_pac_type_internal(proxy_type);
    proxy_scheme_host_and_port_to_proxy_server(deps, scheme, host_and_port)
}

/// `net::ProxyServerToPacResultElement`. `None` for an invalid proxy, where C++
/// reaches `NOTREACHED()`.
pub fn proxy_server_to_pac_result_element(proxy_server: &ProxyServer) -> Option<String> {
    let host_port = construct_host_port_string(&proxy_server.get_host(), proxy_server.get_port());
    match proxy_server.scheme() {
        Scheme::Http => Some(format!("PROXY {host_port}")),
        // For compatibility, SOCKS4 is sent as SOCKS.
        Scheme::Socks4 => Some(format!("SOCKS {host_port}")),
        Scheme::Socks5 => Some(format!("SOCKS5 {host_port}")),
        Scheme::Https => Some(format!("HTTPS {host_port}")),
        Scheme::Quic => Some(format!("QUIC {host_port}")),
        Scheme::Invalid => None,
    }
}

/// `net::ProxyUriToProxyChain`. `direct://` is a direct connection, and
/// `direct://` with a host is invalid.
pub fn proxy_uri_to_proxy_chain(
    deps: &dyn ProxyDeps,
    uri: &str,
    default_scheme: Scheme,
    is_quic_allowed: bool,
) -> ProxyChain {
    let uri = trim_lws_str(uri);
    if let Some(colon) = uri.find("://") {
        if uri[..colon].eq_ignore_ascii_case("direct") {
            if !uri[colon + 3..].is_empty() {
                // Invalid: a direct chain cannot have a host or port.
                return ProxyChain::new();
            }
            return ProxyChain::direct();
        }
    }
    ProxyChain::from_server(proxy_uri_to_proxy_server(
        deps,
        uri,
        default_scheme,
        is_quic_allowed,
    ))
}

/// `net::ProxyUriToProxyServer`: `[<scheme>://]<host>[:<port>]`. Without a
/// scheme, `default_scheme` is used.
pub fn proxy_uri_to_proxy_server(
    deps: &dyn ProxyDeps,
    uri: &str,
    default_scheme: Scheme,
    is_quic_allowed: bool,
) -> ProxyServer {
    let mut scheme = default_scheme;
    let mut uri = trim_lws_str(uri);
    // Check for [<scheme> "://"].
    if let Some(colon) = uri.find(':') {
        let bytes = uri.as_bytes();
        if uri.len() - colon >= 3
            && bytes.get(colon + 1) == Some(&b'/')
            && bytes.get(colon + 2) == Some(&b'/')
        {
            scheme = get_scheme_from_uri_scheme(&uri[..colon], is_quic_allowed);
            uri = &uri[colon + 3..];
        }
    }
    proxy_scheme_host_and_port_to_proxy_server(deps, scheme, uri)
}

/// `net::ProxyServerToProxyUri`: the non-standard URI of a proxy. HTTP has no
/// scheme in it, as HTTP is the default. `None` for an invalid proxy.
pub fn proxy_server_to_proxy_uri(proxy_server: &ProxyServer) -> Option<String> {
    let host_port = construct_host_port_string(&proxy_server.get_host(), proxy_server.get_port());
    match proxy_server.scheme() {
        Scheme::Http => Some(host_port),
        Scheme::Socks4 => Some(format!("socks4://{host_port}")),
        Scheme::Socks5 => Some(format!("socks5://{host_port}")),
        Scheme::Https => Some(format!("https://{host_port}")),
        Scheme::Quic => Some(format!("quic://{host_port}")),
        Scheme::Invalid => None,
    }
}

/// `net::ProxySchemeHostAndPortToProxyServer`: the host and port are parsed as
/// an authority. A user name, a password, an empty host or an empty port (`foo:`)
/// makes the proxy invalid.
pub fn proxy_scheme_host_and_port_to_proxy_server(
    deps: &dyn ProxyDeps,
    scheme: Scheme,
    host_and_port: &str,
) -> ProxyServer {
    let host_and_port = trim_lws_str(host_and_port);
    if scheme == Scheme::Invalid {
        return ProxyServer::default();
    }
    let auth = deps.parse_authority(host_and_port);
    if auth.username.is_valid() || auth.password.is_valid() || auth.hostname.is_empty() {
        return ProxyServer::default();
    }
    let bytes = host_and_port.as_bytes();
    let Some(hostname) = auth
        .hostname
        .as_view_on(bytes)
        .and_then(|view| std::str::from_utf8(view).ok())
    else {
        return ProxyServer::default();
    };
    // Reject inputs like "foo:": the URL code allows them, but proxies never did.
    if auth.port.is_valid() && auth.port.is_empty() {
        return ProxyServer::default();
    }
    let port = if auth.port.is_nonempty() {
        auth.port
            .as_view_on(bytes)
            .and_then(|view| std::str::from_utf8(view).ok())
            .unwrap_or("")
    } else {
        ""
    };
    ProxyServer::from_scheme_host_and_port_str(deps, scheme, hostname, port)
}

/// `net::GetSchemeFromUriScheme`: the scheme of a non-standard URI. QUIC is only
/// known when `is_quic_allowed` is set. `Invalid` if the scheme is not known.
pub fn get_scheme_from_uri_scheme(scheme: &str, is_quic_allowed: bool) -> Scheme {
    if scheme.eq_ignore_ascii_case("http") {
        return Scheme::Http;
    }
    if scheme.eq_ignore_ascii_case("socks4") {
        return Scheme::Socks4;
    }
    if scheme.eq_ignore_ascii_case("socks") {
        return Scheme::Socks5;
    }
    if scheme.eq_ignore_ascii_case("socks5") {
        return Scheme::Socks5;
    }
    if scheme.eq_ignore_ascii_case("https") {
        return Scheme::Https;
    }
    if is_quic_allowed && ENABLE_QUIC_PROXY_SUPPORT && scheme.eq_ignore_ascii_case("quic") {
        return Scheme::Quic;
    }
    Scheme::Invalid
}

/// `net::MultiProxyUrisToProxyChain`: one or more URIs, which are in brackets
/// when there is more than one, as `[https://a:1 https://b:2]`. `direct://` must
/// be the only URI.
pub fn multi_proxy_uris_to_proxy_chain(
    deps: &dyn ProxyDeps,
    uris: &str,
    default_scheme: Scheme,
    is_quic_allowed: bool,
) -> ProxyChain {
    // C++ reaches NOTREACHED() when the bracketed URIs are not built in.
    if !ENABLE_BRACKETED_PROXY_URIS {
        return ProxyChain::new();
    }
    let mut uris = trim_lws_str(uris);
    if uris.is_empty() {
        return ProxyChain::new();
    }
    let has_multi_proxy_brackets = uris.starts_with('[') && uris.ends_with(']');
    // Remove the brackets, if present.
    if has_multi_proxy_brackets {
        uris = trim_lws_str(&uris[1..uris.len() - 1]);
    }

    let uris_list: Vec<&str> = uris
        .split(' ')
        .map(trim_ascii_whitespace)
        .filter(|uri| !uri.is_empty())
        .collect();
    let number_of_proxy_uris = uris_list.len();
    let has_invalid_format = number_of_proxy_uris > 1 && !has_multi_proxy_brackets;
    // An empty list, or an invalid format for a chain, is an invalid chain.
    if uris_list.is_empty() || has_invalid_format {
        return ProxyChain::new();
    }

    let mut proxy_server_list = Vec::new();
    for uri in uris_list {
        // direct:// is only valid as the only URI.
        if uri.eq_ignore_ascii_case("direct://") {
            return if number_of_proxy_uris > 1 {
                ProxyChain::new()
            } else {
                ProxyChain::direct()
            };
        }
        proxy_server_list.push(proxy_uri_to_proxy_server(
            deps,
            uri,
            default_scheme,
            is_quic_allowed,
        ));
    }
    ProxyChain::from_list(proxy_server_list)
}
