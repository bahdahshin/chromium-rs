// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_proxy_client_socket.{h,cc}`: a stream socket that is
//! tunnelled through an HTTP/1.1 proxy with `CONNECT`.
//!
//! The C++ object is created with `std::unique_ptr` and driven by callbacks
//! bound to a weak pointer. Here the object lives in an `Rc<RefCell<_>>`, which
//! [`HttpProxyClientSocket::new`] returns, and every callback holds a `Weak` to
//! it. A callback takes the tunnel's borrow only while it runs the state
//! machine, and it runs the caller's callback after that borrow has ended.
//!
//! The socket is shared with the [`HttpStreamParser`], as the C++ parser holds
//! a raw pointer to it. So the constructor takes an `Rc<RefCell<dyn
//! StreamSocket>>`, not a `Box`. The response that the parser fills is a
//! separate cell. The tunnel copies it into its own response after the parser
//! has written it, and copies its own changes back before the parser reads
//! them again.
//!
//! The C++ `HttpAuthController` is a class with a cache argument on each call.
//! The port takes the calls that the tunnel makes as
//! [`TunnelAuthController`]. The C++ `ProxyDelegate` is the trait of
//! `net-base-s5`, with `()` as its proxy resolution service.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::Clock;
use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    Error, ERR_CONNECTION_RESET, ERR_IO_PENDING, ERR_TUNNEL_CONNECTION_FAILED,
    ERR_UNABLE_TO_REUSE_CONNECTION_FOR_PROXY_AUTH, ERR_UNEXPECTED, OK,
};
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{GrowableIOBuffer, IOBuffer, IOBufferWithSize};
use net_base_s5::proxy_delegate::{OnBeforeTunnelRequestCallback, ProxyDelegate};
use net_dns_s6::proxy_client_socket::{
    build_tunnel_request, handle_proxy_auth_challenge, sanitize_proxy_auth, ProxyAuthController,
    ProxyClientSocket,
};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s1::http_log_util::{self, AuthChallengeParts};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_version::HttpVersion;
use net_http_s11::http_stream_parser::HttpStreamParser;
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s4::http_response_info::HttpResponseInfo;
use net_http_s7::http_auth_challenge_tokenizer::HttpAuthChallengeTokenizer;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::socket_tag::SocketTag;
use net_socket_s1::stream_socket::{BeforeConnectCallback, StreamSocket};
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_info::SSLInfo;
use url_s2::gurl::GURL;

/// `HttpProxyClientSocket::kDrainBodyBufferSize`: the size in bytes of the
/// buffer that drains the body of a response that is thrown away. The body is
/// typically a small error page of a few hundred bytes.
pub const DRAIN_BODY_BUFFER_SIZE: i32 = 1024;

/// The HTTP authentication of the tunnel: the calls that
/// `HttpProxyClientSocket` makes on the `HttpAuthController` of the C++ code.
/// A controller also answers the proxy's challenges, through
/// [`ProxyAuthController`].
pub trait TunnelAuthController: ProxyAuthController {
    /// `MaybeGenerateAuthToken(request, ssl_info, callback, net_log)`. Returns
    /// `OK`, `ERR_IO_PENDING` (then `callback` runs with the result later), or
    /// an error.
    fn maybe_generate_auth_token(
        &mut self,
        request: &HttpRequestInfo,
        ssl_info: &SSLInfo,
        callback: CompletionOnceCallback,
        net_log: &NetLogWithSource<'_>,
    ) -> i32;

    /// `HaveAuth()`.
    fn have_auth(&self) -> bool;

    /// `AddAuthorizationHeader(authorization_headers)`.
    fn add_authorization_header(&mut self, authorization_headers: &mut HttpRequestHeaders);
}

/// The `ProxyDelegate` of the tunnel. The proxy resolution service is not used
/// by the tunnel, so it is `()`.
pub type TunnelProxyDelegate = dyn ProxyDelegate<
    RequestHeaders = HttpRequestHeaders,
    ResponseHeaders = HttpResponseHeaders,
    ProxyResolutionService = (),
