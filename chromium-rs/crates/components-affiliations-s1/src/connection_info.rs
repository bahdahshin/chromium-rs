// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/named_mojo_ipc_server/connection_info.{h,cc}`, for
//! Linux. The Windows fields (`process`, `session_id`) and the Mac audit token
//! are not ported.

/// `base::ProcessId`: a process id, `pid_t` on POSIX.
pub type ProcessId = i32;

/// `ucred` of `<sys/socket.h>`: the credentials of the peer of a Unix socket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ucred {
    /// The process id of the peer.
    pub pid: i32,
    /// The user id of the peer.
    pub uid: u32,
    /// The group id of the peer.
    pub gid: u32,
}

/// `named_mojo_ipc_server::ConnectionInfo`: what the server learns about a
/// connected client.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectionInfo {
    /// The process id of the client (`pid`).
    pub pid: ProcessId,
    /// The credentials of the client (`credentials`).
    pub credentials: Ucred,
}
