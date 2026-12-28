// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_tcp_attempt.h` and `net/dns/dns_tcp_attempt.cc`.
//!
//! A [`DnsTcpAttempt`] sends one query over a TCP connection, with a two-byte
//! length in front of it, and reads one response with a two-byte length.
//!
//! The C++ class is a state machine that runs its callbacks on the socket
//! callbacks. Here the state is in a `RefCell` that the socket callbacks reach
//! through a `Weak` pointer. A callback runs only after the borrow is released,
//! and the socket runs callbacks only after an operation that returned
//! `ERR_IO_PENDING`.
//!
//! Differences from the C++:
//!
//! * The socket reads into a buffer that is filled once, so each read uses a
//!   new buffer of the size that is left, and its bytes are copied into the
//!   attempt's buffer. This is because [`IOBuffer::fill`] can fill a buffer
//!   once only.
//! * The response buffer is filled once, before the response is parsed. In
//!   C++ it holds the bytes as they are read, so the bytes of a response that
//!   is still being read show in the NetLog here only after the read is
//!   complete.
//! * `start_time_` is not kept, because nothing in this file reads it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::value::Value;
use net_base_s2::net_errors::{
    ERR_CONNECTION_CLOSED, ERR_DNS_MALFORMED_RESPONSE, ERR_FAILED, ERR_IO_PENDING, ERR_UNEXPECTED,
    OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, VectorIOBuffer};
use net_cert_s2::dns_protocol::{FLAG_TC, RCODE_NOERROR};
use net_dns_s3::dns_response::{DnsQuery as DnsQueryView, DnsResponse};
use net_dns_s4::dns_query::{DnsQuery, PaddingStrategy};
use net_log_s1::net_log_source::NetLogSource;
use net_socket_s1::stream_socket::StreamSocket;

use crate::dns_attempt::{
    failure_rcode_to_net_error, response_buffer_for_log, traffic_annotation, DnsAttempt,
};

/// The states of the C++ `DnsTCPAttempt::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    ConnectComplete,
    SendLength,
    SendQuery,
    ReadLength,
    ReadLengthComplete,
    ReadResponse,
    ReadResponseComplete,
    None,
}

/// The state of an attempt, shared with the socket callbacks.
struct Inner {
    /// The `Weak` that the socket callbacks use, as `base::Unretained(this)`.
    self_weak: Weak<RefCell<Inner>>,
    next_state: State,
    socket: Box<dyn StreamSocket>,
    query: Rc<DnsQuery>,
    /// The bytes that are being sent or read into. For sending, this is the
    /// length, then the query. For reading, it is the length, then the
    /// response. The C++ `buffer_` is a `DrainableIOBuffer` over these.
    buffer: Vec<u8>,
    /// How many bytes of `buffer` are done. The C++ `BytesConsumed`.
    used: usize,
    /// The length prefix of the query. The C++ `length_buffer_` holds it.
    length_bytes: [u8; 2],
    /// Set when the response length is read. The response is parsed in
    /// `do_read_response_complete`, and is shared only after it is valid.
    response: Option<Rc<DnsResponse>>,
    callback: Option<CompletionOnceCallback>,
}

/// The `DnsQuery` view that a response parses against. C++ passes the query
/// object, and this adapter holds a copy of it.
struct QueryView(DnsQuery);

impl DnsQueryView for QueryView {
    /// The ID of the query. A query built by `DnsQuery::new` always has a
    /// header, so the ID is there.
    fn id(&self) -> u16 {
        self.0.id().unwrap_or(0)
    }

    fn qname(&self) -> &[u8] {
        self.0.qname().unwrap_or(&[])
    }

    fn qtype(&self) -> u16 {
        self.0.qtype().unwrap_or(0)
    }

    fn question(&self) -> &[u8] {
        self.0.question().unwrap_or(&[])
    }

    /// `DnsQuery(id, qname, qtype)`, with no OPT record and no padding.
    fn from_question(id: u16, qname: &[u8], qtype: u16) -> Self {
        QueryView(DnsQuery::new(
            id,
            qname,
            qtype,
            None,
            PaddingStrategy::None,
            &FeatureList::default(),
        ))
    }
}