>;

/// What the tunnel needs from its environment, which the C++ code reads from
/// globals: the feature list, the functions of `base` and `net/base` that the
/// response headers use, and the clock of the stream parser.
pub struct HttpProxyClientSocketEnv {
    /// The feature list that the stream parser reads.
    pub features: FeatureList,
    /// The functions of `base` that [`HttpResponseHeaders`] needs.
    pub response_headers_deps: Rc<dyn ResponseHeadersDeps>,
    /// The clock of the stream parser.
    pub clock: Rc<dyn Clock>,
}

/// The states of the tunnel. The C++ `State` enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    None,
    GenerateAuthToken,
    GenerateAuthTokenComplete,
    CalculateHeaders,
    CalculateHeadersComplete,
    SendRequest,
    SendRequestComplete,
    ReadHeaders,
    ReadHeadersComplete,
    ProcessResponseHeaders,
    ProcessResponseHeadersComplete,
    ProcessResponseCode,
    DrainBody,
    DrainBodyComplete,
    Done,
}

/// Tunnels a stream socket over an HTTP/1.1 connection. This class handles only
/// tunnelled proxy connections, using `CONNECT`. Un-tunnelled proxy requests are
/// handled in the HTTP stream layer.
pub struct HttpProxyClientSocket {
    /// The weak pointer that the callbacks hold.
    self_weak: Weak<RefCell<HttpProxyClientSocket>>,
    base: SocketBase,
    next_state: State,
    /// The callback of the caller of the async operations.
    user_callback: Option<CompletionOnceCallback>,
    /// Bogus request info. Only its URL and method are used.
    request: HttpRequestInfo,
    user_agent: String,
    /// The response of the CONNECT request. Between the calls to the parser it
    /// is the same as the response that the parser fills, see
    /// [`HttpProxyClientSocket::publish_response`].
    response: HttpResponseInfo,
    /// The response that the parser fills.
    parser_response: Option<Rc<RefCell<HttpResponseInfo>>>,
    parser_buf: Option<Rc<RefCell<GrowableIOBuffer>>>,
    drain_buf: Option<Rc<dyn IOBuffer>>,
    socket: Rc<RefCell<dyn StreamSocket>>,
    http_stream_parser: Option<HttpStreamParser>,
    /// Whether or not `socket` has been previously used. Once auth credentials
    /// are sent, it is true.
    is_reused: bool,
    /// The hostname and port of the endpoint.
    endpoint: HostPortPair,
    auth: Option<Rc<RefCell<dyn TunnelAuthController>>>,
    request_line: String,
    request_headers: HttpRequestHeaders,
    authorization_headers: HttpRequestHeaders,
    proxy_delegate_headers: HttpRequestHeaders,
    proxy_chain: ProxyChain,
    proxy_chain_index: usize,
    proxy_delegate: Option<Rc<RefCell<TunnelProxyDelegate>>>,
    traffic_annotation: NetworkTrafficAnnotationTag,
    /// The source of the socket. The NetLog itself is not kept, because the
    /// stream parser needs a `'static` NetLog.
    net_log: NetLogWithSource<'static>,
    features: FeatureList,
    response_headers_deps: Rc<dyn ResponseHeadersDeps>,
    clock: Rc<dyn Clock>,
}

