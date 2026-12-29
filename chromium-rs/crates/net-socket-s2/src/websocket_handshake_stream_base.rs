// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_handshake_stream_base.{h,cc}`.
//!
//! The C++ class is an abstract base of the WebSocket handshake streams. The
//! trait [`WebSocketHandshakeStreamBase`] holds its pure virtual methods. Its
//! static helpers are free functions of this module, with the C++ names in
//! snake case. The HTTP stream that the C++ class derives from
//! (`net/http/http_stream.h`) is in no crate, so the trait does not inherit
//! from one.

use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use net_cert_s2::websocket_handshake_constants::{
    SEC_WEBSOCKET_EXTENSIONS, SEC_WEBSOCKET_PROTOCOL,
};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s4::http_raw_request_headers::RequestHeadersCallback;
use net_http_s8::websocket_endpoint_lock_manager::WebSocketEndpointLockManager;
use net_nqe_s1::client_socket_handle::ClientSocketHandle;
use websocket_frames::deflate_parameters::{DeflateParametersError, WebSocketDeflateParameters};
use websocket_frames::extension::WebSocketExtension;
use websocket_frames::extension_parser::parse_websocket_extensions;

/// `Net.WebSocket.HandshakeResult2`, the histogram of [`HandshakeResult`].
pub const HANDSHAKE_RESULT_HISTOGRAM: &str = "Net.WebSocket.HandshakeResult2";

/// `Net.WebSocket.ProtocolHeaderSize`, the size of the protocol header.
pub const PROTOCOL_HEADER_SIZE_HISTOGRAM: &str = "Net.WebSocket.ProtocolHeaderSize";

/// `WebSocketHandshakeStreamBase::HandshakeResult`. The values match the
/// histogram `Net.WebSocket.HandshakeResult2`. Do not change or reuse them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HandshakeResult {
    /// Handshake not completed via Upgrade over HTTP/1 connection.
    Incomplete = 0,
    /// Server responded to Upgrade request with invalid status.
    InvalidStatus = 1,
    /// Server responded to Upgrade request with empty response.
    EmptyResponse = 2,
    /// Server responded to Upgrade request with 101 status but there was some
    /// other network error.
    FailedSwitchingProtocols = 3,
    /// Server responded to Upgrade request with invalid Upgrade header.
    FailedUpgrade = 4,
    /// Server responded to Upgrade request with invalid Sec-WebSocket-Accept
    /// header.
    FailedAccept = 5,
    /// Server responded to Upgrade request with invalid Connection header.
    FailedConnection = 6,
    /// Server responded to Upgrade request with invalid Sec-WebSocket-Protocol
    /// header.
    FailedSubproto = 7,
    /// Server responded to Upgrade request with invalid Sec-WebSocket-Extensions
    /// header.
    FailedExtensions = 8,
    /// Upgrade request failed due to other network error.
    Failed = 9,
    /// Connected via Upgrade over HTTP/1 connection.
    Connected = 10,
    /// Handshake not completed over an HTTP/2 connection.
    Http2Incomplete = 11,
    /// Server responded to WebSocket request over an HTTP/2 connection with
    /// invalid status code.
    Http2InvalidStatus = 12,
    /// Server responded to WebSocket request over an HTTP/2 connection with
    /// invalid sec-websocket-protocol header.
    Http2FailedSubproto = 13,
    /// Server responded to WebSocket request over an HTTP/2 connection with
    /// invalid sec-websocket-extensions header.
    Http2FailedExtensions = 14,
    /// WebSocket request over an HTTP/2 connection failed with some other error.
    Http2Failed = 15,
    /// Connected over an HTTP/2 connection.
    Http2Connected = 16,
    /// Handshake not completed over an HTTP/3 connection.
    Http3Incomplete = 17,
    /// Server responded to WebSocket request over an HTTP/3 connection with
    /// invalid status code.
    Http3InvalidStatus = 18,
    /// Server responded to WebSocket request over an HTTP/3 connection with
    /// invalid sec-websocket-protocol header.
    Http3FailedSubproto = 19,
    /// Server responded to WebSocket request over an HTTP/3 connection with
    /// invalid sec-websocket-extensions header.
    Http3FailedExtensions = 20,
    /// WebSocket request over an HTTP/3 connection failed with some other error.
    Http3Failed = 21,
    /// Connected over an HTTP/3 connection.
    Http3Connected = 22,
}

