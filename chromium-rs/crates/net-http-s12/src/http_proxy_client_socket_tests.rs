// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `http_proxy_client_socket`. The socket is a scripted fake: its
//! responses are released when the CONNECT request has been written, as a
//! server would send them.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeTicks};
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    Error, ERR_PROXY_AUTH_REQUESTED, ERR_TUNNEL_CONNECTION_FAILED, OK,
};
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::auth::AuthChallengeInfo;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_base_s5::proxy_delegate::{OnBeforeTunnelRequestCallback, ProxyDelegate};
use net_dns_s6::proxy_client_socket::{ProxyAuthController, ProxyClientSocket};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_proxy_resolution_s1::proxy_info::ProxyInfo;
use net_proxy_resolution_s1::proxy_retry_info::ProxyRetryInfoMap;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::socket_tag::SocketTag;
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_info::SSLInfo;
use url_s2::gurl::GURL;

use super::{
    HttpProxyClientSocket, HttpProxyClientSocketEnv, TunnelAuthController, TunnelProxyDelegate,
};

/// A socket that records what is written, and answers reads from the script.
/// Each response is released when a request ends with a blank line.
struct ScriptedSocket {
    base: SocketBase,
    responses: VecDeque<Vec<u8>>,
    readable: VecDeque<u8>,
    written: Vec<u8>,
    disconnected: bool,
    tags_applied: usize,
    net_log: NetLogWithSource<'static>,
}

impl ScriptedSocket {
    fn new(responses: &[&str]) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(ScriptedSocket {
            base: SocketBase::new(),
            responses: responses.iter().map(|r| r.as_bytes().to_vec()).collect(),
            readable: VecDeque::new(),
            written: Vec::new(),
            disconnected: false,
            tags_applied: 0,
            net_log: NetLogWithSource::default(),
        }))
    }

    fn written_text(&self) -> String {
        String::from_utf8_lossy(&self.written).into_owned()
    }
}

impl Socket for ScriptedSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SocketBase {
        &mut self.base
    }

    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        let n = usize::try_from(buf_len)
            .unwrap_or(0)
            .min(self.readable.len());
        let data: Vec<u8> = self.readable.drain(..n).collect();
        buf.fill(&data);
        i32::try_from(n).unwrap_or(i32::MAX)
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        _callback: CompletionOnceCallback,
        _traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        let n = usize::try_from(buf_len).unwrap_or(0);
        self.written.extend_from_slice(&buf.span()[..n]);
        if self.written.ends_with(b"\r\n\r\n") {
            if let Some(response) = self.responses.pop_front() {
                self.readable.extend(response);
            }
        }
        buf_len
    }

    fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }

    fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }
}

impl StreamSocket for ScriptedSocket {
    /// The socket ignores the callback, as no test needs it.
    fn set_before_connect_callback(&mut self, _before_connect_callback: BeforeConnectCallback) {}

    fn connect(&mut self, _callback: CompletionOnceCallback) -> i32 {
        OK
    }

    fn disconnect(&mut self) {
        self.disconnected = true;
    }

    fn is_connected(&self) -> bool {
        !self.disconnected
    }

    fn is_connected_and_idle(&self) -> bool {
        !self.disconnected && self.readable.is_empty()
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        Ok(IPEndPoint::default())
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        Ok(IPEndPoint::default())
    }

    fn net_log(&self) -> &NetLogWithSource<'_> {
        &self.net_log
    }

    fn was_ever_used(&self) -> bool {
        true
    }

    fn get_negotiated_protocol(&self) -> NextProto {
        NextProto::ProtoUnknown
    }

    fn get_ssl_info(&self) -> Option<SSLInfo> {
        None
    }

    fn get_total_received_bytes(&self) -> i64 {
        0
    }

    fn apply_socket_tag(&mut self, _tag: &SocketTag) {
        self.tags_applied += 1;
    }
}

/// An HTTP authentication controller that always has credentials to send.
#[derive(Default)]
struct FakeAuth {
    have_auth: bool,
    challenges: usize,
    tokens_generated: usize,
}