impl HttpProxyClientSocket {
    /// Makes a tunnel over `socket`, which should already be connected by the
    /// time [`StreamSocket::connect`] is called. `socket` is assumed to be a fresh
    /// socket. The tunnel shares it, instead of owning it.
    ///
    /// `auth` is the controller of the proxy. With `None`, no token is
    /// generated, and a 407 response fails the tunnel with
    /// `ERR_TUNNEL_CONNECTION_FAILED`. `proxy_delegate` is optional and is
    /// not owned.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        socket: Rc<RefCell<dyn StreamSocket>>,
        user_agent: &str,
        endpoint: HostPortPair,
        proxy_chain: ProxyChain,
        proxy_chain_index: usize,
        auth: Option<Rc<RefCell<dyn TunnelAuthController>>>,
        proxy_delegate: Option<Rc<RefCell<TunnelProxyDelegate>>>,
        traffic_annotation: NetworkTrafficAnnotationTag,
        env: HttpProxyClientSocketEnv,
    ) -> Rc<RefCell<HttpProxyClientSocket>> {
        let net_log = {
            let socket = socket.borrow();
            NetLogWithSource::make_from_global_source(socket.net_log().source())
        };
        // Synthesize the bits of a request that are actually used.
        let request = HttpRequestInfo {
            url: net_url(&endpoint),
            method: "CONNECT".to_owned(),
            ..HttpRequestInfo::default()
        };
        Rc::new_cyclic(|weak| {
            RefCell::new(HttpProxyClientSocket {
                self_weak: weak.clone(),
                base: SocketBase::new(),
                next_state: State::None,
                user_callback: None,
                request,
                user_agent: user_agent.to_owned(),
                response: HttpResponseInfo::default(),
                parser_response: None,
                parser_buf: None,
                drain_buf: None,
                socket,
                http_stream_parser: None,
                is_reused: false,
                endpoint,
                auth,
                request_line: String::new(),
                request_headers: HttpRequestHeaders::new(),
                authorization_headers: HttpRequestHeaders::new(),
                proxy_delegate_headers: HttpRequestHeaders::new(),
                proxy_chain,
                proxy_chain_index,
                proxy_delegate,
                traffic_annotation,
                net_log,
                features: env.features,
                response_headers_deps: env.response_headers_deps,
                clock: env.clock,
            })
        })
    }

    /// The callback that resumes the state machine when an operation of this
    /// tunnel completes. It holds only a weak pointer to the tunnel.
    fn io_callback(&self) -> CompletionOnceCallback {
        let weak = self.self_weak.clone();
        Box::new(move |result| Self::on_io_complete(&weak, result))
    }

    /// `OnIOComplete(result)`. It does nothing if the tunnel is gone, or if it
    /// has no operation in progress, as after `Disconnect()`.
    fn on_io_complete(weak: &Weak<RefCell<HttpProxyClientSocket>>, result: i32) {
        let Some(this) = weak.upgrade() else {
            return;
        };
        let rv = {
            let mut state = this.borrow_mut();
            if matches!(state.next_state, State::None | State::Done) {
                return;
            }
            state.do_loop(result)
        };
        if rv != ERR_IO_PENDING {
            Self::do_callback(&this, rv);
        }
    }

    /// `DoCallback(result)`. The callback is taken out before it runs, so that
    /// it may call the tunnel again.
    fn do_callback(this: &Rc<RefCell<HttpProxyClientSocket>>, result: i32) {
        debug_assert_ne!(result, ERR_IO_PENDING);
        let callback = this.borrow_mut().user_callback.take();
        debug_assert!(callback.is_some());
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// `OnBeforeTunnelRequestComplete(result)`: the callback of the proxy
    /// delegate, when the headers are computed asynchronously.
    fn on_before_tunnel_request_complete(
        weak: &Weak<RefCell<HttpProxyClientSocket>>,
        result: Result<HttpRequestHeaders, Error>,
    ) {
        match result {
            Ok(headers) => {
                if let Some(this) = weak.upgrade() {
                    this.borrow_mut().proxy_delegate_headers = headers;
                }
                Self::on_io_complete(weak, OK);
            }
            Err(error) => {
                // OnBeforeTunnelRequestComplete should never report
                // ERR_IO_PENDING, since it is used to signal that IO has
                // completed. Success is reported by the headers.
                assert_ne!(ERR_IO_PENDING, error);
                assert_ne!(OK, error);
                Self::on_io_complete(weak, error);
            }
        }
    }

    /// `RestartWithAuth(callback)`.
    pub fn restart_with_auth(&mut self, callback: CompletionOnceCallback) -> i32 {
        debug_assert_eq!(State::None, self.next_state);
        debug_assert!(self.user_callback.is_none());

        let rv = self.prepare_for_auth_restart();
        if rv != OK {
            return rv;
        }

        let rv = self.do_loop(OK);
        if rv == ERR_IO_PENDING {
            self.user_callback = Some(callback);
        }
        rv
    }

    /// `Disconnect()` without the socket, for [`Drop`]. The socket is not
    /// disconnected if it is in use.
    fn reset_states(&mut self) {
        self.next_state = State::None;
        self.user_callback = None;
    }

    /// `DoLoop(last_io_result)`: runs the states until one is pending, or until
    /// there is no next state.
    fn do_loop(&mut self, last_io_result: i32) -> i32 {
        debug_assert_ne!(self.next_state, State::None);
        debug_assert_ne!(self.next_state, State::Done);
        let mut rv = last_io_result;
        loop {
            let state = self.next_state;
            self.next_state = State::None;
            rv = match state {
                State::GenerateAuthToken => {
                    debug_assert_eq!(OK, rv);
                    self.do_generate_auth_token()
                }
                State::GenerateAuthTokenComplete => self.do_generate_auth_token_complete(rv),
                State::CalculateHeaders => {
                    debug_assert_eq!(OK, rv);
                    self.do_calculate_headers()
                }
                State::CalculateHeadersComplete => self.do_calculate_headers_complete(rv),
                State::SendRequest => {
                    debug_assert_eq!(OK, rv);
                    self.net_log
                        .begin_event(NetLogEventType::HttpTransactionTunnelSendRequest);
                    self.do_send_request()
                }
                State::SendRequestComplete => {
                    let rv = self.do_send_request_complete(rv);
                    self.net_log.end_event_with_net_error_code(
                        NetLogEventType::HttpTransactionTunnelSendRequest,
                        rv,
                    );
                    rv
                }
                State::ReadHeaders => {
                    debug_assert_eq!(OK, rv);
                    self.net_log
                        .begin_event(NetLogEventType::HttpTransactionTunnelReadHeaders);
                    self.do_read_headers()
                }
                State::ReadHeadersComplete => {
                    let rv = self.do_read_headers_complete(rv);
                    self.net_log.end_event_with_net_error_code(
                        NetLogEventType::HttpTransactionTunnelReadHeaders,
                        rv,
                    );
                    rv
                }
                State::ProcessResponseHeaders => {
                    debug_assert_eq!(OK, rv);
                    self.do_process_response_headers()
                }
                State::ProcessResponseHeadersComplete => {
                    self.do_process_response_headers_complete(rv)
                }
                State::ProcessResponseCode => {
                    debug_assert_eq!(OK, rv);
                    self.do_process_response_code()
                }
                State::DrainBody => {
                    debug_assert_eq!(OK, rv);
                    self.do_drain_body()
                }
                State::DrainBodyComplete => self.do_drain_body_complete(rv),
                State::Done => rv,
                State::None => unreachable!("bad state"),
            };
            if rv == ERR_IO_PENDING
                || self.next_state == State::None
                || self.next_state == State::Done
            {
                break;
            }
        }
        rv
    }

    fn do_generate_auth_token(&mut self) -> i32 {
        self.next_state = State::GenerateAuthTokenComplete;
        let Some(auth) = self.auth.clone() else {
            return OK;
        };
        let callback = self.io_callback();
        let mut auth = auth.borrow_mut();
        auth.maybe_generate_auth_token(
            &self.request,
            &self.response.ssl_info,
            callback,
            &self.net_log,
        )
    }

    fn do_generate_auth_token_complete(&mut self, result: i32) -> i32 {
        debug_assert_ne!(ERR_IO_PENDING, result);
        if result == OK {
            self.next_state = State::CalculateHeaders;
        }
        result
    }

    fn do_calculate_headers(&mut self) -> i32 {
        if !self.request_line.is_empty() {
            self.next_state = State::SendRequest;
            return OK;
        }
        self.next_state = State::CalculateHeadersComplete;

        self.authorization_headers.clear();
        self.proxy_delegate_headers.clear();

        if let Some(auth) = self.auth.clone() {
            let mut auth = auth.borrow_mut();
            if auth.have_auth() {
                auth.add_authorization_header(&mut self.authorization_headers);
            }
        }

        if let Some(delegate) = self.proxy_delegate.clone() {
            let weak = self.self_weak.clone();
            let callback: OnBeforeTunnelRequestCallback<HttpRequestHeaders> =
                Box::new(move |result| Self::on_before_tunnel_request_complete(&weak, result));
            let result = delegate.borrow_mut().on_before_tunnel_request(
                &self.proxy_chain,
                self.proxy_chain_index,
                callback,
            );
            match result {
                Ok(headers) => self.proxy_delegate_headers = headers,
                Err(error) => {
                    // Success is always reported through the headers, see
                    // ProxyDelegate::OnBeforeTunnelRequest.
                    assert_ne!(OK, error);
                    return error;
                }
            }
        }
        OK
    }

    fn do_calculate_headers_complete(&mut self, result: i32) -> i32 {
        debug_assert_ne!(ERR_IO_PENDING, result);
        if result != OK {
            return result;
        }
        self.next_state = State::SendRequest;
        result
    }

    fn do_send_request(&mut self) -> i32 {
        self.next_state = State::SendRequestComplete;

        // This is constructed lazily, so that the proxy info is available.
        if self.request_line.is_empty() {
            debug_assert!(self.request_headers.is_empty());

            let mut extra_headers = HttpRequestHeaders::new();
            extra_headers.merge_from(&self.authorization_headers);
            extra_headers.merge_from(&self.proxy_delegate_headers);

            build_tunnel_request(
                &self.endpoint,
                &extra_headers,
                &self.user_agent,
                &mut self.request_line,
                &mut self.request_headers,
            );

            http_log_util::net_log_request_headers(
                &self.net_log,
                NetLogEventType::HttpTransactionSendTunnelHeaders,
                self.request_line.as_bytes(),
                &self.request_headers,
                split_auth_challenge,
            );
        }

        let parser_buf = Rc::new(RefCell::new(GrowableIOBuffer::new()));
        let parser_response = Rc::new(RefCell::new(HttpResponseInfo::default()));
        self.parser_buf = Some(Rc::clone(&parser_buf));
        self.parser_response = Some(Rc::clone(&parser_response));
        self.publish_response();

        let net_log = NetLogWithSource::make_from_global_source(self.net_log.source());
        let mut parser = HttpStreamParser::new(
            Rc::clone(&self.socket),
            self.is_reused,
            false,
            self.request.url.clone(),
            &self.request.method,
            None,
            parser_buf,
            net_log,
            &self.features,
            Rc::clone(&self.response_headers_deps),
            Rc::clone(&self.clock),
        );
        let callback = self.io_callback();
        let rv = parser.send_request(
            &self.request_line,
            &self.request_headers,
            self.traffic_annotation,
            parser_response,
            callback,
        );
        self.http_stream_parser = Some(parser);
        rv
    }

    fn do_send_request_complete(&mut self, result: i32) -> i32 {
        self.pull_response();
        if result < 0 {
            return result;
        }
        self.next_state = State::ReadHeaders;
        OK
    }

    fn do_read_headers(&mut self) -> i32 {
        self.next_state = State::ReadHeadersComplete;
        let callback = self.io_callback();
        match self.http_stream_parser.as_mut() {
            Some(parser) => parser.read_response_headers(callback),
            None => ERR_UNEXPECTED,
        }
    }

    fn do_read_headers_complete(&mut self, result: i32) -> i32 {
        self.pull_response();
        if result < 0 {
            return result;
        }

        let Some(headers) = self.response.headers.clone() else {
            return ERR_UNEXPECTED;
        };
        // Require the "HTTP/1.x" status line for SSL CONNECT.
        if headers.get_http_version() < HttpVersion::new(1, 0) {
            return ERR_TUNNEL_CONNECTION_FAILED;
        }

        self.next_state = State::ProcessResponseHeaders;

        http_log_util::net_log_response_headers(
            &self.net_log,
            NetLogEventType::HttpTransactionReadTunnelResponseHeaders,
            &headers,
            split_auth_challenge,
        );

        OK
    }

    fn do_process_response_headers(&mut self) -> i32 {
        self.next_state = State::ProcessResponseHeadersComplete;

        let Some(delegate) = self.proxy_delegate.clone() else {
            return OK;
        };
        let Some(headers) = self.response.headers.clone() else {
            return ERR_UNEXPECTED;
        };
        let callback = self.io_callback();
        let rv = delegate.borrow_mut().on_tunnel_headers_received(
            &self.proxy_chain,
            self.proxy_chain_index,
            &headers,
            callback,
        );
        rv
    }

    fn do_process_response_headers_complete(&mut self, result: i32) -> i32 {
        debug_assert_ne!(ERR_IO_PENDING, result);
        if result != OK {
            return result;
        }

        self.next_state = State::ProcessResponseCode;
        OK
    }

    fn do_process_response_code(&mut self) -> i32 {
        let Some(headers) = self.response.headers.clone() else {
            return ERR_UNEXPECTED;
        };
        match headers.response_code() {
            200 => {
                let more_data = match self.http_stream_parser.as_ref() {
                    Some(parser) => parser.is_more_data_buffered(),
                    None => return ERR_UNEXPECTED,
                };
                if more_data {
                    // The proxy sent extraneous data after the headers.
                    return ERR_TUNNEL_CONNECTION_FAILED;
                }

                self.next_state = State::Done;
                OK
            }
            407 => {
                // The next state is intentionally not set, so it stays
                // STATE_NONE, as the C++ does.
                sanitize_proxy_auth(&mut self.response);
                self.publish_response();
                let Some(auth) = self.auth.clone() else {
                    return ERR_TUNNEL_CONNECTION_FAILED;
                };
                let mut auth = auth.borrow_mut();
                handle_proxy_auth_challenge(&mut *auth, &mut self.response, &self.net_log)
            }
            // Ignore the response to avoid letting the proxy impersonate the
            // target server. The bodies of 403, 404 and 501 responses are not
            // shown either.
            _ => ERR_TUNNEL_CONNECTION_FAILED,
        }
    }

    fn do_drain_body(&mut self) -> i32 {
        self.next_state = State::DrainBodyComplete;
        let Some(buf) = self.drain_buf.clone() else {
            return ERR_UNEXPECTED;
        };
        let callback = self.io_callback();
        match self.http_stream_parser.as_mut() {
            Some(parser) => parser.read_response_body(buf, DRAIN_BODY_BUFFER_SIZE, callback),
            None => ERR_UNEXPECTED,
        }
    }

    fn do_drain_body_complete(&mut self, result: i32) -> i32 {
        if result < 0 {
            return ERR_UNABLE_TO_REUSE_CONNECTION_FOR_PROXY_AUTH;
        }

        let complete = match self.http_stream_parser.as_ref() {
            Some(parser) => parser.is_response_body_complete(),
            None => return ERR_UNEXPECTED,
        };
        if !complete {
            // Keep draining.
            self.next_state = State::DrainBody;
            return OK;
        }

        self.did_drain_body_for_auth_restart()
    }

    /// `PrepareForAuthRestart()`.
    fn prepare_for_auth_restart(&mut self) -> i32 {
        let Some(headers) = self.response.headers.clone() else {
            return ERR_CONNECTION_RESET;
        };

        // If the connection can't be reused, return
        // ERR_UNABLE_TO_REUSE_CONNECTION_FOR_PROXY_AUTH. The request will be
        // retried at a higher layer.
        let can_find_end = match self.http_stream_parser.as_ref() {
            Some(parser) => parser.can_find_end_of_response(),
            None => return ERR_UNEXPECTED,
        };
        let connected = self.socket.borrow().is_connected();
        if !headers.is_keep_alive() || !can_find_end || !connected {
            self.socket.borrow_mut().disconnect();
            return ERR_UNABLE_TO_REUSE_CONNECTION_FOR_PROXY_AUTH;
        }

        // If the auth request had a body, need to drain it before reusing the
        // socket.
        let complete = match self.http_stream_parser.as_ref() {
            Some(parser) => parser.is_response_body_complete(),
            None => return ERR_UNEXPECTED,
        };
        if !complete {
            self.next_state = State::DrainBody;
            self.drain_buf = Some(Rc::new(IOBufferWithSize::new(
                DRAIN_BODY_BUFFER_SIZE as usize,
            )));
            return OK;
        }

        self.did_drain_body_for_auth_restart()
    }

    /// `DidDrainBodyForAuthRestart()`.
    fn did_drain_body_for_auth_restart(&mut self) -> i32 {
        // Can't reuse the socket if there's still unread data on it.
        if !self.socket.borrow().is_connected_and_idle() {
            return ERR_UNABLE_TO_REUSE_CONNECTION_FOR_PROXY_AUTH;
        }

        self.next_state = State::GenerateAuthToken;
        self.is_reused = true;

        // Reset the other member variables.
        self.drain_buf = None;
        self.parser_buf = None;
        self.parser_response = None;
        self.http_stream_parser = None;
        self.request_line.clear();
        self.request_headers.clear();
        self.authorization_headers.clear();
        self.proxy_delegate_headers.clear();
        self.response = HttpResponseInfo::default();
        OK
    }

    /// Copies the response of the tunnel into the response that the parser
    /// fills, so the parser sees the changes that the tunnel made.
    fn publish_response(&self) {
        if let Some(parser_response) = &self.parser_response {
            *parser_response.borrow_mut() = self.response.clone();
        }
    }

    /// Copies the response that the parser filled into the response of the
    /// tunnel.
    fn pull_response(&mut self) {
        if let Some(parser_response) = &self.parser_response {
            self.response = parser_response.borrow().clone();
        }
    }

    /// `CheckDone()`: whether the tunnel is established. While it is not, the
    /// body of the response must not be read.
    fn check_done(&self) -> bool {
        if self.next_state != State::Done {
            // We're trying to read the body of the response but we're still
            // trying to establish a tunnel through the proxy. The bytes must
            // not be read, since an active network attacker controls them. This
            // happens when the user cancels a 407 proxy auth prompt.
            debug_assert_eq!(
                Some(407),
                self.response.headers.as_ref().map(|h| h.response_code())
            );
            return false;
        }
        true
    }
}

