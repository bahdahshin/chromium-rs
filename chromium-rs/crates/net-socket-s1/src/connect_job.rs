// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of `net/socket/connect_job.h` that do not need the
//! classes that have no crate yet.
//!
//! `ConnectJob` in C++ is a class with state and pure virtual methods. Here the
//! state is [`ConnectJobBase`], which has the accessors, and the pure virtual
//! methods are the required methods of the [`ConnectJob`] trait. The bodies of
//! `ConnectJob::Connect` and the other non-inline methods are in
//! `connect_job.cc`, which is not in this slice.
//!
//! Not here: `CommonConnectJobParams`, which holds pointers to `HostResolver`,
//! `HttpAuthCache`, `QuicSessionPool`, `SpdySessionPool` and other classes with
//! no crate yet. The delegate, which gets the job and an `HttpResponseInfo`.
//! `GetResolveErrorInfo`, which needs `ResolveErrorInfo`.

use chromium_base::time::TimeDelta;
use net_base_s2::load_timing_info::ConnectTiming;
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::load_states::LoadState;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;

use crate::socket_tag::SocketTag;
use crate::stream_socket::StreamSocket;

/// The state that every connect job keeps, with its accessors.
pub struct ConnectJobBase<'a> {
    /// How long the job may take before it times out.
    pub timeout_duration: TimeDelta,
    /// The priority of the job.
    pub priority: RequestPriority,
    /// The tag for the socket that the job makes.
    pub socket_tag: SocketTag,
    /// The NetLog of the job.
    pub net_log: NetLogWithSource<'a>,
    /// The event that the job logs while it connects.
    pub net_log_connect_event_type: NetLogEventType,
    /// The socket, once the job has one.
    pub socket: Option<Box<dyn StreamSocket>>,
    /// The times of the connect steps.
    pub connect_timing: ConnectTiming,
}

impl ConnectJobBase<'_> {
    /// Returns the priority of the job.
    pub fn priority(&self) -> RequestPriority {
        self.priority
    }

    /// Returns the NetLog of the job.
    pub fn net_log(&self) -> &NetLogWithSource<'_> {
        &self.net_log
    }

    /// Returns the tag for the socket.
    pub fn socket_tag(&self) -> &SocketTag {
        &self.socket_tag
    }

    /// Returns the socket, if the job has one.
    pub fn socket(&self) -> Option<&dyn StreamSocket> {
        self.socket.as_deref()
    }

    /// Returns the times of the connect steps.
    pub fn connect_timing(&self) -> &ConnectTiming {
        &self.connect_timing
    }
}

/// A job that connects a socket. The pure virtual methods are required.
pub trait ConnectJob {
    /// The state of the job.
    fn base(&self) -> &ConnectJobBase<'_>;

    /// Returns the load state of the job.
    fn get_load_state(&self) -> LoadState;

    /// Returns true if the job has a connection established, even if it failed
    /// later.
    fn has_established_connection(&self) -> bool;

    /// Starts the connection. Implemented by each kind of job.
    fn connect_internal(&mut self) -> i32;

    /// Applies a new priority to the work the job started. Implemented by each
    /// kind of job.
    fn change_priority_internal(&mut self, priority: RequestPriority);
}