impl ProxyAuthController for FakeAuth {
    fn handle_auth_challenge(
        &mut self,
        _headers: &HttpResponseHeaders,
        _ssl_info: &SSLInfo,
        _do_not_send_server_auth: bool,
        _establishing_tunnel: bool,
        _net_log: &NetLogWithSource<'_>,
    ) -> i32 {
        self.challenges += 1;
        self.have_auth = true;
        OK
    }

    fn take_auth_info(&mut self, info: &mut Option<AuthChallengeInfo>) {
        *info = None;
    }
}

impl TunnelAuthController for FakeAuth {
    fn maybe_generate_auth_token(
        &mut self,
        _request: &HttpRequestInfo,
        _ssl_info: &SSLInfo,
        _callback: CompletionOnceCallback,
        _net_log: &NetLogWithSource<'_>,
    ) -> i32 {
        self.tokens_generated += 1;
        OK
    }

    fn have_auth(&self) -> bool {
        self.have_auth
    }

    fn add_authorization_header(&mut self, authorization_headers: &mut HttpRequestHeaders) {
        authorization_headers.set_header(b"Proxy-Authorization", b"Basic Zm9v");
    }
}

/// A proxy delegate that adds one header to the tunnel request, and records the
/// status code of each tunnel response.
#[derive(Default)]
struct FakeDelegate {
    request_headers_computed: usize,
    response_codes: Vec<i32>,
}

impl ProxyDelegate for FakeDelegate {
    type RequestHeaders = HttpRequestHeaders;
    type ResponseHeaders = HttpResponseHeaders;
    type ProxyResolutionService = ();

    fn on_resolve_proxy(
        &mut self,
        _url: &GURL,
        _network_anonymization_key: &NetworkAnonymizationKey,
        _method: &str,
        _proxy_retry_info: &ProxyRetryInfoMap,
        _result: &mut ProxyInfo,
    ) {
    }

    fn on_fallback(&mut self, _bad_chain: &ProxyChain, _net_error: Error) {}

    fn on_successful_request_after_failures(&mut self, _proxy_retry_info: &ProxyRetryInfoMap) {}

    fn on_before_tunnel_request(
        &mut self,
        _proxy_chain: &ProxyChain,
        _proxy_index: usize,
        _callback: OnBeforeTunnelRequestCallback<HttpRequestHeaders>,
    ) -> Result<HttpRequestHeaders, Error> {
        self.request_headers_computed += 1;
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"X-Test", b"1");
        Ok(headers)
    }

    fn on_tunnel_headers_received(
        &mut self,
        _proxy_chain: &ProxyChain,
        _proxy_index: usize,
        response_headers: &HttpResponseHeaders,
        _callback: CompletionOnceCallback,
    ) -> Error {
        self.response_codes.push(response_headers.response_code());
        OK
    }

    fn set_proxy_resolution_service(&mut self, _service: Weak<()>) {}
}

/// Response headers with no clock or locale needs.
struct TestHeaderDeps;

impl ResponseHeadersDeps for TestHeaderDeps {
    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }

    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }

    fn parse_content_type(
        &self,
        value: &[u8],
        mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        had_charset: &mut bool,
    ) {
        let end = value.iter().position(|&b| b == b';').unwrap_or(value.len());
        *mime_type = value[..end].trim_ascii().to_vec();
        *had_charset = false;
    }
}

struct TestClock;

impl Clock for TestClock {
    fn now(&self) -> Time {
        Time::default()
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }
}

fn traffic_annotation() -> NetworkTrafficAnnotationTag {
    NetworkTrafficAnnotationTag {
        unique_id_hash_code: 0,
    }
}

fn env() -> HttpProxyClientSocketEnv {
    HttpProxyClientSocketEnv {
        features: FeatureList::default(),
        response_headers_deps: Rc::new(TestHeaderDeps),
        clock: Rc::new(TestClock),
    }
}