impl Drop for HttpProxyClientSocket {
    /// `~HttpProxyClientSocket()`: calls `Disconnect()`. The socket is skipped
    /// if another holder is using it at that moment.
    fn drop(&mut self) {
        if let Ok(mut socket) = self.socket.try_borrow_mut() {
            socket.disconnect();
        }
        self.reset_states();
    }
}

/// The `https://` URL of the endpoint, as the C++ constructor builds it.
fn net_url(endpoint: &HostPortPair) -> GURL {
    url_parse_s1::gurl(&format!("https://{endpoint}"))
}

/// Splits one challenge for the NetLog, as `HttpAuthChallengeTokenizer` does in
/// `ShouldRedactChallenge()` and `ElideHeaderValueForNetLog()`.
fn split_auth_challenge(challenge: &[u8]) -> AuthChallengeParts {
    let tokenizer = HttpAuthChallengeTokenizer::new(challenge);
    let params = tokenizer.params();
    let params_range = if params.is_empty() {
        0..0
    } else {
        // The parameters are a part of the challenge, so the offset is the
        // difference of the two start addresses.
        let start = (params.as_ptr() as usize).saturating_sub(challenge.as_ptr() as usize);
        start..start + params.len()
    };
    AuthChallengeParts {
        challenge_text_has_comma: challenge.contains(&b','),
        auth_scheme: tokenizer.auth_scheme().to_vec(),
        params: params_range,
    }
}