/// `HandshakeResult::NUM_HANDSHAKE_RESULT_TYPES`: the number of results, which
/// is also the boundary of the histogram.
pub const NUM_HANDSHAKE_RESULT_TYPES: i32 = 23;

/// The methods of `WebSocketHandshakeStreamBase` that the implementations
/// provide. The C++ class derives from `HttpStream`, which is in no crate.
pub trait WebSocketHandshakeStreamBase {
    /// The WebSocket stream that [`upgrade`](Self::upgrade) returns. Its class
    /// (`net/websockets/websocket_stream.h`) is in no crate.
    type WebSocketStream: ?Sized;

    /// `Upgrade()`: after the handshake has completed, makes the WebSocket
    /// stream. The stream cannot be used again after this call, and the
    /// consumed box makes that so.
    fn upgrade(self: Box<Self>) -> Box<Self::WebSocketStream>;

    /// `CanReadFromStream()`: true if a read from the stream will succeed. This
    /// is true even at end of file.
    fn can_read_from_stream(&self) -> bool;

    /// `SetRequestHeadersCallback()`. The C++ override does nothing, so the
    /// default does nothing too.
    fn set_request_headers_callback(&mut self, _callback: RequestHeadersCallback) {}

    /// `GetWeakPtr()`. The C++ weak pointer is to the base class, and is
    /// invalidated when the derived object is destroyed. Here the object must
    /// be held by an `Rc`, and the weak pointer is `Rc::downgrade` of it. It
    /// has the type of the implementation, which the C++ base pointer upcasts
    /// to. The C++ method is not virtual in use, so this is an associated
    /// function.
    fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self>
    where
        Self: Sized,
    {
        Rc::downgrade(this)
    }
}

/// `WebSocketHandshakeStreamBase::CreateHelper`: makes the handshake stream of
/// a WebSocket connection, once the connection is made. The C++ class is
/// stored as user data of the request. Here the caller owns it.
pub trait WebSocketHandshakeStreamCreateHelper {
    /// The handshake stream type that the helper makes.
    type Stream: WebSocketHandshakeStreamBase;
    /// `SpdySession`, which is in no crate.
    type SpdySession: ?Sized;
    /// `QuicChromiumClientSession::Handle`, which is in no crate.
    type QuicSession;

    /// `CreateBasicStream`: called after the connection is made, but before any
    /// handshake data. It can be called again when HTTP authentication is
    /// needed.
    fn create_basic_stream(
        &mut self,
        connection: Box<ClientSocketHandle>,
        using_proxy: bool,
        websocket_endpoint_lock_manager: Option<&mut WebSocketEndpointLockManager>,
    ) -> Box<Self::Stream>;

    /// `CreateHttp2Stream`: called after the HTTP/2 connection is made, but
    /// before the stream is opened. It is called at most once.
    fn create_http2_stream(
        &mut self,
        session: Weak<Self::SpdySession>,
        dns_aliases: BTreeSet<String>,
    ) -> Box<Self::Stream>;

    /// `CreateHttp3Stream`: called after the HTTP/3 connection is made, but
    /// before the stream is opened. It is called at most once.
    fn create_http3_stream(
        &mut self,
        session: Box<Self::QuicSession>,
        dns_aliases: BTreeSet<String>,
    ) -> Box<Self::Stream>;
}

/// `WebSocketHandshakeStreamBase::WebSocketExtensionParams`: the extensions
/// that the server accepted.
#[derive(Debug, Default)]
pub struct WebSocketExtensionParams {
    /// True if `permessage-deflate` was accepted.
    pub deflate_enabled: bool,
    /// The parameters of `permessage-deflate`. They are read only when
    /// [`WebSocketExtensionParams::deflate_enabled`] is true.
    pub deflate_parameters: WebSocketDeflateParameters,
}

