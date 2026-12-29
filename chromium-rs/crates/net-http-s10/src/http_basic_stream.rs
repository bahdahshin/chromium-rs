// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_basic_stream.{h,cc}`.
//!
//! `HttpBasicStream` is a plain HTTP/1.x stream. It owns its connection through
//! a state object, and it reads and writes the connection through a parser.
//!
//! The C++ classes that these two objects come from are in no crate of the
//! tree, so the port takes exactly the calls that `HttpBasicStream` makes:
//!
//! - `HttpBasicState`: `net/http/http_basic_state.h`. The parser is created by
//!   the state in `Initialize()`, and the stream reaches it through the state.
//! - `HttpStreamParser`: `net/http/http_stream_parser.h`.
//!
//! The C++ `HttpStream` interface is not a trait here either. The methods of
//! the interface are inherent methods of [`HttpBasicStream`], with the C++
//! names in snake case. The one that the response body drainer needs is
//! implemented as the trait [`net_http_s8::http_response_body_drainer::HttpStream`].
//!
//! The clock of `base::TimeTicks::Now()` is a [`Clock`] given to the constructor.
//! The C++ constructor takes no clock, so the port takes it to be testable.
//!
//! `RegisterRequest` keeps a copy of the request info, not a pointer. The copy
//! is dropped in `InitializeStream`, as the C++ sets its pointer to null there.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::{Clock, TimeTicks};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::load_timing_internal_info::LoadTimingInternalInfo;
use net_base_s1::net_error_details::NetErrorDetails;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::load_timing_info::LoadTimingInfo;
use net_base_s2::net_error_list::OK;
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_9::http_connection_info::HttpConnectionInfo;
use net_http_s1::http_request_headers::{HttpRequestHeaders, Iterator as HeadersIterator};
use net_http_s4::http_raw_request_headers::{HttpRawRequestHeaders, RequestHeadersCallback};
use net_http_s4::http_request_info::HttpRequestInfo;
use net_http_s4::http_response_info::HttpResponseInfo;
use net_http_s8::http_response_body_drainer::{
    HttpResponseBodyDrainer, HttpStream as DrainerStream, OneShotTimer,
};
use net_log_s1::network_traffic_annotation::{
    MutableNetworkTrafficAnnotationTag, NetworkTrafficAnnotationTag,
};
use net_socket_s1::stream_socket_handle::StreamSocketHandle;
use net_ssl_s1::ssl_info::SSLInfo;

/// `HttpBasicState`: the connection of an HTTP/1.x stream, and the parser that
/// reads and writes it.
pub trait HttpBasicState: Sized {
    /// `HttpBasicState(connection, is_for_get_to_http_proxy)`.
    fn new(connection: Option<Box<StreamSocketHandle>>, is_for_get_to_http_proxy: bool) -> Self;

    /// `Initialize(request_info, priority, net_log)`. Creates the parser.
    fn initialize(
        &mut self,
        request_info: &HttpRequestInfo,
        priority: RequestPriority,
        net_log: &NetLogWithSource<'_>,
    );

    /// `parser()`, before `Initialize()` it is `None`.
    fn parser(&self) -> Option<&dyn HttpStreamParser>;

    /// `parser()`, for the calls that change the parser.
    fn parser_mut(&mut self) -> Option<&mut dyn HttpStreamParser>;

    /// `Close(not_reusable)`.
    fn close(&mut self, not_reusable: bool);

    /// `is_for_get_to_http_proxy()`.
    fn is_for_get_to_http_proxy(&self) -> bool;

    /// `connection()`.
    fn connection(&self) -> Option<&StreamSocketHandle>;

    /// `ReleaseConnection()`. The state has no connection afterwards.
    fn release_connection(&mut self) -> Option<Box<StreamSocketHandle>>;

    /// `GenerateRequestLine()`.
    fn generate_request_line(&self) -> Vec<u8>;

    /// `traffic_annotation()`: a copy of the annotation of the request.
    fn traffic_annotation(&self) -> MutableNetworkTrafficAnnotationTag;

    /// `IsConnectionReused()`.
    fn is_connection_reused(&self) -> bool;

    /// `SetConnectionReused()`.
    fn set_connection_reused(&mut self);

    /// `CanReuseConnection()`.
    fn can_reuse_connection(&self) -> bool;

    /// `GetLoadTimingInfo(load_timing_info)`. Returns false when there is no
    /// connection to report on.
    fn get_load_timing_info(&self, load_timing_info: &mut LoadTimingInfo) -> bool;

