// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/security_key/security_key_socket.{h,cc}`.
//!
//! The socket carries one request at a time. A request is a 4-byte big-endian
//! length followed by the data. A response has the same framing.
//!
//! The C++ class owns a `net::StreamSocket`, a `base::OneShotTimer` and two
//! `net` buffers. The stream socket is `net_socket_s1::stream_socket`. The
//! timer is the trait [`OneShotTimer`], because it needs the task queue of the
//! caller. Callbacks reach the socket state through a `Weak` pointer, as the
//! C++ callbacks reach `this` through `base::Unretained`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize, StringIOBuffer};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use net_socket_s1::stream_socket::StreamSocket;

/// The number of bytes of the length prefix (`kRequestSizeBytes`).
const REQUEST_SIZE_BYTES: usize = 4;
/// The largest request, without its length prefix (`kMaxRequestLength`).
const MAX_REQUEST_LENGTH: u64 = 16384;
/// The size of the read buffer (`kRequestReadBufferLength`).
const REQUEST_READ_BUFFER_LENGTH: usize = REQUEST_SIZE_BYTES + MAX_REQUEST_LENGTH as usize;
/// The SSH failure code (`kSshError`).
const SSH_ERROR: [u8; 1] = [0x05];

/// The activity timer of the socket (`base::OneShotTimer`). It is started
/// with a timeout and a callback. `reset` restarts the same delay.
pub trait OneShotTimer {
    /// Starts the timer. `on_timeout` runs once, after `delay`, unless the
    /// timer is stopped or reset first.
    fn start(&mut self, delay: TimeDelta, on_timeout: Box<dyn FnOnce()>);
    /// Restarts the timer with the delay of the last `start`.
    fn reset(&mut self);
    /// Returns true while the timer is waiting to fire.
    fn is_running(&self) -> bool;
}

/// The state that the socket callbacks share.
struct State {
    socket: Box<dyn StreamSocket>,
    timer: Box<dyn OneShotTimer>,
    /// Invoked when request data has been read (`request_received_callback_`).
    request_received_callback: Option<Box<dyn FnOnce()>>,
    /// True while a request is being waited for (`waiting_for_request_`).
    waiting_for_request: bool,
    /// True if an error was seen while reading (`socket_read_error_`).
    socket_read_error: bool,
    /// The bytes read so far, including the length prefix (`request_data_`).
    request_data: Vec<u8>,
    /// The response that is being written, with its length prefix. `None`
    /// when no write is pending (`write_buffer_`).
    write_data: Option<Vec<u8>>,
    /// How many bytes of `write_data` were written.
    write_offset: usize,
    /// The read buffer (`read_buffer_`).
    read_buffer: Rc<IOBufferWithSize>,
}

/// `SecurityKeySocket`. Clones share the same socket.
#[derive(Clone)]
pub struct SecurityKeySocket {
    state: Rc<RefCell<State>>,
}

impl SecurityKeySocket {
    /// Creates the socket and starts its activity timer with `timeout`.
    /// `timeout_callback` runs when the timer fires.
    pub fn new(
        socket: Box<dyn StreamSocket>,
        mut timer: Box<dyn OneShotTimer>,
        timeout: TimeDelta,
        timeout_callback: Box<dyn FnOnce()>,
    ) -> Self {
        timer.start(timeout, timeout_callback);
        Self {
            state: Rc::new(RefCell::new(State {
                socket,
                timer,
                request_received_callback: None,
                waiting_for_request: false,
                socket_read_error: false,
                request_data: Vec::new(),
                write_data: None,
                write_offset: 0,
                read_buffer: Rc::new(IOBufferWithSize::new(REQUEST_READ_BUFFER_LENGTH)),
            })),
        }
    }

    /// `GetAndClearRequestData`. Returns false if the request has not yet
    /// completed, or is too large to be processed. Otherwise the data after the
    /// length prefix is written to `data_out`, and the buffer is ready for the
    /// next request.
    pub fn get_and_clear_request_data(&self, data_out: &mut Vec<u8>) -> bool {
        let mut state = self.state.borrow_mut();
        debug_assert!(!state.waiting_for_request);
        if !is_request_complete(&state.request_data) || is_request_too_large(&state.request_data) {
            return false;
        }
        // The request size is not part of the data; don't send it.
        *data_out = state.request_data[REQUEST_SIZE_BYTES..].to_vec();
        state.request_data.clear();
        true
    }