impl Socket for HttpProxyClientSocket {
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
        callback: CompletionOnceCallback,
    ) -> i32 {
        debug_assert!(self.user_callback.is_none());
        if !self.check_done() {
            return ERR_TUNNEL_CONNECTION_FAILED;
        }
        self.socket.borrow_mut().read(buf, buf_len, callback)
    }

    fn read_if_ready(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        debug_assert!(self.user_callback.is_none());
        if !self.check_done() {
            return ERR_TUNNEL_CONNECTION_FAILED;
        }
        self.socket
            .borrow_mut()
            .read_if_ready(buf, buf_len, callback)
    }

    fn cancel_read_if_ready(&mut self) -> i32 {
        self.socket.borrow_mut().cancel_read_if_ready()
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32 {
        debug_assert_eq!(State::Done, self.next_state);
        debug_assert!(self.user_callback.is_none());
        self.socket
            .borrow_mut()
            .write(buf, buf_len, callback, traffic_annotation)
    }

    fn set_receive_buffer_size(&mut self, size: i32) -> i32 {
        self.socket.borrow_mut().set_receive_buffer_size(size)
    }

    fn set_send_buffer_size(&mut self, size: i32) -> i32 {
        self.socket.borrow_mut().set_send_buffer_size(size)
    }
}

