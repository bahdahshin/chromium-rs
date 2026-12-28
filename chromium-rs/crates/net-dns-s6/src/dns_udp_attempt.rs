// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_udp_attempt.h` and `net/dns/dns_udp_attempt.cc`.
//!
//! [`DnsUDPAttempt`] is one DNS query over UDP. It connects the socket, sends
//! the query, reads one response and checks it. The state machine is the C++
//! `DoLoop` with its `Do...` steps.
//!
//! The socket calls the attempt back when an operation completes. The callback
//! holds a [`Weak`] handle to the state, so the attempt and its socket do not
//! keep each other alive. A callback that arrives after the attempt is dropped
//! does nothing.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::value::Value;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    ERR_CONNECTION_REFUSED, ERR_DNS_MALFORMED_RESPONSE, ERR_DNS_SERVER_REQUIRES_TCP, ERR_FAILED,
    ERR_IO_PENDING, ERR_MSG_TOO_BIG, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{IOBuffer, VectorIOBuffer};
use net_cert_s2::dns_protocol::{FLAG_TC, RCODE_NOERROR};
use net_cert_s5::dns_udp_tracker::DnsUdpTracker;
use net_dns_s3::dns_response::{DnsQuery as ResponseDnsQuery, DnsResponse};
use net_dns_s4::dns_query::DnsQuery;
use net_dns_s5::dns_attempt::{failure_rcode_to_net_error, traffic_annotation, DnsAttempt};
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::net_log_values::net_log_binary_value;
use net_socket_s1::datagram_client_socket::DatagramClientSocket;

/// The query, as `DnsResponse::InitParse` reads it. The query of `net-dns-s4`
/// returns `Option`s, which are `Some` for every query built or parsed by that
/// crate, so the `None` case reads as zero here.
struct QueryForParse<'a>(&'a DnsQuery);

impl ResponseDnsQuery for QueryForParse<'_> {
    fn id(&self) -> u16 {
        self.0.id().unwrap_or_default()
    }

    fn qname(&self) -> &[u8] {
        self.0.qname().unwrap_or_default()
    }

    fn qtype(&self) -> u16 {
        self.0.qtype().unwrap_or_default()
    }

    fn question(&self) -> &[u8] {
        self.0.question().unwrap_or_default()
    }

    fn from_question(_id: u16, _qname: &[u8], _qtype: u16) -> Self
    where
        Self: Sized,
    {
        unreachable!("DnsUDPAttempt only reads queries")
    }
}

/// The states of the attempt. C++ `DnsUDPAttempt::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    ConnectComplete,
    SendQuery,
    SendQueryComplete,
    ReadResponse,
    ReadResponseComplete,
    /// No step is next: the attempt is idle (`STATE_NONE`).
    None,
}

/// The fields of the C++ class. They are shared with the socket callbacks.
struct Core {
    /// A weak handle to this state, which the socket callbacks use.
    this: Weak<RefCell<Core>>,
    /// `server_index_` of the base class `DnsAttempt`.
    server_index: usize,
    /// `next_state_`.
    next_state: State,
    /// `socket_`.
    socket: Box<dyn DatagramClientSocket>,
    /// `server_`.
    server: IPEndPoint,
    /// `query_`.
    query: Rc<DnsQuery>,
    /// `udp_tracker_`. It is owned by the session, which outlives the attempt.
    udp_tracker: Rc<RefCell<DnsUdpTracker>>,
    /// `response_`.
    response: Option<Rc<DnsResponse>>,
    /// `read_size_`: the bytes that the last read returned.
    read_size: i32,
    /// `callback_`: taken when the attempt completes.
    callback: Option<CompletionOnceCallback>,
}

/// An implementation of [`DnsAttempt`] over a UDP transport. C++
/// `DnsUDPAttempt`.
pub struct DnsUDPAttempt {
    core: Rc<RefCell<Core>>,
}