/// `DnsTCPAttempt`: one DNS query over TCP.
pub struct DnsTcpAttempt {
    server_index: usize,
    inner: Rc<RefCell<Inner>>,
}

impl DnsTcpAttempt {
    /// `DnsTCPAttempt(server_index, socket, query)`.
    pub fn new(server_index: usize, socket: Box<dyn StreamSocket>, query: DnsQuery) -> Self {
        let inner = Rc::new_cyclic(|weak| {
            RefCell::new(Inner {
                self_weak: weak.clone(),
                next_state: State::None,
                socket,
                query: Rc::new(query),
                buffer: Vec::new(),
                used: 0,
                length_bytes: [0; 2],
                response: None,
                callback: None,
            })
        });
        Self {
            server_index,
            inner,
        }
    }
}

/// The callback that resumes the state machine after a socket operation.
fn io_callback(weak: Weak<RefCell<Inner>>) -> CompletionOnceCallback {
    Box::new(move |rv| {
        if let Some(inner) = weak.upgrade() {
            complete_io(&inner, rv);
        }
    })
}

/// The callback of a read. The bytes that the socket read go into the attempt
/// first, then the state machine runs.
fn read_callback(weak: Weak<RefCell<Inner>>, scratch: Rc<dyn IOBuffer>) -> CompletionOnceCallback {
    Box::new(move |rv| {
        if let Some(inner) = weak.upgrade() {
            inner.borrow_mut().store_read(rv, scratch.as_ref());
            complete_io(&inner, rv);
        }
    })
}

/// `DnsTCPAttempt::OnIOComplete`: runs the state machine with the result of a
/// socket operation, and calls the attempt's callback when it is not pending.
fn complete_io(inner: &Rc<RefCell<Inner>>, rv: i32) {
    let (rv, callback) = {
        let mut state = inner.borrow_mut();
        let rv = state.do_loop(rv);
        let callback = if rv == ERR_IO_PENDING {
            None
        } else {
            state.callback.take()
        };
        (rv, callback)
    };
    // The borrow is released first, so the callback can use the attempt.
    if let Some(callback) = callback {
        callback(rv);
    }
}

impl Inner {
    /// `DnsTCPAttempt::DoLoop`: runs states until one is pending.
    fn do_loop(&mut self, result: i32) -> i32 {
        assert_ne!(self.next_state, State::None, "DoLoop without a state");
        let mut rv = result;
        loop {
            let state = self.next_state;
            self.next_state = State::None;
            rv = match state {
                State::ConnectComplete => self.do_connect_complete(rv),
                State::SendLength => self.do_send_length(rv),
                State::SendQuery => self.do_send_query(rv),
                State::ReadLength => self.do_read_length(rv),
                State::ReadLengthComplete => self.do_read_length_complete(rv),
                State::ReadResponse => self.do_read_response(rv),
                State::ReadResponseComplete => self.do_read_response_complete(rv),
                State::None => return rv,
            };
            if rv == ERR_IO_PENDING || self.next_state == State::None {
                break;
            }
        }
        rv
    }

    /// Consumes `rv` bytes of `buffer`. The C++ `DidConsume`, which keeps the
    /// offset within the size.
    fn consume(&mut self, rv: i32) {
        let bytes = usize::try_from(rv).unwrap_or(0);
        self.used = self.used.saturating_add(bytes).min(self.buffer.len());
    }

    /// The number of bytes of `buffer` that are left. The C++ `BytesRemaining`.
    fn remaining(&self) -> usize {
        self.buffer.len().saturating_sub(self.used)
    }

    /// `DnsTCPAttempt::DoConnectComplete`.
    fn do_connect_complete(&mut self, rv: i32) -> i32 {
        if rv < 0 {
            return rv;
        }
        // The length is a `uint16_t`. A query that is longer is an error.
        let Ok(query_size) = u16::try_from(self.query.io_buffer().span().len()) else {
            return ERR_FAILED;
        };
        self.length_bytes = query_size.to_be_bytes();
        self.buffer = self.length_bytes.to_vec();
        self.used = 0;
        self.next_state = State::SendLength;
        OK
    }