    /// `SendResponse`. Writes the length prefix and `response_data`.
    pub fn send_response(&self, response_data: &[u8]) {
        {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.write_data.is_none());
            let mut response = get_response_length_as_bytes(response_data);
            response.extend_from_slice(response_data);
            state.write_data = Some(response);
            state.write_offset = 0;
        }
        do_write(&self.state);
    }

    /// `SendSshError`. Sends the SSH failure code as a response.
    pub fn send_ssh_error(&self) {
        self.send_response(&SSH_ERROR);
    }

    /// `StartReadingRequest`. `request_received_callback` runs when the request
    /// data is read, or when reading fails. The caller then calls
    /// [`Self::get_and_clear_request_data`].
    pub fn start_reading_request(&self, request_received_callback: Box<dyn FnOnce()>) {
        {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.request_received_callback.is_none());
            state.waiting_for_request = true;
            state.request_received_callback = Some(request_received_callback);
        }
        do_read(&self.state);
    }

    /// `socket_read_error()`.
    pub fn socket_read_error(&self) -> bool {
        self.state.borrow().socket_read_error
    }
}

/// `OnDataWritten`. `result` is the number of bytes written, or a negative
/// error.
fn on_data_written(state: &Rc<RefCell<State>>, result: i32) {
    {
        let mut s = state.borrow_mut();
        if s.write_data.is_none() {
            return;
        }
        if result < 0 {
            // The C++ logs the error and returns. The write buffer stays set.
            return;
        }
        reset_timer(&mut s);
        let total = s.write_data.as_ref().map_or(0, Vec::len);
        s.write_offset = s.write_offset.saturating_add(result as usize).min(total);
        if s.write_offset >= total {
            s.write_data = None;
            return;
        }
    }
    do_write(state);
}

/// `DoWrite`. Writes the bytes that are left of the response.
fn do_write(state: &Rc<RefCell<State>>) {
    let annotation =
        define_network_traffic_annotation(StringLiteralToHash::new("security_key_socket"), "");
    let result = {
        let mut s = state.borrow_mut();
        let Some(data) = s.write_data.as_ref() else {
            return;
        };
        // The bytes that are left. The C++ DrainableIOBuffer keeps the offset.
        let remaining: Vec<u8> = data[s.write_offset.min(data.len())..].to_vec();
        let remaining_len = remaining.len() as i32;
        let buffer: Rc<dyn IOBuffer> = Rc::new(StringIOBuffer::new(remaining));
        let weak: Weak<RefCell<State>> = Rc::downgrade(state);
        s.socket.write(
            buffer,
            remaining_len,
            Box::new(move |result| {
                if let Some(state) = weak.upgrade() {
                    on_data_written(&state, result);
                }
            }),
            &annotation,
        )
    };
    if result != ERR_IO_PENDING {
        on_data_written(state, result);
    }
}

/// `OnDataRead`. `result` is the number of bytes read; zero or less ends the
/// read.
fn on_data_read(state: &Rc<RefCell<State>>, result: i32) {
    if result <= 0 {
        let callback = {
            let mut s = state.borrow_mut();
            if result < 0 {
                s.socket_read_error = true;
            }
            s.waiting_for_request = false;
            s.request_received_callback.take()
        };
        // A callback that was not set is not run.
        if let Some(callback) = callback {
            callback();
        }
        return;
    }
    let complete = {
        let mut s = state.borrow_mut();
        reset_timer(&mut s);
        let read_buffer = Rc::clone(&s.read_buffer);
        let span = read_buffer.span();
        let count = (result as usize).min(span.len());
        let bytes = span[..count].to_vec();
        s.request_data.extend_from_slice(&bytes);
        is_request_complete(&s.request_data)
    };
    if complete {
        let callback = {
            let mut s = state.borrow_mut();
            s.waiting_for_request = false;
            s.request_received_callback.take()
        };
        if let Some(callback) = callback {
            callback();
        }
        return;
    }
    do_read(state);
}