/// `base::BindOnce(&DnsUDPAttempt::OnIOComplete, base::Unretained(this))`. The
/// callback holds a weak handle, so nothing is kept alive once the attempt is
/// dropped.
fn io_complete_callback(this: Weak<RefCell<Core>>) -> CompletionOnceCallback {
    Box::new(move |rv| {
        if let Some(core) = this.upgrade() {
            on_io_complete(&core, rv);
        }
    })
}

/// `DnsUDPAttempt::OnIOComplete(rv)`. The user callback runs after the state is
/// unborrowed, so it may call the attempt.
fn on_io_complete(core: &Rc<RefCell<Core>>, rv: i32) {
    let (rv, callback) = {
        let mut state = core.borrow_mut();
        let rv = state.do_loop(rv);
        if rv != ERR_IO_PENDING {
            (rv, state.callback.take())
        } else {
            (rv, None)
        }
    };
    if let Some(callback) = callback {
        callback(rv);
    }
}

impl DnsUDPAttempt {
    /// `DnsUDPAttempt(server_index, socket, server, query, udp_tracker)`.
    pub fn new(
        server_index: usize,
        socket: Box<dyn DatagramClientSocket>,
        server: IPEndPoint,
        query: Rc<DnsQuery>,
        udp_tracker: Rc<RefCell<DnsUdpTracker>>,
    ) -> Self {
        let core = Rc::new_cyclic(|this| {
            RefCell::new(Core {
                this: this.clone(),
                server_index,
                next_state: State::None,
                socket,
                server,
                query,
                udp_tracker,
                response: None,
                read_size: 0,
                callback: None,
            })
        });
        Self { core }
    }
}

impl DnsAttempt for DnsUDPAttempt {
    fn server_index(&self) -> usize {
        self.core.borrow().server_index
    }

    /// `Start(callback)`. The start time of C++ is not kept, because nothing
    /// reads it in this file.
    fn start(&mut self, callback: CompletionOnceCallback) -> i32 {
        let mut state = self.core.borrow_mut();
        debug_assert_eq!(State::None, state.next_state);
        state.callback = Some(callback);
        state.next_state = State::ConnectComplete;

        let server = state.server.clone();
        let this = state.this.clone();
        let rv = state
            .socket
            .connect_async(&server, io_complete_callback(this));
        if rv == ERR_IO_PENDING {
            return rv;
        }
        state.do_loop(rv)
    }

    fn get_query(&self) -> Option<Rc<DnsQuery>> {
        Some(Rc::clone(&self.core.borrow().query))
    }

    /// `GetResponse()`: the response, but only if it is valid.
    fn get_response(&self) -> Option<Rc<DnsResponse>> {
        self.core
            .borrow()
            .response
            .as_ref()
            .filter(|response| response.is_valid())
            .map(Rc::clone)
    }

    /// `GetRawResponseBufferForLog()`: the bytes that were read, as a NetLog
    /// value. It is null when no response was read.
    fn get_raw_response_buffer_for_log(&self) -> Value {
        let state = self.core.borrow();
        let Some(response) = state.response.as_ref() else {
            return Value::Null;
        };
        let Some(buffer) = response.io_buffer() else {
            return Value::Null;
        };
        let span = buffer.span();
        let size = usize::try_from(state.read_size).unwrap_or(0);
        net_log_binary_value(span.get(..size).unwrap_or(span))
    }

    fn get_socket_net_log_source(&self) -> NetLogSource {
        *self.core.borrow().socket.net_log().source()
    }

    fn is_pending(&self) -> bool {
        self.core.borrow().next_state != State::None
    }
}