    /// `DnsTCPAttempt::DoSendLength`.
    fn do_send_length(&mut self, rv: i32) -> i32 {
        if rv < 0 {
            return rv;
        }
        self.consume(rv);
        if self.remaining() > 0 {
            self.next_state = State::SendLength;
            return self.write_remaining();
        }
        self.buffer = self.query.io_buffer().span().to_vec();
        self.used = 0;
        self.next_state = State::SendQuery;
        OK
    }

    /// `DnsTCPAttempt::DoSendQuery`.
    fn do_send_query(&mut self, rv: i32) -> i32 {
        if rv < 0 {
            return rv;
        }
        self.consume(rv);
        if self.remaining() > 0 {
            self.next_state = State::SendQuery;
            return self.write_remaining();
        }
        self.buffer = self.length_bytes.to_vec();
        self.used = 0;
        self.next_state = State::ReadLength;
        OK
    }

    /// `DnsTCPAttempt::DoReadLength`.
    fn do_read_length(&mut self, rv: i32) -> i32 {
        debug_assert_eq!(OK, rv);
        self.next_state = State::ReadLengthComplete;
        self.read_into_buffer()
    }

    /// `DnsTCPAttempt::DoReadLengthComplete`.
    fn do_read_length_complete(&mut self, rv: i32) -> i32 {
        if rv < 0 {
            return rv;
        }
        if rv == 0 {
            return ERR_CONNECTION_CLOSED;
        }
        self.consume(rv);
        if self.remaining() > 0 {
            self.next_state = State::ReadLength;
            return OK;
        }
        let length_bytes = [
            self.buffer.first().copied().unwrap_or(0),
            self.buffer.get(1).copied().unwrap_or(0),
        ];
        let response_length = u16::from_be_bytes(length_bytes);
        // The advertised response must be at least as long as the query. This
        // is only an optimization.
        if usize::from(response_length) < self.query.io_buffer().span().len() {
            return ERR_DNS_MALFORMED_RESPONSE;
        }
        self.response = Some(Rc::new(DnsResponse::with_length(usize::from(
            response_length,
        ))));
        self.buffer = vec![0; usize::from(response_length)];
        self.used = 0;
        self.next_state = State::ReadResponse;
        OK
    }

    /// `DnsTCPAttempt::DoReadResponse`.
    fn do_read_response(&mut self, rv: i32) -> i32 {
        debug_assert_eq!(OK, rv);
        self.next_state = State::ReadResponseComplete;
        self.read_into_buffer()
    }

    /// `DnsTCPAttempt::DoReadResponseComplete`.
    fn do_read_response_complete(&mut self, rv: i32) -> i32 {
        if rv < 0 {
            return rv;
        }
        if rv == 0 {
            return ERR_CONNECTION_CLOSED;
        }
        self.consume(rv);
        if self.remaining() > 0 {
            self.next_state = State::ReadResponse;
            return OK;
        }
        debug_assert!(self.used > 0);
        // The response is shared only after it is valid, and it is parsed only
        // here, so this is the only owner.
        let query_view = QueryView(self.query.as_ref().clone());
        let Some(response) = self.response.as_mut().and_then(Rc::get_mut) else {
            return ERR_FAILED;
        };
        // The response buffer is filled once, with the bytes read. This is the
        // only fill, so the fill cannot fail.
        let Some(io_buffer) = response.io_buffer() else {
            return ERR_FAILED;
        };
        if !io_buffer.fill(&self.buffer) {
            return ERR_FAILED;
        }
        if !response.init_parse(self.used, &query_view) {
            return ERR_DNS_MALFORMED_RESPONSE;
        }
        if response.flags() & FLAG_TC != 0 {
            return ERR_UNEXPECTED;
        }
        if response.rcode() != RCODE_NOERROR {
            // In C++ none of these codes are expected, and this is kept as it is.
            return failure_rcode_to_net_error(i32::from(response.rcode()));
        }
        OK
    }

