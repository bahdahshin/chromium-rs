// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_event_interface.h`: the events of a
//! WebSocket channel, which the channel reports to its embedder.

use std::rc::Rc;

use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::auth::{AuthChallengeInfo, AuthCredentials};
use net_cert_s2::websocket_handshake_request_info::WebSocketHandshakeRequestInfo;
use net_cert_s2::websocket_handshake_response_info::WebSocketHandshakeResponseInfo;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s8::transport_info::TransportInfo;
use net_ssl_s1::ssl_info::SSLInfo;
use net_url_request_s3::url_request_job::URLRequest;
use url_s2::gurl::GURL;

/// `WebSocketEventInterface::WebSocketMessageType`.
pub type WebSocketMessageType = i32;

/// The callback of `OnAuthRequired`, which gets the credentials, or `None`.
pub type AuthCredentialsCallback = Box<dyn for<'a> FnOnce(Option<&'a AuthCredentials>)>;

/// `WebSocketEventInterface::SSLErrorCallbacks`: the answers to an SSL
/// certificate error. They must not be used after the channel is destroyed.
pub trait SSLErrorCallbacks {
    /// `CancelSSLRequest(error, ssl_info)`: cancels the connection because of
    /// the error.
    fn cancel_ssl_request(&mut self, error: i32, ssl_info: Option<&SSLInfo>);

    /// `ContinueSSLRequest()`: continues the connection despite the error.
    fn continue_ssl_request(&mut self);
}

/// `WebSocketEventInterface`: the events of a WebSocket channel.
pub trait WebSocketEventInterface {
    /// `OnCreateURLRequest(request)`: the URLRequest for the handshake is made.
    fn on_create_url_request(&mut self, request: &mut dyn URLRequest);

    /// `OnURLRequestConnected(request, info, callback)`: the URLRequest for the
    /// handshake is connected. The returned net error is the result. The
    /// callback may be called later.
    fn on_url_request_connected(
        &mut self,
        request: &mut dyn URLRequest,
        info: &TransportInfo,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `OnAddChannelResponse(response, selected_subprotocol, extensions)`: a
    /// response to the handshake was received from the server.
    fn on_add_channel_response(
        &mut self,
        response: Box<WebSocketHandshakeResponseInfo>,
        selected_subprotocol: &str,
        extensions: &str,
    );

    /// `OnDataFrame(fin, type, payload)`: a data frame was received, and must
    /// be forwarded to the renderer. The payload is valid until the channel is
    /// valid and no further frames are read from it.
    fn on_data_frame(&mut self, fin: bool, message_type: WebSocketMessageType, payload: &[u8]);

    /// `HasPendingDataFrames()`: true if the data pipe is full, because the
    /// renderer has not read it. The network must not be read until then.
    fn has_pending_data_frames(&mut self) -> bool;

    /// `OnSendDataFrameDone()`: a frame passed to `SendFrame` was given to the
    /// OS. It is called once for each such call.
    fn on_send_data_frame_done(&mut self);

    /// `OnClosingHandshake()`: the server started the closing handshake. No
    /// more messages may be sent. `on_drop_channel` follows when it is done.
    fn on_closing_handshake(&mut self);

    /// `OnDropChannel(was_clean, code, reason)`: the channel was dropped, by a
    /// close, a network error or a protocol error. `was_clean` is true if the
    /// closing handshake completed. The channel is not used after this. Both
    /// the code and the reason are passed to JavaScript, so they must not tell
    /// an attacker about the network.
    fn on_drop_channel(&mut self, was_clean: bool, code: u16, reason: &str);

    /// `OnFailChannel(message, net_error, response_code)`: the browser failed
    /// the channel, as the spec says. `message` is for people, and may be
    /// empty. `response_code` is the HTTP status that caused the failure, if
    /// the attempt got that far. The channel is not used after this.
    fn on_fail_channel(&mut self, message: &str, net_error: i32, response_code: Option<i32>);

    /// `OnStartOpeningHandshake(request)`: the opening handshake started.
    fn on_start_opening_handshake(&mut self, request: Box<WebSocketHandshakeRequestInfo>);

    /// `OnSSLCertificateError(ssl_error_callbacks, url, net_error, ssl_info,
    /// fatal)`: an SSL certificate error happened during the handshake. The
    /// implementation must call one of the callbacks, later if it needs to.
    fn on_ssl_certificate_error(
        &mut self,
        ssl_error_callbacks: Box<dyn SSLErrorCallbacks>,
        url: &GURL,
        net_error: i32,
        ssl_info: &SSLInfo,
        fatal: bool,
    );

    /// `OnAuthRequired(auth_info, response_headers, socket_address, callback,
    /// credentials)`: authentication is needed. It returns a net error. When it
    /// returns `ERR_IO_PENDING`, the handshake waits for `callback`, which
    /// resumes it, and may be called during the handshake.
    ///
    /// The implementation may change `credentials` (in the sync case) or call
    /// `callback` with the new credentials (in the async case). `None` cancels
    /// the authentication. Otherwise the handshake is retried with the
    /// credentials.
    fn on_auth_required(
        &mut self,
        auth_info: &AuthChallengeInfo,
        response_headers: Rc<HttpResponseHeaders>,
        socket_address: &IPEndPoint,
        callback: AuthCredentialsCallback,
        credentials: &mut Option<AuthCredentials>,
    ) -> i32;
}