impl Core {
    /// `DoLoop(result)`: runs the steps until one is pending or no step is next.
    fn do_loop(&mut self, result: i32) -> i32 {
        assert_ne!(State::None, self.next_state, "DoLoop without a next state");
        let mut rv = result;
        loop {
            let state = self.next_state;
            self.next_state = State::None;
            rv = match state {
                State::ConnectComplete => self.do_connect_complete(rv),
                State::SendQuery => self.do_send_query(rv),
                State::SendQueryComplete => self.do_send_query_complete(rv),
                State::ReadResponse => self.do_read_response(),
                State::ReadResponseComplete => self.do_read_response_complete(rv),
                State::None => {
                    // `NOTREACHED()`: a state is always set before the loop runs it.
                    unreachable!("DnsUDPAttempt ran with no state")
                }
            };
            if rv == ERR_IO_PENDING || self.next_state == State::None {
                break;
            }
        }

        if rv != ERR_IO_PENDING {
            debug_assert_eq!(State::None, self.next_state);
        }
        rv
    }

    fn do_connect_complete(&mut self, rv: i32) -> i32 {
        if rv != OK {
            // DVLOG(1): "Failed to connect socket".
            self.udp_tracker.borrow_mut().record_connection_error(rv);
            return ERR_CONNECTION_REFUSED;
        }
        self.next_state = State::SendQuery;
        OK
    }

    fn do_send_query(&mut self, rv: i32) -> i32 {
        debug_assert_ne!(ERR_IO_PENDING, rv);
        if rv < 0 {
            return rv;
        }
        self.next_state = State::SendQueryComplete;
        // The socket only reads the query, so it gets a copy of the bytes that
        // it can share.
        let query_bytes = self.query.io_buffer().span().to_vec();
        let size = i32::try_from(query_bytes.len()).unwrap_or(i32::MAX);
        let buffer: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(query_bytes));
        let callback = io_complete_callback(self.this.clone());
        self.socket
            .write(buffer, size, callback, &traffic_annotation())
    }

    fn do_send_query_complete(&mut self, rv: i32) -> i32 {
        debug_assert_ne!(ERR_IO_PENDING, rv);
        if rv < 0 {
            return rv;
        }

        // Writing to UDP should not result in a partial datagram.
        if rv != self.query.io_buffer().size() {
            return ERR_MSG_TOO_BIG;
        }

        self.next_state = State::ReadResponse;
        OK
    }

    fn do_read_response(&mut self) -> i32 {
        self.next_state = State::ReadResponseComplete;
        let response = Rc::new(DnsResponse::default());
        let size = i32::try_from(response.io_buffer_size()).unwrap_or(i32::MAX);
        let Some(buffer) = response.io_buffer() else {
            // The default response always has a buffer, so this is not reached.
            return ERR_FAILED;
        };
        self.response = Some(response);
        let callback = io_complete_callback(self.this.clone());
        self.socket.read(buffer, size, callback)
    }

    fn do_read_response_complete(&mut self, rv: i32) -> i32 {
        debug_assert_ne!(ERR_IO_PENDING, rv);
        if rv < 0 {
            return rv;
        }
        self.read_size = rv;

        let query = Rc::clone(&self.query);
        let Some(response) = self.response.as_mut().and_then(Rc::get_mut) else {
            return ERR_DNS_MALFORMED_RESPONSE;
        };
        let parse_result = usize::try_from(rv)
            .map(|nbytes| response.init_parse(nbytes, &QueryForParse(&query)))
            .unwrap_or(false);
        let response_id = response.id();
        let flags = response.flags();
        let rcode = response.rcode();

        if let Ok(local_address) = self.socket.get_local_address() {
            if let Some(query_id) = query.id() {
                self.udp_tracker
                    .borrow_mut()
                    .record_query(local_address.port(), query_id);
            }
        }
        if let (Some(response_id), Some(query_id)) = (response_id, query.id()) {
            self.udp_tracker
                .borrow_mut()
                .record_response_id(query_id, response_id);
        }

        if !parse_result {
            return ERR_DNS_MALFORMED_RESPONSE;
        }
        if flags & FLAG_TC != 0 {
            return ERR_DNS_SERVER_REQUIRES_TCP;
        }
        if rcode != RCODE_NOERROR {
            return failure_rcode_to_net_error(i32::from(rcode));
        }

        OK
    }
}
