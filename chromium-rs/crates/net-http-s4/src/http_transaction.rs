// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_transaction.{h,cc}`.
//!
//! `HttpTransaction` is an interface with only pure virtual methods, so it
//! is a trait. The two non-pure methods are default methods that do nothing,
//! as in C++.

use std::rc::Rc;
use std::sync::Arc;

use net_base_s1::net_error_details::NetErrorDetails;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::load_timing_info::LoadTimingInfo;
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::load_states::LoadState;
use net_base_s4::auth::AuthCredentials;
use net_base_s4::io_buffer::IOBuffer;
use net_base_s4::load_timing_internal_info::LoadTimingInternalInfo;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_socket_s1::connection_attempts::ConnectionAttempts;
use net_ssl_s1::x509_certificate::X509Certificate;

use crate::external::{SSLPrivateKey, TransportInfo, WebSocketHandshakeStreamCreateHelper};
use crate::http_raw_request_headers::RequestHeadersCallback;
use crate::http_request_info::HttpRequestInfo;
use crate::http_response_info::HttpResponseInfo;

/// `HttpTransaction::ConnectedCallback`: called with the transport information
/// and a completion callback. The result is an error code.
pub type ConnectedCallback = Arc<dyn Fn(&dyn TransportInfo, CompletionOnceCallback) -> i32>;

/// `ResponseHeadersCallback` (`net/http/http_response_headers.h`).
pub use net_http_s1::http_response_headers::ResponseHeadersCallback;

/// `net::HttpTransaction`: one HTTP request and its response.
pub trait HttpTransaction {
    /// `Start`.
    fn start(
        &mut self,
        request_info: &HttpRequestInfo,
        callback: CompletionOnceCallback,
        net_log: &NetLogWithSource<'_>,
    ) -> i32;

    /// `RestartIgnoringLastError`.
    fn restart_ignoring_last_error(&mut self, callback: CompletionOnceCallback) -> i32;

    /// `RestartWithCertificate`.
    fn restart_with_certificate(
        &mut self,
        client_cert: Option<Arc<dyn X509Certificate>>,
        client_private_key: Option<Arc<dyn SSLPrivateKey>>,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `RestartWithAuth`.
    fn restart_with_auth(
        &mut self,
        credentials: &AuthCredentials,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `IsReadyToRestartForAuth`.
    fn is_ready_to_restart_for_auth(&mut self) -> bool;

    /// `Read`: reads at most `buf_len` bytes into `buf`.
    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `StopCaching`.
    fn stop_caching(&mut self);

    /// `GetTotalReceivedBytes`, in bytes (`base::ByteSize` in C++).
    fn get_total_received_bytes(&self) -> i64;

    /// `GetTotalSentBytes`, in bytes (`base::ByteSize` in C++).
    fn get_total_sent_bytes(&self) -> i64;

    /// `GetReceivedBodyBytes`, in bytes (`base::ByteSize` in C++).
    fn get_received_body_bytes(&self) -> i64;

    /// `DoneReading`.
    fn done_reading(&mut self);

    /// `GetResponseInfo`. `None` where C++ returns a null pointer.
    fn get_response_info(&self) -> Option<&HttpResponseInfo>;

    /// `GetLoadState`.
    fn get_load_state(&self) -> LoadState;

    /// `GetLoadTimingInfo`. Returns false if there is no timing information.
    fn get_load_timing_info(&self, load_timing_info: &mut LoadTimingInfo) -> bool;

    /// `PopulateLoadTimingInternalInfo`.
    fn populate_load_timing_internal_info(
        &self,
        load_timing_internal_info: &mut LoadTimingInternalInfo,
    );

    /// `GetRemoteEndpoint`. Returns false if there is no endpoint.
    fn get_remote_endpoint(&self, endpoint: &mut IPEndPoint) -> bool;

    /// `PopulateNetErrorDetails`.
    fn populate_net_error_details(&self, details: &mut NetErrorDetails);

    /// `SetPriority`.
    fn set_priority(&mut self, priority: RequestPriority);

    /// `SetWebSocketHandshakeStreamCreateHelper`. The helper is not owned by
    /// the transaction.
    fn set_web_socket_handshake_stream_create_helper(
        &mut self,
        create_helper: Option<&dyn WebSocketHandshakeStreamCreateHelper>,
    );

    /// `SetConnectedCallback`.
    fn set_connected_callback(&mut self, callback: ConnectedCallback);

    /// `SetRequestHeadersCallback`.
    fn set_request_headers_callback(&mut self, callback: RequestHeadersCallback);

    /// `SetEarlyResponseHeadersCallback`.
    fn set_early_response_headers_callback(&mut self, callback: ResponseHeadersCallback);

    /// `SetResponseHeadersCallback`.
    fn set_response_headers_callback(&mut self, callback: ResponseHeadersCallback);

    /// `SetModifyRequestHeadersCallback`.
    fn set_modify_request_headers_callback(
        &mut self,
        callback: Arc<dyn Fn(&mut HttpRequestHeaders)>,
    );

    /// `SetIsSharedDictionaryReadAllowedCallback`.
    fn set_is_shared_dictionary_read_allowed_callback(&mut self, callback: Arc<dyn Fn() -> bool>);

    /// `DeferNetworkErrorLoggingForBodyDecoding`. Does nothing by default.
    fn defer_network_error_logging_for_body_decoding(&mut self) {}

    /// `CompleteNetworkErrorLoggingForBodyDecoding`. Does nothing by default.
    fn complete_network_error_logging_for_body_decoding(&mut self, _result: i32) {}

    /// `GetConnectionAttempts`.
    fn get_connection_attempts(&self) -> ConnectionAttempts;

    /// `CloseConnectionOnDestruction`.
    fn close_connection_on_destruction(&mut self);
}