/// `MultipleHeaderValuesMessage`: the failure message for a header that
/// appears more than once.
pub fn multiple_header_values_message(header_name: &str) -> String {
    format!("'{header_name}' header must not appear more than once in a response")
}

/// `AddVectorHeaderIfNonEmpty`: sets `name` to the values joined with ", ".
/// Returns the size of the joined value, or 0 if there is no value.
fn add_vector_header_if_non_empty(
    name: &str,
    value: &[String],
    headers: &mut HttpRequestHeaders,
) -> usize {
    if value.is_empty() {
        return 0;
    }
    let joined = value.join(", ");
    let size = joined.len();
    headers.set_header(name.as_bytes(), joined.as_bytes());
    size
}

/// `AddVectorHeaders`: adds the `Sec-WebSocket-Extensions` and
/// `Sec-WebSocket-Protocol` headers. The size of the protocol header is
/// recorded in `histograms`, since the C++ records it in the global UMA.
pub fn add_vector_headers(
    extensions: &[String],
    protocols: &[String],
    headers: &mut HttpRequestHeaders,
    histograms: &Histograms,
) {
    add_vector_header_if_non_empty(SEC_WEBSOCKET_EXTENSIONS, extensions, headers);
    let protocol_header_size =
        add_vector_header_if_non_empty(SEC_WEBSOCKET_PROTOCOL, protocols, headers);
    histograms.record(
        PROTOCOL_HEADER_SIZE_HISTOGRAM,
        i64::try_from(protocol_header_size).unwrap_or(i64::MAX),
    );
}

/// `ValidateSubProtocol`: checks the `Sec-WebSocket-Protocol` header of the
/// response against the requested protocols. On success `sub_protocol` is the
/// accepted protocol, or empty if none was requested. On failure
/// `failure_message` says why.
pub fn validate_sub_protocol(
    headers: &HttpResponseHeaders,
    requested_sub_protocols: &[String],
    sub_protocol: &mut Vec<u8>,
    failure_message: &mut Vec<u8>,
) -> bool {
    let mut iter = 0usize;
    let mut value: Option<Vec<u8>> = None;
    while let Some(maybe_value) =
        headers.enumerate_header(Some(&mut iter), SEC_WEBSOCKET_PROTOCOL.as_bytes())
    {
        if value.is_some() {
            *failure_message = multiple_header_values_message(SEC_WEBSOCKET_PROTOCOL).into_bytes();
            return false;
        }
        if requested_sub_protocols.is_empty() {
            *failure_message = [
                b"Response must not include 'Sec-WebSocket-Protocol' header if not present in request: "
                    .as_slice(),
                maybe_value,
            ]
            .concat();
            return false;
        }
        if !requested_sub_protocols
            .iter()
            .any(|requested| requested.as_bytes() == maybe_value)
        {
            *failure_message = [
                b"'Sec-WebSocket-Protocol' header value '".as_slice(),
                maybe_value,
                b"' in response does not match any of sent values".as_slice(),
            ]
            .concat();
            return false;
        }
        value = Some(maybe_value.to_vec());
    }

    if !requested_sub_protocols.is_empty() && value.is_none() {
        *failure_message =
            b"Sent non-empty 'Sec-WebSocket-Protocol' header but no response was received".to_vec();
        return false;
    }
    match value {
        Some(value) => *sub_protocol = value,
        None => sub_protocol.clear(),
    }
    true
}

/// Reads and checks `permessage-deflate` as a response, as the C++
/// `Initialize` followed by `IsValidAsResponse` does.
fn read_deflate_response(
    extension: &WebSocketExtension,
) -> Result<WebSocketDeflateParameters, DeflateParametersError> {
    let parameters = WebSocketDeflateParameters::from_extension(extension)?;
    parameters.is_valid_as_response()?;
    Ok(parameters)
}

