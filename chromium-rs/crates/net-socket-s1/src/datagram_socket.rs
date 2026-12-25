// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/datagram_socket.h`.
//!
//! Functions that return a net error code return `Result<(), i32>`, where the
//! `Err` holds the code. Functions with an output parameter return a `Result`
//! with the value.

use net_base_s2::ip_endpoint::IPEndPoint;
use net_extras_s1::net_log_with_source::NetLogWithSource;

use crate::diff_serv_code_point::{DiffServCodePoint, DscpAndEcn, EcnCodePoint};

/// The type of source port binding to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindType {
    RandomBind,
    DefaultBind,
}

/// A UDP socket.
pub trait DatagramSocket {
    /// Closes the socket.
    fn close(&mut self);

    /// Returns the remote address of the socket.
    fn get_peer_address(&self) -> Result<IPEndPoint, i32>;

    /// Returns the local address of the socket, like `getsockname`.
    fn get_local_address(&self) -> Result<IPEndPoint, i32>;

    /// Switches to non-blocking IO. Must be called right after construction and
    /// before other calls.
    fn use_non_blocking_io(&mut self);

    /// Asks that packets sent by this socket are not fragmented, by the host or
    /// by routers. The socket stays usable if this fails.
    fn set_do_not_fragment(&mut self) -> Result<(), i32>;

    /// Asks that packets received by this socket have the ECN bits set.
    fn set_recv_tos(&mut self) -> Result<(), i32>;

    /// Sets both parts of the TOS byte. `DSCP_NO_CHANGE` or `ECN_NO_CHANGE`
    /// keeps the existing part.
    fn set_tos(&mut self, dscp: DiffServCodePoint, ecn: EcnCodePoint) -> Result<(), i32>;

    /// If `confirm` is true, the MSG_CONFIRM flag is passed to later writes when
    /// the platform supports it.
    fn set_msg_confirm(&mut self, confirm: bool);

    /// Returns the NetLog of this socket.
    fn net_log(&self) -> &NetLogWithSource<'_>;

    /// Returns the TOS byte of the last received datagram, or zero when the
    /// socket cannot report it.
    fn get_last_tos(&self) -> DscpAndEcn;
}
