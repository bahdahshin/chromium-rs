// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/bidirectional_stream_impl.h` and
//! `net/http/bidirectional_stream_impl.cc`.
//!
//! The C++ header is the interface of a bidirectional HTTP/2 or QUIC stream.
//! The `.cc` file only has the empty constructors and destructors of the two
//! classes, which Rust has by itself, so this module has the interfaces only.
//!
//! The header block of the response and of the trailers is the C++
//! `quiche::HttpHeaderBlock`. No crate has it, so the [`Delegate`] and
//! [`BidirectionalStreamImpl`] traits take it as an associated type.
//!
//! The timer that the C++ `Start` takes as `std::unique_ptr<base::OneShotTimer>`
//! has no Rust type yet, so it is the [`OneShotTimer`] trait below. It has no
//! methods, because this header does not use any.

use std::cell::RefCell;
use std::rc::Rc;

use net_base_s1::net_error_details::NetErrorDetails;
use net_base_s2::load_timing_info::LoadTimingInfo;
use net_base_s4::io_buffer::IOBuffer;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_s9::bidirectional_stream_request_info::BidirectionalStreamRequestInfo;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use net_ssl_s1::next_proto::NextProto;
use net_ssl_s1::ssl_info::SSLInfo;

/// Stands for `base::OneShotTimer`, which has no Rust type yet. The caller
/// supplies the timer, and the stream keeps it.
pub trait OneShotTimer {}

/// `BidirectionalStreamImpl::Delegate`: the events of a stream.
///
/// `HeaderBlock` is the `quiche::HttpHeaderBlock` of the C++ header.
pub trait Delegate {
    /// The header block type of the response headers and the trailers.
    type HeaderBlock;

    /// Called when the stream is ready for reading and writing. The delegate
    /// may call `ReadData` to start reading, `SendvData` to send data, or
    /// `Cancel` to cancel the stream. It must not call `Cancel` during this
    /// call. `request_headers_sent` is true if the request headers have been
    /// sent. If false, `SendRequestHeaders` must be called explicitly.
    fn on_stream_ready(&mut self, request_headers_sent: bool);

    /// Called when the response headers are received. This is called at most
    /// once for the lifetime of a stream.
    fn on_headers_received(&mut self, response_headers: &Self::HeaderBlock);

    /// Called when a read completes asynchronously. `bytes_read` is the amount
    /// of data that is available.
    fn on_data_read(&mut self, bytes_read: i32);

    /// Called when the entire buffer passed through `SendvData` is sent. The
    /// delegate must not call `Cancel` during this call.
    fn on_data_sent(&mut self);

    /// Called when the trailers are received. This can happen before a read
    /// completes.
    fn on_trailers_received(&mut self, trailers: &Self::HeaderBlock);

    /// Called when an error occurred. The delegate must not call into the
    /// stream after this, and no other delegate function is called.
    fn on_failed(&mut self, status: i32);
}

/// `BidirectionalStreamImpl`: the stream interface.
///
/// The delegate is shared: the C++ stream keeps a raw pointer to it.
pub trait BidirectionalStreamImpl<H> {
    /// Starts the stream and sends the request headers. If
    /// `send_request_headers_automatically` is true, the request headers are
    /// sent as soon as the stream is negotiated. If false, they are sent only
    /// by `SendRequestHeaders`, or with the next `SendData` or `SendvData`.
    fn start(
        &mut self,
        request_info: &BidirectionalStreamRequestInfo,
        net_log: &NetLogWithSource<'_>,
        send_request_headers_automatically: bool,
        delegate: Rc<RefCell<dyn Delegate<HeaderBlock = H>>>,
        timer: Option<Box<dyn OneShotTimer>>,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    );

    /// Sends the request headers to the server. When
    /// `send_request_headers_automatically` is false and `on_stream_ready` got
    /// `request_headers_sent == false`, the headers are combined with the next
    /// `SendvData` unless this method is called first. It cannot be called when
    /// the headers are sent automatically, or when `on_stream_ready` got
    /// `request_headers_sent == true`.
    fn send_request_headers(&mut self);

    /// Reads at most `buf_len` bytes into `buf`. Returns the number of bytes
    /// read, `ERR_IO_PENDING` if the read completes later, or a net error code.
    /// Returns 0 if there is no more data. It must not be called before
    /// `on_headers_received`, and not again until it returns more than 0 or
    /// until `on_data_read` is called.
    fn read_data(&mut self, buf: Rc<dyn IOBuffer>, buf_len: i32) -> i32;

    /// Sends data. It must not be called before `on_headers_received`, and not
    /// again until `on_data_sent` is called. If `end_stream` is true, the DATA
    /// frame has the END_STREAM flag.
    fn sendv_data(&mut self, buffers: &[Rc<dyn IOBuffer>], lengths: &[i32], end_stream: bool);

    /// The protocol of the stream. `NextProto::Unknown` if the stream has not
    /// been established.
    fn get_protocol(&self) -> NextProto;

    /// The bytes received over the network for this stream, frame headers
    /// included, after SSL decryption and without proxy overhead.
    fn get_total_received_bytes(&self) -> i64;

    /// The bytes sent over the network for this stream, frame headers included,
    /// before SSL encryption and without proxy overhead.
    fn get_total_sent_bytes(&self) -> i64;

    /// Fills in the connection establishment part of `load_timing_info`, and
    /// the socket reuse information. Returns true if the timing info was
    /// obtained.
    fn get_load_timing_info(&self, load_timing_info: &mut LoadTimingInfo) -> bool;

    /// The SSL information of the underlying connection, if there is one.
    fn get_ssl_info(&mut self) -> Option<SSLInfo>;

    /// Fills in `details` if the stream has them. Leaves `details` unchanged
    /// if not.
    fn populate_net_error_details(&mut self, details: &mut NetErrorDetails);
}