/// A tunnel to `example.com:443` over `socket`.
fn tunnel(
    socket: &Rc<RefCell<ScriptedSocket>>,
    auth: Option<&Rc<RefCell<FakeAuth>>>,
    delegate: Option<&Rc<RefCell<FakeDelegate>>>,
) -> Rc<RefCell<HttpProxyClientSocket>> {
    let socket: Rc<RefCell<dyn StreamSocket>> = Rc::clone(socket) as _;
    let auth: Option<Rc<RefCell<dyn TunnelAuthController>>> =
        auth.map(|a| Rc::clone(a) as Rc<RefCell<dyn TunnelAuthController>>);
    let delegate: Option<Rc<RefCell<TunnelProxyDelegate>>> =
        delegate.map(|d| Rc::clone(d) as Rc<RefCell<TunnelProxyDelegate>>);
    HttpProxyClientSocket::new(
        socket,
        "",
        HostPortPair::new("example.com", 443),
        ProxyChain::new(),
        0,
        auth,
        delegate,
        traffic_annotation(),
        env(),
    )
}

/// Runs `Connect()` and returns its result. The callback is expected not to
/// run, as the scripted socket never leaves an operation pending.
fn connect(tunnel: &Rc<RefCell<HttpProxyClientSocket>>) -> i32 {
    let callback: CompletionOnceCallback = Box::new(|_| {});
    tunnel.borrow_mut().connect(callback)
}

/// The response of a proxy that accepts the CONNECT.
const RESPONSE_200: &str = "HTTP/1.1 200 OK\r\n\r\n";

#[test]
fn tag() {
    // HttpProxyClientSocketTest.Tag. On Linux the tag of the socket cannot be
    // set, so only the forwarding of ApplySocketTag is checked. The part for
    // Android is not compiled here.
    let socket = ScriptedSocket::new(&[]);
    let tunnel = tunnel(&socket, None, None);
    // The tag of the socket is the default one before anything is applied.
    assert_eq!(0, socket.borrow().tags_applied);
    tunnel.borrow_mut().apply_socket_tag(&SocketTag);
    assert_eq!(1, socket.borrow().tags_applied);
}

#[test]
fn connect_succeeds_when_the_proxy_answers_200() {
    let socket = ScriptedSocket::new(&[RESPONSE_200]);
    let tunnel = tunnel(&socket, None, None);

    assert_eq!(OK, connect(&tunnel));
    assert!(tunnel.borrow().is_connected());
    let text = socket.borrow().written_text();
    assert_eq!(
        "CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\nProxy-Connection: keep-alive\r\n\r\n",
        text
    );
    let guard = tunnel.borrow();
    let info = guard.get_connect_response_info();
    assert_eq!(
        200,
        info.and_then(|i| i.headers.as_ref())
            .map(|h| h.response_code())
            .unwrap_or(0)
    );
}

#[test]
fn connect_connects_only_once() {
    let socket = ScriptedSocket::new(&[RESPONSE_200]);
    let tunnel = tunnel(&socket, None, None);

    assert_eq!(OK, connect(&tunnel));
    // The tunnel is done, so a second Connect() returns at once.
    assert_eq!(OK, connect(&tunnel));
    assert_eq!(
        1,
        socket.borrow().written_text().matches("CONNECT ").count()
    );
}

#[test]
fn connect_fails_when_the_proxy_refuses() {
    let socket = ScriptedSocket::new(&["HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"]);
    let tunnel = tunnel(&socket, None, None);

    assert_eq!(ERR_TUNNEL_CONNECTION_FAILED, connect(&tunnel));
    assert!(!tunnel.borrow().is_connected());
    assert!(tunnel.borrow().get_connect_response_info().is_some());
}

#[test]
fn connect_fails_on_407_without_a_controller() {
    let socket = ScriptedSocket::new(&[
        "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"p\"\r\nContent-Length: 0\r\n\r\n",
    ]);
    let tunnel = tunnel(&socket, None, None);

    assert_eq!(ERR_TUNNEL_CONNECTION_FAILED, connect(&tunnel));
}

