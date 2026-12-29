// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/proxy_client_socket.h` and `net/http/proxy_client_socket.cc`.
//!
//! [`ProxyClientSocket`] is a stream socket that is tunnelled through an HTTP
//! proxy with CONNECT. The free functions are the C++ protected static helpers,
//! which are public here, because the sockets of other crates call them.
//!
//! The C++ `HttpAuthController` is a class with a cache argument on each
//! challenge. The part of it that these helpers use is [`ProxyAuthController`].

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_PROXY_AUTH_REQUESTED, OK};
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::auth::AuthChallengeInfo;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s1::http_request_headers::{self, HttpRequestHeaders};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s4::http_response_info::HttpResponseInfo;
use net_socket_s1::stream_socket::StreamSocket;
use net_ssl_s1::ssl_info::SSLInfo;

/// The part of `HttpAuthController` that a proxy socket uses. The controller
/// of the C++ class has a cache argument for each challenge. An implementation
/// of this trait passes its own cache.
pub trait ProxyAuthController {
    /// `HandleAuthChallenge(headers, ssl_info, do_not_send_server_auth,
    /// establishing_tunnel, net_log)`. It returns `OK` or an error.
    fn handle_auth_challenge(
        &mut self,
        headers: &HttpResponseHeaders,
        ssl_info: &SSLInfo,
        do_not_send_server_auth: bool,
        establishing_tunnel: bool,
        net_log: &NetLogWithSource<'_>,
    ) -> i32;

    /// `TakeAuthInfo(&info)`: moves the challenge of the last
    /// [`ProxyAuthController::handle_auth_challenge`] into `info`.
    fn take_auth_info(&mut self, info: &mut Option<AuthChallengeInfo>);
}

/// A common base class for a stream socket tunneled through a proxy.
/// C++ `ProxyClientSocket`.
pub trait ProxyClientSocket: StreamSocket {
    /// Returns the HttpResponseInfo (including HTTP Headers) from the response
    /// to the CONNECT request.
    fn get_connect_response_info(&self) -> Option<&HttpResponseInfo>;

    /// Returns the controller that handles an HTTP Proxy Authorization Required
    /// (407) request.
    fn get_auth_controller(&self) -> Option<Rc<RefCell<dyn ProxyAuthController>>>;

    /// If Connect (or its callback) returns `PROXY_AUTH_REQUESTED`, then an auth
    /// challenge was received. The socket is restarted with the credentials
    /// that the controller has. Not every socket can be restarted; such a
    /// socket disconnects itself and returns `OK`.
    fn restart_with_auth(&mut self, callback: CompletionOnceCallback) -> i32;

    /// `SetStreamPriority(priority)`: sets the priority of the underlying
    /// stream (for SPDY and QUIC). The base class does nothing.
    fn set_stream_priority(&mut self, _priority: RequestPriority) {}
}

/// `ProxyClientSocket::BuildTunnelRequest()`.
///
/// The HTTP CONNECT method for establishing a tunnel connection is documented
/// in Section 9.3.6 of RFC 9110.
/// <https://www.rfc-editor.org/rfc/rfc9110#name-connect>
pub fn build_tunnel_request(
    endpoint: &HostPortPair,
    extra_headers: &HttpRequestHeaders,
    user_agent: &str,
    request_line: &mut String,
    request_headers: &mut HttpRequestHeaders,
) {
    // RFC 7230 Section 5.4 says a client MUST send a Host header field in all
    // HTTP/1.1 request messages, and Host SHOULD be the first header field
    // following the request-line. Add "Proxy-Connection: keep-alive" for compat
    // with HTTP/1.0 proxies such as Squid (required for NTLM authentication).
    let host_and_port = endpoint.to_string();
    *request_line = format!("CONNECT {host_and_port} HTTP/1.1\r\n");
    request_headers.set_header(http_request_headers::HOST, host_and_port.as_bytes());
    request_headers.set_header(http_request_headers::PROXY_CONNECTION, b"keep-alive");
    if !user_agent.is_empty() {
        request_headers.set_header(http_request_headers::USER_AGENT, user_agent.as_bytes());
    }

    request_headers.merge_from(extra_headers);
}

/// `ProxyClientSocket::HandleProxyAuthChallenge()`. When an auth challenge (407
/// response) is received during tunnel construction, this is called. It
/// returns `ERR_PROXY_AUTH_REQUESTED` if the challenge was handled, and the
/// error otherwise.
///
/// A response without headers is a caller error: the C++ code `DCHECK`s it. This
/// port returns `ERR_FAILED` for it, without a debug assertion.
pub fn handle_proxy_auth_challenge(
    auth: &mut dyn ProxyAuthController,
    response: &mut HttpResponseInfo,
    net_log: &NetLogWithSource<'_>,
) -> i32 {
    let Some(headers) = response.headers.clone() else {
        return ERR_FAILED;
    };
    let rv = auth.handle_auth_challenge(&headers, &response.ssl_info, false, true, net_log);
    auth.take_auth_info(&mut response.auth_challenge);
    if rv == OK {
        return ERR_PROXY_AUTH_REQUESTED;
    }
    rv
}

/// `ProxyClientSocket::SanitizeProxyAuth()`. When a proxy authentication
/// response is received during tunnel construction, this strips everything but
/// the auth header from the response. The status line and the hop-by-hop
/// headers are kept, so that keep-alive works.
///
/// The headers are copied if another holder shares them. In C++ the change is
/// seen by every holder. A response without headers is a caller error (C++
/// `DCHECK`s it), and nothing is changed then.
pub fn sanitize_proxy_auth(response: &mut HttpResponseInfo) {
    // Copy status line and all hop-by-hop headers to preserve keep-alive
    // behavior.
    const HEADERS_TO_KEEP: [&[u8]; 8] = [
        b"connection",
        b"proxy-connection",
        b"keep-alive",
        b"trailer",
        b"transfer-encoding",
        b"upgrade",
        b"content-length",
        b"proxy-authenticate",
    ];

    let Some(headers) = response.headers.as_mut() else {
        return;
    };
    let headers = Arc::make_mut(headers);

    // Create a list of all present header not in `HEADERS_TO_KEEP`, and then
    // remove them.
    let mut iter = 0;
    let mut headers_to_remove: Vec<Vec<u8>> = Vec::new();
    while let Some((header_name, _header_value)) = headers.enumerate_header_lines(&mut iter) {
        let keep = HEADERS_TO_KEEP
            .iter()
            .any(|header| header.eq_ignore_ascii_case(&header_name));
        if !keep {
            headers_to_remove.push(header_name);
        }
    }

    let names: Vec<&[u8]> = headers_to_remove.iter().map(Vec::as_slice).collect();
    headers.remove_headers(&names);
}