    /// `GetSSLInfo(ssl_info)`.
    fn get_ssl_info(&mut self, ssl_info: &mut SSLInfo);

    /// `GetRemoteEndpoint(endpoint)`. Returns a net error code.
    fn get_remote_endpoint(&mut self, endpoint: &mut IPEndPoint) -> i32;

    /// `GetDnsAliases()`.
    fn get_dns_aliases(&self) -> &BTreeSet<String>;
}

/// `HttpStreamParser`: the part of the HTTP/1.x parser that the stream calls.
pub trait HttpStreamParser {
    /// `ConfirmHandshake(callback)`. Returns `OK`, or `ERR_IO_PENDING` and then
    /// calls `callback`.
    fn confirm_handshake(&mut self, callback: CompletionOnceCallback) -> i32;

    /// `SendRequest(request_line, headers, traffic_annotation, response, callback)`.
    /// The parser keeps `response`, and fills it when the headers are read.
    fn send_request(
        &mut self,
        request_line: &[u8],
        headers: &HttpRequestHeaders,
        traffic_annotation: NetworkTrafficAnnotationTag,
        response: Rc<std::cell::RefCell<HttpResponseInfo>>,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `ReadResponseHeaders(callback)`.
    fn read_response_headers(&mut self, callback: CompletionOnceCallback) -> i32;

    /// `ReadResponseBody(buf, buf_len, callback)`.
    fn read_response_body(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// `IsMoreDataBuffered()`.
    fn is_more_data_buffered(&self) -> bool;

    /// `IsResponseBodyComplete()`.
    fn is_response_body_complete(&self) -> bool;

    /// `received_bytes()`.
    fn received_bytes(&self) -> ByteSize;

    /// `sent_bytes()`.
    fn sent_bytes(&self) -> ByteSize;

    /// `first_response_start_time()`.
    fn first_response_start_time(&self) -> TimeTicks;

    /// `non_informational_response_start_time()`.
    fn non_informational_response_start_time(&self) -> TimeTicks;

    /// `first_early_hints_time()`.
    fn first_early_hints_time(&self) -> TimeTicks;
}

/// `HttpBasicStream`. The state `S` holds the connection and the parser.
pub struct HttpBasicStream<S: HttpBasicState> {
    state: S,
    clock: Rc<dyn Clock>,
    /// `confirm_handshake_end_`. Shared with the callback of the handshake.
    confirm_handshake_end: Rc<Cell<TimeTicks>>,
    request_headers_callback: Option<RequestHeadersCallback>,
    /// `request_info_`: set by `RegisterRequest`, dropped by `InitializeStream`.
    request_info: Option<HttpRequestInfo>,
}

impl<S: HttpBasicState> HttpBasicStream<S> {
    /// `HttpBasicStream(connection, is_for_get_to_http_proxy)`.
    /// `InitializeStream` must be called before the stream is used.
    pub fn new(
        connection: Option<Box<StreamSocketHandle>>,
        is_for_get_to_http_proxy: bool,
        clock: Rc<dyn Clock>,
    ) -> Self {
        Self {
            state: S::new(connection, is_for_get_to_http_proxy),
            clock,
            confirm_handshake_end: Rc::new(Cell::new(TimeTicks::default())),
            request_headers_callback: None,
            request_info: None,
        }
    }

    /// `parser()` for the calls that need it. `Initialize` creates it, so
    /// using the stream before `InitializeStream` is a programming error.
    ///
    /// # Panics
    ///
    /// Panics when the state has no parser, which is before `InitializeStream`.
    fn parser_mut(&mut self) -> &mut dyn HttpStreamParser {
        match self.state.parser_mut() {
            Some(parser) => parser,
            None => panic!("HttpBasicStream used before InitializeStream"),
        }
    }

    /// `RegisterRequest(request_info)`. The stream keeps a copy of the info
    /// until `initialize_stream`.
    ///
    /// # Panics
    ///
    /// Panics if `request_info` is not valid, as the C++ `DCHECK`s.
    pub fn register_request(&mut self, request_info: &HttpRequestInfo) {
        debug_assert!(request_info.traffic_annotation.is_valid());
        self.request_info = Some(request_info.clone());
    }

    /// `InitializeStream(can_send_early, priority, net_log, callback)`. Returns
    /// `OK` when the stream can be used now, or `ERR_IO_PENDING` when the
    /// handshake is confirmed later, and then `callback` runs.
    ///
    /// # Panics
    ///
    /// Panics when `register_request` was not called.
    pub fn initialize_stream(
        &mut self,
        can_send_early: bool,
        priority: RequestPriority,
        net_log: &NetLogWithSource<'_>,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let request_info = match self.request_info.take() {
            Some(request_info) => request_info,
            None => panic!("InitializeStream called before RegisterRequest"),
        };
        self.state.initialize(&request_info, priority, net_log);
        // The request info is no longer needed after this point.

        if can_send_early {
            return OK;
        }
        let end = Rc::clone(&self.confirm_handshake_end);
        let clock = Rc::clone(&self.clock);
        let on_confirmed: CompletionOnceCallback = Box::new(move |rv| {
            // The time is only recorded if the handshake completed later.
            if rv == OK {
                end.set(clock.now_ticks());
            }
            callback(rv);
        });
        self.parser_mut().confirm_handshake(on_confirmed)
    }

    /// `SendRequest(headers, response, callback)`.
    pub fn send_request(
        &mut self,
        headers: &HttpRequestHeaders,
        response: Rc<std::cell::RefCell<HttpResponseInfo>>,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let request_line = self.state.generate_request_line();
        if let Some(request_headers_callback) = &self.request_headers_callback {
            let mut raw_headers = HttpRawRequestHeaders::new();
            raw_headers.set_request_line(&request_line);
            let mut it = HeadersIterator::new(headers);
            while it.get_next() {
                raw_headers.add(it.name(), it.value());
            }
            request_headers_callback(raw_headers);
        }
        let traffic_annotation = self.state.traffic_annotation().to_tag();
        self.parser_mut().send_request(
            &request_line,
            headers,
            traffic_annotation,
            response,
            callback,
        )
    }

    /// `ReadResponseHeaders(callback)`.
    pub fn read_response_headers(&mut self, callback: CompletionOnceCallback) -> i32 {
        self.parser_mut().read_response_headers(callback)
    }

    /// `ReadResponseBody(buf, buf_len, callback)`.
    pub fn read_response_body(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.parser_mut().read_response_body(buf, buf_len, callback)
    }

    /// `Close(not_reusable)`.
    pub fn close(&mut self, not_reusable: bool) {
        self.state.close(not_reusable);
    }

    /// `RenewStreamForAuth()`. The new stream has the connection of this one,
    /// and this stream has none afterwards.
    ///
    /// # Panics
    ///
    /// In debug builds, panics when the body is not complete, or the parser
    /// still holds data, as the C++ `DCHECK`s do. Release builds do not check.
    pub fn renew_stream_for_auth(&mut self) -> HttpBasicStream<S> {
        debug_assert!(self.is_response_body_complete());
        debug_assert!(!self.parser_mut().is_more_data_buffered());
        let connection = self.state.release_connection();
        let is_for_get_to_http_proxy = self.state.is_for_get_to_http_proxy();
        HttpBasicStream::new(connection, is_for_get_to_http_proxy, Rc::clone(&self.clock))
    }

    /// `IsResponseBodyComplete()`.
    pub fn is_response_body_complete(&self) -> bool {
        match self.state.parser() {
            Some(parser) => parser.is_response_body_complete(),
            None => panic!("HttpBasicStream used before InitializeStream"),
        }
    }

    /// `IsConnectionReused()`.
    pub fn is_connection_reused(&self) -> bool {
        self.state.is_connection_reused()
    }

    /// `SetConnectionReused()`.
    pub fn set_connection_reused(&mut self) {
        self.state.set_connection_reused();
    }

    /// `CanReuseConnection()`.
    pub fn can_reuse_connection(&self) -> bool {
        self.state.can_reuse_connection()
    }

    /// `GetTotalReceivedBytes()`. Zero before `InitializeStream`.
    pub fn get_total_received_bytes(&self) -> ByteSize {
        match self.state.parser() {
            Some(parser) => parser.received_bytes(),
            None => ByteSize { size: 0 },
        }
    }

    /// `GetTotalSentBytes()`. Zero before `InitializeStream`.
    pub fn get_total_sent_bytes(&self) -> ByteSize {
        match self.state.parser() {
            Some(parser) => parser.sent_bytes(),
            None => ByteSize { size: 0 },
        }
    }

    /// `GetLoadTimingInfo(load_timing_info)`. The handshake time that
    /// `initialize_stream` recorded moves the end of the SSL connect phase.
    pub fn get_load_timing_info(&self, load_timing_info: &mut LoadTimingInfo) -> bool {
        if !self.state.get_load_timing_info(load_timing_info) {
            return false;
        }
        let parser = match self.state.parser() {
            Some(parser) => parser,
            None => return false,
        };

        // If the request waited for handshake confirmation, shift `ssl_end` to
        // include that time.
        let confirm_end = self.confirm_handshake_end.get();
        if !load_timing_info.connect_timing.ssl_end.is_null() && !confirm_end.is_null() {
            load_timing_info.connect_timing.ssl_end = confirm_end;
            load_timing_info.connect_timing.connect_end = confirm_end;
        }

        load_timing_info.receive_headers_start = parser.first_response_start_time();
        load_timing_info.receive_non_informational_headers_start =
            parser.non_informational_response_start_time();
        load_timing_info.first_early_hints_time = parser.first_early_hints_time();
        true
    }

    /// `GetAlternativeService(alternative_service)`. The C++ never sets the
    /// output and returns false, so the port returns only the result.
    pub fn get_alternative_service(&self) -> bool {
        false
    }

    /// `GetSSLInfo(ssl_info)`.
    pub fn get_ssl_info(&mut self, ssl_info: &mut SSLInfo) {
        self.state.get_ssl_info(ssl_info);
    }

    /// `GetRemoteEndpoint(endpoint)`.
    pub fn get_remote_endpoint(&mut self, endpoint: &mut IPEndPoint) -> i32 {
        self.state.get_remote_endpoint(endpoint)
    }

    /// `Drain(session)`, in two steps. This returns the response body drainer
    /// that owns the stream, not yet started. The owner must keep the drainer
    /// alive: the drainer's pending reads hold it only weakly, so a drainer that
    /// nothing keeps is dropped, and so is the stream. The owner then starts it
    /// with [`HttpResponseBodyDrainer::start`], and removes it when the
    /// drainer calls `ResponseDrainerOwner::remove_response_drainer`. The C++
    /// `StartResponseDrainer` does both at once.
    pub fn drain(self: Box<Self>, timer: Box<dyn OneShotTimer>) -> HttpResponseBodyDrainer
    where
        S: 'static,
    {
        HttpResponseBodyDrainer::new(self, timer)
    }

    /// `PopulateNetErrorDetails(details)`. Reports HTTP/1.1.
    pub fn populate_net_error_details(&self, details: &mut NetErrorDetails) {
        // Consumers do not use the HTTP version, but HTTP/1.1 is the version
        // that the stream reads.
        details.connection_info = HttpConnectionInfo::Http11;
    }

    /// `SetPriority(priority)`. The C++ does nothing with it yet.
    pub fn set_priority(&mut self, _priority: RequestPriority) {}

    /// `SetRequestHeadersCallback(callback)`.
    pub fn set_request_headers_callback(&mut self, callback: RequestHeadersCallback) {
        self.request_headers_callback = Some(callback);
    }

    /// `GetDnsAliases()`.
    pub fn get_dns_aliases(&self) -> &BTreeSet<String> {
        self.state.get_dns_aliases()
    }

    /// `GetAcceptChViaAlps()`. HTTP/1.x never has the ALPS value.
    pub fn get_accept_ch_via_alps(&self) -> &'static str {
        ""
    }

    /// `PopulateLoadTimingInternalInfo(load_timing_internal_info)`.
    pub fn populate_load_timing_internal_info(&self, info: &mut LoadTimingInternalInfo) {
        if let Some(connection) = self.state.connection() {
            info.resolution_details = connection.resolution_details().cloned();
        }
    }
}

impl<S: HttpBasicState + 'static> DrainerStream for HttpBasicStream<S> {
    fn read_response_body(&mut self, buf_len: usize, callback: Box<dyn FnOnce(i32)>) -> i32 {
        // The drainer does not keep the bytes, so the read gets a buffer that
        // the parser owns until the read completes.
        let len = i32::try_from(buf_len).unwrap_or(i32::MAX);
        let buf: Rc<dyn IOBuffer> = Rc::new(IOBufferWithSize::new(buf_len));
        HttpBasicStream::read_response_body(self, buf, len, callback)
    }

    fn is_response_body_complete(&self) -> bool {
        HttpBasicStream::is_response_body_complete(self)
    }

    fn can_reuse_connection(&self) -> bool {
        HttpBasicStream::can_reuse_connection(self)
    }

    fn close(&mut self, not_reusable: bool) {
        HttpBasicStream::close(self, not_reusable);
    }
}

#[cfg(test)]
mod tests;
