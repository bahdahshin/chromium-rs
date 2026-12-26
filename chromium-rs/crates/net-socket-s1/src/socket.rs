// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socket.h` and `net/socket/socket.cc`.
//!
//! The C++ base class holds the DNS aliases. The Rust trait gets them through
//! [`SocketBase`], which every implementation holds.

use std::collections::BTreeSet;
use std::rc::Rc;

use net_base_s2::net_errors::ERR_READ_IF_READY_NOT_IMPLEMENTED;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::IOBuffer;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;

/// The state every socket keeps: its DNS aliases.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SocketBase {
    /// DNS aliases of the remote endpoint. Stored because sockets can be reused.
    dns_aliases: BTreeSet<String>,
}

impl SocketBase {
    /// Creates a base with no DNS aliases.
    pub fn new() -> Self {
        Self::default()
    }
}

/// A socket that reads and writes bytes.
pub trait Socket {
    /// The state shared by all sockets.
    fn base(&self) -> &SocketBase;

    /// The state shared by all sockets, for changes.
    fn base_mut(&mut self) -> &mut SocketBase;

    /// Reads up to `buf_len` bytes into `buf`. Returns the number of bytes read,
    /// zero at end of file, or a negative net error. `ERR_IO_PENDING` means
    /// `callback` gets the result later, and the socket keeps `buf` until then.
    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32;

    /// Reads without blocking. Returns `ERR_READ_IF_READY_NOT_IMPLEMENTED` by
    /// default, and the caller then uses [`Socket::read`]. When the read cannot
    /// finish now, returns `ERR_IO_PENDING` without keeping `buf`, and
    /// `callback` gets `OK` when data can be read.
    fn read_if_ready(
        &mut self,
        _buf: Rc<dyn IOBuffer>,
        _buf_len: i32,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        ERR_READ_IF_READY_NOT_IMPLEMENTED
    }

    /// Cancels a pending [`Socket::read_if_ready`]. Returns
    /// `ERR_READ_IF_READY_NOT_IMPLEMENTED` by default.
    fn cancel_read_if_ready(&mut self) -> i32 {
        ERR_READ_IF_READY_NOT_IMPLEMENTED
    }

    /// Writes up to `buf_len` bytes from `buf`. The write may be partial. Returns
    /// the number of bytes written or a negative net error. `ERR_IO_PENDING` means
    /// `callback` gets the result later.
    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        traffic_annotation: &NetworkTrafficAnnotationTag,
    ) -> i32;

    /// Sets the receive buffer size in bytes. Returns a net error code.
    fn set_receive_buffer_size(&mut self, size: i32) -> i32;

    /// Sets the send buffer size in bytes. Returns a net error code.
    fn set_send_buffer_size(&mut self, size: i32) -> i32;

    /// Sets the DNS aliases. A single empty alias means "no aliases", as the C++
    /// does for tests that pass an empty canonical name.
    fn set_dns_aliases(&mut self, aliases: BTreeSet<String>) {
        if aliases.len() == 1 && aliases.iter().all(String::is_empty) {
            self.base_mut().dns_aliases.clear();
            return;
        }
        self.base_mut().dns_aliases = aliases;
    }

    /// Returns the DNS aliases of the remote endpoint.
    fn get_dns_aliases(&self) -> &BTreeSet<String> {
        &self.base().dns_aliases
    }
}
