// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/client_socket_handle.h` and `.cc`.
//!
//! Only the state and the accessors of `ClientSocketHandle` are ported here.
//! Its pool-facing methods need `ClientSocketPool` (the request, release and
//! idle socket API) and `ConnectJob`'s error accessors. Neither is ported in
//! any crate yet, so those methods are not ported.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use net_base_s2::net_error_list::OK;
use net_dns_s1::resolve_error_info::ResolveErrorInfo;
use net_socket_s1::connection_attempts::ConnectionAttempts;
use net_socket_s1::stream_socket_handle::{SocketReuseType, StreamSocketHandle};
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;

/// `ClientSocketHandle`: a handle to a socket that a `ClientSocketPool` owns.
///
/// The C++ class derives from `StreamSocketHandle`. Here the base is a field.
/// The group id, the pool pointer, the completion callback and the requesting
/// net log source are not in this struct yet, because their types are not
/// ported.
pub struct ClientSocketHandle {
    /// The `StreamSocketHandle` base class.
    stream_socket_handle: StreamSocketHandle,
    /// Idle time of the socket, when it was reused.
    idle_time: TimeDelta,
    /// The generation of the group the socket belongs to, or -1.
    group_generation: i64,
    /// The resolution error of the last connection attempt.
    resolve_error_info: ResolveErrorInfo,
    /// True if the last connection attempt failed with an SSL error.
    is_ssl_error: bool,
    /// The server criteria for a client certificate, if it was requested.
    ssl_cert_request_info: Option<Rc<SSLCertRequestInfo>>,
    /// The connection attempts of the last connection.
    connection_attempts: ConnectionAttempts,
}

impl Default for ClientSocketHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl ClientSocketHandle {
    /// The default constructor.
    pub fn new() -> Self {
        Self {
            stream_socket_handle: StreamSocketHandle::new(),
            idle_time: TimeDelta::ZERO,
            group_generation: -1,
            resolve_error_info: ResolveErrorInfo::new(OK, false),
            is_ssl_error: false,
            ssl_cert_request_info: None,
            connection_attempts: ConnectionAttempts::new(),
        }
    }

    /// Returns the `StreamSocketHandle` base class.
    pub fn stream_socket_handle(&self) -> &StreamSocketHandle {
        &self.stream_socket_handle
    }

    /// Returns the `StreamSocketHandle` base class, for changes.
    pub fn stream_socket_handle_mut(&mut self) -> &mut StreamSocketHandle {
        &mut self.stream_socket_handle
    }

    /// `set_idle_time`.
    pub fn set_idle_time(&mut self, idle_time: TimeDelta) {
        self.idle_time = idle_time;
    }

    /// `set_group_generation`.
    pub fn set_group_generation(&mut self, group_generation: i64) {
        self.group_generation = group_generation;
    }

    /// `set_is_ssl_error`.
    pub fn set_is_ssl_error(&mut self, is_ssl_error: bool) {
        self.is_ssl_error = is_ssl_error;
    }

    /// `set_ssl_cert_request_info`.
    pub fn set_ssl_cert_request_info(
        &mut self,
        ssl_cert_request_info: Option<Rc<SSLCertRequestInfo>>,
    ) {
        self.ssl_cert_request_info = ssl_cert_request_info;
    }

    /// `set_connection_attempts`.
    pub fn set_connection_attempts(&mut self, attempts: &ConnectionAttempts) {
        self.connection_attempts = attempts.clone();
    }

    /// `resolve_error_info`.
    pub fn resolve_error_info(&self) -> ResolveErrorInfo {
        self.resolve_error_info
    }

    /// `is_ssl_error`. The C++ code DCHECKs that there is no socket.
    pub fn is_ssl_error(&self) -> bool {
        debug_assert!(self.stream_socket_handle.socket().is_none());
        self.is_ssl_error
    }

    /// `ssl_cert_request_info`.
    pub fn ssl_cert_request_info(&self) -> Option<Rc<SSLCertRequestInfo>> {
        self.ssl_cert_request_info.clone()
    }

    /// `connection_attempts`.
    pub fn connection_attempts(&self) -> &ConnectionAttempts {
        &self.connection_attempts
    }

    /// `group_generation`.
    pub fn group_generation(&self) -> i64 {
        self.group_generation
    }

    /// `is_reused`: true if the socket was an idle socket that was reused.
    pub fn is_reused(&self) -> bool {
        self.stream_socket_handle.reuse_type() == SocketReuseType::ReusedIdle
    }

    /// `idle_time`.
    pub fn idle_time(&self) -> TimeDelta {
        self.idle_time
    }

    /// `ClientSocketHandle::ResetErrorState`: clears the error state of the last
    /// connection attempt.
    pub fn reset_error_state(&mut self) {
        self.resolve_error_info = ResolveErrorInfo::new(OK, false);
        self.is_ssl_error = false;
        self.ssl_cert_request_info = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_handle_has_no_error_state() {
        let handle = ClientSocketHandle::new();
        assert_eq!(handle.group_generation(), -1);
        assert_eq!(handle.idle_time(), TimeDelta::ZERO);
        assert!(!handle.is_reused());
        assert!(handle.connection_attempts().is_empty());
        assert!(handle.ssl_cert_request_info().is_none());
        assert_eq!(
            handle.resolve_error_info(),
            ResolveErrorInfo::new(OK, false)
        );
    }

    #[test]
    fn setters_are_seen_by_getters() {
        let mut handle = ClientSocketHandle::default();
        handle.set_idle_time(TimeDelta::from_secs(3));
        handle.set_group_generation(9);
        handle.set_is_ssl_error(true);
        assert_eq!(handle.idle_time(), TimeDelta::from_secs(3));
        assert_eq!(handle.group_generation(), 9);
        assert!(handle.is_ssl_error());
    }

    #[test]
    fn reset_error_state_clears_the_error() {
        let mut handle = ClientSocketHandle::new();
        handle.set_is_ssl_error(true);
        handle.resolve_error_info = ResolveErrorInfo::new(-105, true);
        handle.reset_error_state();
        assert!(!handle.is_ssl_error());
        assert_eq!(
            handle.resolve_error_info(),
            ResolveErrorInfo::new(OK, false)
        );
        assert!(handle.ssl_cert_request_info().is_none());
    }
}