/// `ValidateExtensions`: checks the `Sec-WebSocket-Extensions` header of the
/// response. Only `permessage-deflate` is supported, and at most once. On
/// success `accepted_extensions_descriptor` is the accepted header value. On
/// failure `failure_message` says why, and `params` is not changed.
pub fn validate_extensions(
    headers: &HttpResponseHeaders,
    accepted_extensions_descriptor: &mut Vec<u8>,
    failure_message: &mut Vec<u8>,
    params: &mut WebSocketExtensionParams,
) -> bool {
    let mut iter = 0usize;
    let mut header_values: Vec<Vec<u8>> = Vec::new();
    // Only one `permessage-deflate` is allowed. The generalisation to more
    // extensions is left for the day that one is added.
    let mut seen_permessage_deflate = false;
    let mut deflate_parameters = None;
    while let Some(header_value) =
        headers.enumerate_header(Some(&mut iter), SEC_WEBSOCKET_EXTENSIONS.as_bytes())
    {
        let extensions = parse_websocket_extensions(header_value);
        if extensions.is_empty() {
            *failure_message = [
                b"'Sec-WebSocket-Extensions' header value is rejected by the parser: ".as_slice(),
                header_value,
            ]
            .concat();
            return false;
        }

        for extension in &extensions {
            if extension.name() == "permessage-deflate" {
                if seen_permessage_deflate {
                    *failure_message = b"Received duplicate permessage-deflate response".to_vec();
                    return false;
                }
                seen_permessage_deflate = true;
                match read_deflate_response(extension) {
                    Ok(parameters) => deflate_parameters = Some(parameters),
                    Err(error) => {
                        *failure_message =
                            format!("Error in permessage-deflate: {error}").into_bytes();
                        return false;
                    }
                }
                // The request offers parameters that every valid response is
                // compatible with, so the response is not checked against it.
                header_values.push(header_value.to_vec());
            } else {
                *failure_message = [
                    b"Found an unsupported extension '".as_slice(),
                    extension.name().as_bytes(),
                    b"' in 'Sec-WebSocket-Extensions' header".as_slice(),
                ]
                .concat();
                return false;
            }
        }
    }
    *accepted_extensions_descriptor = header_values.join(&b", "[..]);
    if let Some(parameters) = deflate_parameters {
        params.deflate_parameters = parameters;
    }
    params.deflate_enabled = seen_permessage_deflate;
    true
}

/// `RecordHandshakeResult`: records the result in
/// `Net.WebSocket.HandshakeResult2`, in `histograms`.
pub fn record_handshake_result(histograms: &Histograms, result: HandshakeResult) {
    histograms.record(HANDSHAKE_RESULT_HISTOGRAM, i64::from(result as i32));
}

#[cfg(test)]
mod tests {
    use chromium_base::time::Time;
    use net_http_s1::http_response_headers::ResponseHeadersDeps;
    use net_http_s1::http_status_code::HttpStatusCode;

    use super::*;

    /// The dependencies of the response headers that these tests do not use:
    /// no date and no MIME type is parsed.
    struct TestDeps;