impl StreamSocket for HttpProxyClientSocket {
    /// The tunnel does not use the before-connect callback, so the callback is
    /// dropped and never run.
    fn set_before_connect_callback(&mut self, _before_connect_callback: BeforeConnectCallback) {}

    fn connect(&mut self, callback: CompletionOnceCallback) -> i32 {
        debug_assert!(self.user_callback.is_none());

        if self.next_state == State::Done {
            return OK;
        }

        debug_assert_eq!(State::None, self.next_state);
        self.next_state = State::GenerateAuthToken;

        let rv = self.do_loop(OK);
        if rv == ERR_IO_PENDING {
            self.user_callback = Some(callback);
        }
        rv
    }

    fn disconnect(&mut self) {
        self.socket.borrow_mut().disconnect();

        // Reset other states to make sure they aren't mistakenly used later.
        // These are the states initialized by Connect().
        self.reset_states();
    }

    fn is_connected(&self) -> bool {
        self.next_state == State::Done && self.socket.borrow().is_connected()
    }

    fn is_connected_and_idle(&self) -> bool {
        self.next_state == State::Done && self.socket.borrow().is_connected_and_idle()
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        self.socket.borrow().get_peer_address()
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        self.socket.borrow().get_local_address()
    }

    fn net_log(&self) -> &NetLogWithSource<'_> {
        &self.net_log
    }

    fn was_ever_used(&self) -> bool {
        self.socket.borrow().was_ever_used()
    }

    /// The tunnel is to the origin, not to the proxy, so the protocol of the
    /// socket to the proxy is not reported.
    fn get_negotiated_protocol(&self) -> NextProto {
        NextProto::ProtoUnknown
    }

    /// The tunnel reports no SSL information: the socket to the proxy may use
    /// TLS, but this object is the tunnelled TCP connection to the origin.
    fn get_ssl_info(&self) -> Option<SSLInfo> {
        None
    }

    fn get_total_received_bytes(&self) -> i64 {
        self.socket.borrow().get_total_received_bytes()
    }

    fn apply_socket_tag(&mut self, tag: &SocketTag) {
        self.socket.borrow_mut().apply_socket_tag(tag);
    }
}

impl ProxyClientSocket for HttpProxyClientSocket {
    fn get_connect_response_info(&self) -> Option<&HttpResponseInfo> {
        self.response.headers.as_ref().map(|_| &self.response)
    }

    fn get_auth_controller(&self) -> Option<Rc<RefCell<dyn ProxyAuthController>>> {
        let auth: Rc<RefCell<dyn ProxyAuthController>> = self.auth.clone()?;
        Some(auth)
    }

    fn restart_with_auth(&mut self, callback: CompletionOnceCallback) -> i32 {
        HttpProxyClientSocket::restart_with_auth(self, callback)
    }
}

#[cfg(test)]
#[path = "http_proxy_client_socket_tests.rs"]
mod tests;
