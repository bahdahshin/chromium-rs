// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/read_multiple_emulator.h` and `.cc`.
//!
//! `ReadMultipleEmulator` gives a datagram socket that has no `ReadMultiple`
//! of its own the same result: one datagram per call, with its TOS byte, so
//! that QUIC can read the ECN codepoint.
//!
//! The socket is shared as `Rc<RefCell<dyn DatagramClientSocket>>`, since the
//! completion callback needs the socket to read the TOS of the datagram. The
//! callback holds a `Weak` to the socket, and a `Weak` to the emulator's
//! liveness token, in place of the C++ `WeakPtr` to the emulator.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_base_s2::net_error_list::{Error, ERR_ABORTED};
use net_base_s4::io_buffer::IOBuffer;
use net_socket_s1::datagram_client_socket::{
    DatagramClientSocket, DatagramMetadata, DatagramsMetadata,
};
use net_socket_s1::diff_serv_code_point::{dscp_and_ecn_to_tos, DscpAndEcn};

/// The socket that the emulator reads from. It is shared with the callbacks.
pub type SharedDatagramSocket = Rc<RefCell<dyn DatagramClientSocket>>;

/// The callback of [`ReadMultipleEmulator::read_multiple`].
pub type ReadMultipleCallback = Box<dyn FnOnce(Result<DatagramsMetadata, Error>)>;

/// Reads datagrams one at a time on a socket that has no `ReadMultiple`.
pub struct ReadMultipleEmulator {
    socket: SharedDatagramSocket,
    /// Alive as long as the emulator. The callbacks hold a `Weak` to it, so a
    /// callback does nothing once the emulator is gone.
    alive: Rc<()>,
}

impl ReadMultipleEmulator {
    /// `socket` must outlive the reads, as the C++ requires.
    pub fn new(socket: SharedDatagramSocket) -> Self {
        Self {
            socket,
            alive: Rc::new(()),
        }
    }

    /// `ReadMultiple`. Returns the result now when the read completes during
    /// the call. Otherwise the result is `ERR_IO_PENDING` from the socket, and
    /// `callback` gets the result later.
    pub fn read_multiple(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: usize,
        maximum_packet_size: usize,
        callback: ReadMultipleCallback,
    ) -> Result<DatagramsMetadata, Error> {
        let weak_socket = Rc::downgrade(&self.socket);
        let weak_alive = Rc::downgrade(&self.alive);
        let adapted_callback: Box<dyn FnOnce(i32)> = Box::new(move |rv| {
            // The C++ WeakPtr to the emulator. Without the emulator the
            // callback is dropped, and does not run.
            if weak_alive.upgrade().is_none() {
                return;
            }
            callback(on_read_complete(&weak_socket, rv));
        });
        let read_len = buf_len.min(maximum_packet_size);
        // The C++ checked_cast CHECKs that the length fits in an int.
        let read_len = i32::try_from(read_len).expect("the read length fits in an int");
        let rv = self
            .socket
            .borrow_mut()
            .read(buf, read_len, adapted_callback);
        if rv < 0 {
            return Err(rv);
        }
        // The TOS of the datagram just returned by the synchronous read.
        let tos = self.socket.borrow().get_last_tos();
        Ok(datagram_metadata(rv, tos))
    }
}

/// `ReadMultipleEmulator::OnReadComplete`: the result of the read, as an
/// asynchronous completion.
fn on_read_complete(
    weak_socket: &Weak<RefCell<dyn DatagramClientSocket>>,
    rv: i32,
) -> Result<DatagramsMetadata, Error> {
    if rv < 0 {
        return Err(rv);
    }
    // The C++ requires the socket to outlive the read. If it is gone, the read
    // reports that it was aborted, since the TOS cannot be read.
    let Some(socket) = weak_socket.upgrade() else {
        return Err(ERR_ABORTED);
    };
    // See `read_multiple`: preserve the TOS of the datagram just read, for ECN.
    let tos = socket.borrow().get_last_tos();
    Ok(datagram_metadata(rv, tos))
}

/// The metadata of one datagram at offset zero, of `rv` bytes, with its TOS.
fn datagram_metadata(rv: i32, tos: DscpAndEcn) -> DatagramsMetadata {
    // The C++ CHECKs that the TOS has no "no change" part. The socket does not
    // report one, so that case is a bug in the socket.
    let tos = dscp_and_ecn_to_tos(tos.dscp, tos.ecn)
        .expect("the TOS of a received datagram has no no-change part");
    vec![DatagramMetadata {
        offset: 0,
        length: usize::try_from(rv).unwrap_or(0),
        tos,
    }]
}