    /// Sends the bytes that are left of `buffer`. The C++ `socket_->Write` of
    /// `buffer_`.
    fn write_remaining(&mut self) -> i32 {
        let remaining = self.remaining();
        let Ok(remaining_i32) = i32::try_from(remaining) else {
            return ERR_FAILED;
        };
        let data = self.buffer.get(self.used..).unwrap_or(&[]);
        let source: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::from_span(data));
        let annotation = traffic_annotation();
        self.socket.write(
            source,
            remaining_i32,
            io_callback(self.self_weak.clone()),
            &annotation,
        )
    }

    /// `DnsTCPAttempt::ReadIntoBuffer`. The read goes into a new buffer of the
    /// size that is left, and the bytes are copied into `buffer` by
    /// [`Inner::store_read`].
    fn read_into_buffer(&mut self) -> i32 {
        let remaining = self.remaining();
        let Ok(remaining_i32) = i32::try_from(remaining) else {
            return ERR_FAILED;
        };
        let scratch: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(remaining));
        let rv = self.socket.read(
            Rc::clone(&scratch),
            remaining_i32,
            read_callback(self.self_weak.clone(), Rc::clone(&scratch)),
        );
        if rv != ERR_IO_PENDING {
            self.store_read(rv, scratch.as_ref());
        }
        rv
    }

    /// Copies the `rv` bytes that a read put into `scratch` to the end of the
    /// data that is done, in `buffer`. Nothing is copied on an error or zero.
    fn store_read(&mut self, rv: i32, scratch: &dyn IOBuffer) {
        let Ok(count) = usize::try_from(rv) else {
            return;
        };
        let count = count.min(self.remaining());
        let source = scratch.first(count);
        let start = self.used;
        if let Some(destination) = self
            .buffer
            .get_mut(start..start.saturating_add(source.len()))
        {
            destination.copy_from_slice(source);
        }
    }
}

impl DnsAttempt for DnsTcpAttempt {
    fn server_index(&self) -> usize {
        self.server_index
    }

    /// `DnsTCPAttempt::Start`.
    fn start(&mut self, callback: CompletionOnceCallback) -> i32 {
        let rv = {
            let mut state = self.inner.borrow_mut();
            debug_assert_eq!(State::None, state.next_state);
            state.callback = Some(callback);
            state.next_state = State::ConnectComplete;
            state
                .socket
                .connect(io_callback(Rc::downgrade(&self.inner)))
        };
        if rv == ERR_IO_PENDING {
            return rv;
        }
        self.inner.borrow_mut().do_loop(rv)
    }

    fn get_query(&self) -> Option<Rc<DnsQuery>> {
        Some(Rc::clone(&self.inner.borrow().query))
    }

    /// Returns the response only if it is valid, as `DnsTCPAttempt::GetResponse`.
    fn get_response(&self) -> Option<Rc<DnsResponse>> {
        self.inner
            .borrow()
            .response
            .as_ref()
            .filter(|response| response.is_valid())
            .cloned()
    }

    fn get_raw_response_buffer_for_log(&self) -> Value {
        let state = self.inner.borrow();
        response_buffer_for_log(state.response.as_deref())
    }

    fn get_socket_net_log_source(&self) -> NetLogSource {
        *self.inner.borrow().socket.net_log().source()
    }

    fn is_pending(&self) -> bool {
        self.inner.borrow().next_state != State::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_view_reads_the_question_of_a_built_query() {
        let qname = [3, b'f', b'o', b'o', 0];
        let query = QueryView::from_question(0x1234, &qname, 1);
        assert_eq!(query.id(), 0x1234);
        assert_eq!(query.qname(), &qname[..]);
        assert_eq!(query.qtype(), 1);
        assert_eq!(query.question().len(), qname.len() + 4);
        assert_eq!(query.question_size(), qname.len() + 4);
    }
}