#[test]
fn connect_fails_when_data_follows_the_200_headers() {
    let socket = ScriptedSocket::new(&["HTTP/1.1 200 OK\r\n\r\nextra"]);
    let tunnel = tunnel(&socket, None, None);

    assert_eq!(ERR_TUNNEL_CONNECTION_FAILED, connect(&tunnel));
}

#[test]
fn connect_fails_when_the_status_line_is_not_http_1() {
    let socket = ScriptedSocket::new(&["HTTP/0.9 200 OK\r\n\r\n"]);
    let tunnel = tunnel(&socket, None, None);

    assert_eq!(ERR_TUNNEL_CONNECTION_FAILED, connect(&tunnel));
}

#[test]
fn proxy_auth_is_answered_with_a_second_connect() {
    let auth = Rc::new(RefCell::new(FakeAuth::default()));
    let socket = ScriptedSocket::new(&[
        "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"p\"\r\nContent-Length: 0\r\nSet-Cookie: a=b\r\n\r\n",
        RESPONSE_200,
    ]);
    let tunnel = tunnel(&socket, Some(&auth), None);

    assert_eq!(ERR_PROXY_AUTH_REQUESTED, connect(&tunnel));
    assert_eq!(1, auth.borrow().challenges);
    {
        // The response keeps only the status line, the hop-by-hop headers and
        // the auth header.
        let guard = tunnel.borrow();
        let headers = guard
            .get_connect_response_info()
            .and_then(|i| i.headers.clone())
            .expect("the 407 response has headers");
        assert_eq!(407, headers.response_code());
        assert!(headers.has_header(b"proxy-authenticate"));
        assert!(!headers.has_header(b"set-cookie"));
    }

    let callback: CompletionOnceCallback = Box::new(|_| {});
    assert_eq!(OK, tunnel.borrow_mut().restart_with_auth(callback));
    // Connect() generates a token before the first CONNECT, and the restart
    // generates one more.
    assert_eq!(2, auth.borrow().tokens_generated);
    assert!(tunnel.borrow().is_connected());
    let text = socket.borrow().written_text();
    assert_eq!(
        2,
        text.matches("CONNECT example.com:443 HTTP/1.1\r\n").count()
    );
    assert!(text.contains("Proxy-Authorization: Basic Zm9v\r\n"));
}

#[test]
fn delegate_adds_request_headers_and_sees_the_response() {
    let delegate = Rc::new(RefCell::new(FakeDelegate::default()));
    let socket = ScriptedSocket::new(&[RESPONSE_200]);
    let tunnel = tunnel(&socket, None, Some(&delegate));

    assert_eq!(OK, connect(&tunnel));
    assert_eq!(1, delegate.borrow().request_headers_computed);
    assert_eq!(vec![200], delegate.borrow().response_codes);
    assert!(socket.borrow().written_text().contains("X-Test: 1\r\n"));
}

#[test]
fn write_is_forwarded_after_the_tunnel_is_up() {
    let socket = ScriptedSocket::new(&[RESPONSE_200]);
    let tunnel = tunnel(&socket, None, None);
    assert_eq!(OK, connect(&tunnel));

    let payload = Rc::new(FillOnceIOBuffer::new(5));
    assert!(payload.fill(b"hello"));
    let callback: CompletionOnceCallback = Box::new(|_| {});
    let rv = tunnel
        .borrow_mut()
        .write(payload, 5, callback, &traffic_annotation());
    assert_eq!(5, rv);
    assert!(socket.borrow().written_text().ends_with("hello"));
}

#[test]
fn disconnect_ends_the_tunnel() {
    let socket = ScriptedSocket::new(&[RESPONSE_200]);
    let tunnel = tunnel(&socket, None, None);
    assert_eq!(OK, connect(&tunnel));

    tunnel.borrow_mut().disconnect();
    assert!(!tunnel.borrow().is_connected());
    assert!(socket.borrow().disconnected);
}