    impl ResponseHeadersDeps for TestDeps {
        fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }
        fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }
        fn parse_content_type(
            &self,
            _value: &[u8],
            _mime_type: &mut Vec<u8>,
            _charset: &mut Vec<u8>,
            _had_charset: &mut bool,
        ) {
        }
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
    }

    /// A response with the header lines of `text`, one per line.
    fn response(text: &str) -> HttpResponseHeaders {
        let mut raw: Vec<u8> = text
            .bytes()
            .map(|b| if b == b'\n' { 0 } else { b })
            .collect();
        raw.push(0);
        HttpResponseHeaders::new(&TestDeps, &raw)
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    /// A handshake stream that records whether its weak pointer is alive.
    struct FakeStream {
        readable: bool,
    }

    impl WebSocketHandshakeStreamBase for FakeStream {
        type WebSocketStream = u8;

        fn upgrade(self: Box<Self>) -> Box<u8> {
            Box::new(7)
        }

        fn can_read_from_stream(&self) -> bool {
            self.readable
        }
    }

    #[test]
    fn get_weak_ptr_is_invalid_once_the_stream_is_dropped() {
        let stream = Rc::new(FakeStream { readable: true });
        let weak = <FakeStream as WebSocketHandshakeStreamBase>::get_weak_ptr(&stream);
        let alive = weak.upgrade().expect("the stream is alive");
        assert!(alive.can_read_from_stream());
        drop(alive);
        drop(stream);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn upgrade_consumes_the_stream_and_returns_the_websocket_stream() {
        let stream: Box<FakeStream> = Box::new(FakeStream { readable: false });
        assert_eq!(*stream.upgrade(), 7);
    }

    #[test]
    fn enum_values_match_the_histogram() {
        assert_eq!(HandshakeResult::Incomplete as i32, 0);
        assert_eq!(HandshakeResult::Failed as i32, 9);
        assert_eq!(HandshakeResult::Connected as i32, 10);
        assert_eq!(HandshakeResult::Http2Incomplete as i32, 11);
        assert_eq!(HandshakeResult::Http3Connected as i32, 22);
        assert_eq!(NUM_HANDSHAKE_RESULT_TYPES, 23);
    }

    #[test]
    fn multiple_header_values_message_names_the_header() {
        assert_eq!(
            multiple_header_values_message("Sec-WebSocket-Protocol"),
            "'Sec-WebSocket-Protocol' header must not appear more than once in a response"
        );
    }

    #[test]
    fn record_handshake_result_records_the_value() {
        let histograms = Histograms::default();
        record_handshake_result(&histograms, HandshakeResult::Connected);
        record_handshake_result(&histograms, HandshakeResult::Http3Failed);
        assert_eq!(histograms.samples(HANDSHAKE_RESULT_HISTOGRAM), [10, 21]);
    }

    #[test]
    fn add_vector_headers_joins_the_values_and_records_the_protocol_size() {
        let histograms = Histograms::default();
        let mut headers = HttpRequestHeaders::new();
        add_vector_headers(
            &strings(&["permessage-deflate; client_max_window_bits", "x-test"]),
            &strings(&["chat", "superchat"]),
            &mut headers,
            &histograms,
        );
        assert_eq!(
            headers.get_header(b"Sec-WebSocket-Extensions"),
            Some(b"permessage-deflate; client_max_window_bits, x-test".to_vec())
        );
        assert_eq!(
            headers.get_header(b"Sec-WebSocket-Protocol"),
            Some(b"chat, superchat".to_vec())
        );
        // "chat, superchat" is 15 bytes long.
        assert_eq!(histograms.samples(PROTOCOL_HEADER_SIZE_HISTOGRAM), [15]);
    }

    #[test]
    fn add_vector_headers_adds_nothing_for_empty_lists() {
        let histograms = Histograms::default();
        let mut headers = HttpRequestHeaders::new();
        add_vector_headers(&[], &[], &mut headers, &histograms);
        assert_eq!(headers.get_header(b"Sec-WebSocket-Extensions"), None);
        assert_eq!(headers.get_header(b"Sec-WebSocket-Protocol"), None);
        assert_eq!(histograms.samples(PROTOCOL_HEADER_SIZE_HISTOGRAM), [0]);
    }

    /// Runs `validate_sub_protocol` and returns its result, sub-protocol and
    /// failure message.
    fn sub_protocol(text: &str, requested: &[&str]) -> (bool, Vec<u8>, String) {
        let mut sub = Vec::new();
        let mut failure = Vec::new();
        let ok =
            validate_sub_protocol(&response(text), &strings(requested), &mut sub, &mut failure);
        (ok, sub, String::from_utf8(failure).unwrap_or_default())
    }

    #[test]
    fn sub_protocol_absent_and_none_requested_is_accepted() {
        let (ok, sub, _) = sub_protocol("HTTP/1.1 101 Switching Protocols\n", &[]);
        assert!(ok);
        assert!(sub.is_empty());
    }

    #[test]
    fn sub_protocol_in_response_but_none_requested_is_refused() {
        let (ok, _, failure) = sub_protocol(
            "HTTP/1.1 101 Switching Protocols\nSec-WebSocket-Protocol: chat\n",
            &[],
        );
        assert!(!ok);
        assert_eq!(
            failure,
            "Response must not include 'Sec-WebSocket-Protocol' header if not present in request: chat"
        );
    }

    #[test]
    fn sub_protocol_that_was_requested_is_accepted() {
        let (ok, sub, _) = sub_protocol(
            "HTTP/1.1 101 Switching Protocols\nSec-WebSocket-Protocol: superchat\n",
            &["chat", "superchat"],
        );
        assert!(ok);
        assert_eq!(sub, b"superchat");
    }

    #[test]
    fn sub_protocol_not_requested_is_refused() {
        let (ok, _, failure) = sub_protocol(
            "HTTP/1.1 101 Switching Protocols\nSec-WebSocket-Protocol: other\n",
            &["chat"],
        );
        assert!(!ok);
        assert_eq!(
            failure,
            "'Sec-WebSocket-Protocol' header value 'other' in response does not match any of sent values"
        );
    }

    #[test]
    fn sub_protocol_missing_when_requested_is_refused() {
        let (ok, _, failure) = sub_protocol("HTTP/1.1 101 Switching Protocols\n", &["chat"]);
        assert!(!ok);
        assert_eq!(
            failure,
            "Sent non-empty 'Sec-WebSocket-Protocol' header but no response was received"
        );
    }

    #[test]
    fn two_sub_protocol_headers_are_refused() {
        let (ok, _, failure) = sub_protocol(
            "HTTP/1.1 101 Switching Protocols\nSec-WebSocket-Protocol: chat\nSec-WebSocket-Protocol: chat\n",
            &["chat"],
        );
        assert!(!ok);
        assert_eq!(
            failure,
            multiple_header_values_message("Sec-WebSocket-Protocol")
        );
    }

    /// Runs `validate_extensions` and returns its result, descriptor, failure
    /// message and parameters.
    fn extensions(text: &str) -> (bool, Vec<u8>, String, WebSocketExtensionParams) {
        let mut descriptor = Vec::new();
        let mut failure = Vec::new();
        let mut params = WebSocketExtensionParams::default();
        let ok = validate_extensions(&response(text), &mut descriptor, &mut failure, &mut params);
        (
            ok,
            descriptor,
            String::from_utf8(failure).unwrap_or_default(),
            params,
        )
    }

    #[test]
    fn no_extension_header_is_accepted_without_deflate() {
        let (ok, descriptor, _, params) = extensions("HTTP/1.1 101 Switching Protocols\n");
        assert!(ok);
        assert!(descriptor.is_empty());
        assert!(!params.deflate_enabled);
    }

    #[test]
    fn permessage_deflate_is_accepted_and_enabled() {
        let (ok, descriptor, _, params) = extensions(
            "HTTP/1.1 101 Switching Protocols\nSec-WebSocket-Extensions: permessage-deflate\n",
        );
        assert!(ok);
        assert_eq!(descriptor, b"permessage-deflate");
        assert!(params.deflate_enabled);
    }

    #[test]
    fn a_second_permessage_deflate_is_refused() {
        let (ok, _, failure, _) = extensions(
            "HTTP/1.1 101 Switching Protocols\nSec-WebSocket-Extensions: permessage-deflate\nSec-WebSocket-Extensions: permessage-deflate\n",
        );
        assert!(!ok);
        assert_eq!(failure, "Received duplicate permessage-deflate response");
    }

    #[test]
    fn an_unknown_extension_is_refused() {
        let (ok, _, failure, _) =
            extensions("HTTP/1.1 101 Switching Protocols\nSec-WebSocket-Extensions: x-unknown\n");
        assert!(!ok);
        assert_eq!(
            failure,
            "Found an unsupported extension 'x-unknown' in 'Sec-WebSocket-Extensions' header"
        );
    }

    #[test]
    fn a_bad_permessage_deflate_parameter_is_refused_with_the_prefix() {
        let (ok, _, failure, _) = extensions(
            "HTTP/1.1 101 Switching Protocols\nSec-WebSocket-Extensions: permessage-deflate; server_no_context_takeover=1\n",
        );
        assert!(!ok);
        assert!(
            failure.starts_with("Error in permessage-deflate: "),
            "unexpected message: {failure}"
        );
    }
}