/// `DoRead`. Reads the next bytes of the request.
fn do_read(state: &Rc<RefCell<State>>) {
    let result = {
        let mut s = state.borrow_mut();
        let buffer: Rc<dyn IOBuffer> = s.read_buffer.clone();
        let weak: Weak<RefCell<State>> = Rc::downgrade(state);
        s.socket.read(
            buffer,
            REQUEST_READ_BUFFER_LENGTH as i32,
            Box::new(move |result| {
                if let Some(state) = weak.upgrade() {
                    on_data_read(&state, result);
                }
            }),
        )
    };
    if result != ERR_IO_PENDING {
        on_data_read(state, result);
    }
}

/// `ResetTimer`. Restarts the timer if it is running.
fn reset_timer(state: &mut State) {
    if state.timer.is_running() {
        state.timer.reset();
    }
}

/// `IsRequestComplete`. Requires the length prefix and the whole request.
fn is_request_complete(request_data: &[u8]) -> bool {
    if request_data.len() < REQUEST_SIZE_BYTES {
        return false;
    }
    get_request_length(request_data) <= request_data.len() as u64
}

/// `IsRequestTooLarge`. The length prefix is above the maximum request length.
fn is_request_too_large(request_data: &[u8]) -> bool {
    if request_data.len() < REQUEST_SIZE_BYTES {
        return false;
    }
    get_request_length(request_data) > MAX_REQUEST_LENGTH
}

/// `GetRequestLength`: the length in the prefix plus the prefix itself.
///
/// The C++ computes `(b0 << 24) + ...` in `int`, which is negative when `b0`
/// is 0x80 or more. The sum then wraps to a huge `size_t`. Here the sum is
/// computed in `u64`, so the length is large in the same cases, and both
/// predicates above give the same results.
fn get_request_length(request_data: &[u8]) -> u64 {
    match request_data {
        [b0, b1, b2, b3, ..] => {
            let value = (u64::from(*b0) << 24)
                | (u64::from(*b1) << 16)
                | (u64::from(*b2) << 8)
                | u64::from(*b3);
            value + REQUEST_SIZE_BYTES as u64
        }
        _ => 0,
    }
}

/// `GetResponseLengthAsBytes`: the 4-byte big-endian length of `response`.
fn get_response_length_as_bytes(response: &[u8]) -> Vec<u8> {
    let len = response.len() as i32;
    vec![
        ((len >> 24) & 255) as u8,
        ((len >> 16) & 255) as u8,
        ((len >> 8) & 255) as u8,
        (len & 255) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_length_is_big_endian() {
        assert_eq!(get_response_length_as_bytes(&[]), vec![0, 0, 0, 0]);
        assert_eq!(get_response_length_as_bytes(&[5]), vec![0, 0, 0, 1]);
        assert_eq!(get_response_length_as_bytes(&[0; 0x0102]), vec![0, 0, 1, 2]);
    }

    #[test]
    fn request_length_includes_the_prefix() {
        assert_eq!(get_request_length(&[0, 0, 0, 0]), 4);
        assert_eq!(get_request_length(&[0, 0, 1, 0]), 260);
        assert!(!is_request_complete(&[0, 0, 0]));
        assert!(is_request_complete(&[0, 0, 0, 0]));
        assert!(!is_request_complete(&[0, 0, 0, 2, 9]));
        assert!(is_request_complete(&[0, 0, 0, 2, 9, 8]));
    }

    #[test]
    fn request_too_large_above_the_maximum() {
        // The stated length includes the 4-byte prefix, so 16380 bytes of
        // data make 16384 in total, which is still allowed.
        assert!(!is_request_too_large(&[0, 0, 0x3f, 0xfc]));
        // One byte more is too large.
        assert!(is_request_too_large(&[0, 0, 0x3f, 0xfd]));
        // A length with the top bit set is too large and never complete.
        assert!(is_request_too_large(&[0x80, 0, 0, 0]));
        assert!(!is_request_complete(&[0x80, 0, 0, 0, 1, 2, 3]));
        assert!(!is_request_too_large(&[0xff]));
    }

    #[test]
    fn ssh_error_code() {
        assert_eq!(SSH_ERROR, [0x05]);
    }
}
