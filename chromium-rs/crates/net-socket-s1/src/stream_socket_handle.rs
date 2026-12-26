// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/stream_socket_handle.h` and
//! `net/socket/stream_socket_handle.cc`.
//!
//! The C++ class has pure virtual methods, which subclasses implement. Those
//! are the [`PooledSocketHandle`] trait.

use net_base_s2::load_timing_info::{ConnectTiming, LoadTimingInfo};
use net_ssl_s1::resolution_details::ResolutionDetails;

use crate::client_socket_pool::HigherLayeredPool;
use crate::stream_socket::StreamSocket;

/// How a socket was reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SocketReuseType {
    /// An unused socket that just finished connecting.
    #[default]
    Unused,
    /// An unused socket that has been idle for a while.
    UnusedIdle,
    /// A socket that was used before.
    ReusedIdle,
}

/// The number of [`SocketReuseType`] values. Mirrors `kNumTypes`.
pub const NUM_SOCKET_REUSE_TYPES: usize = 3;

/// The methods of a socket handle that its subclasses implement.
pub trait PooledSocketHandle {
    /// Resets the handle to its pool's initial state.
    fn reset(&mut self);

    /// Returns true if the pool that owns the handle is stalled.
    fn is_pool_stalled(&self) -> bool;
}

/// A handle to a socket that a pool owns.
#[derive(Default)]
pub struct StreamSocketHandle {
    is_initialized: bool,
    socket: Option<Box<dyn StreamSocket>>,
    reuse_type: SocketReuseType,
    connect_timing: ConnectTiming,
    resolution_details: Option<ResolutionDetails>,
}

impl StreamSocketHandle {
    /// Creates an empty handle.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true if the handle has been initialized.
    pub fn is_initialized(&self) -> bool {
        self.is_initialized
    }

    /// Sets whether the handle has been initialized. Used by subclasses.
    pub fn set_is_initialized(&mut self, is_initialized: bool) {
        self.is_initialized = is_initialized;
    }

    /// Returns how the host was resolved, if known.
    pub fn resolution_details(&self) -> Option<&ResolutionDetails> {
        self.resolution_details.as_ref()
    }

    /// Sets how the host was resolved.
    pub fn set_resolution_details(&mut self, details: Option<ResolutionDetails>) {
        self.resolution_details = details;
    }

    /// Returns the socket, if any.
    pub fn socket(&self) -> Option<&dyn StreamSocket> {
        self.socket.as_deref()
    }

    /// Returns the socket, if any, for changes.
    pub fn socket_mut(&mut self) -> Option<&mut dyn StreamSocket> {
        match self.socket.as_mut() {
            Some(socket) => {
                let socket: &mut dyn StreamSocket = socket.as_mut();
                Some(socket)
            }
            None => None,
        }
    }

    /// Replaces the socket. The old one is dropped.
    pub fn set_socket(&mut self, socket: Box<dyn StreamSocket>) {
        self.socket = Some(socket);
    }

    /// Takes the socket out of the handle, leaving none.
    pub fn pass_socket(&mut self) -> Option<Box<dyn StreamSocket>> {
        self.socket.take()
    }

    /// Fills in `load_timing_info` for the socket. Returns false if there is no
    /// socket, and then changes nothing. The connect times are only filled in
    /// for a socket that was not reused.
    pub fn get_load_timing_info(
        &self,
        is_reused: bool,
        load_timing_info: &mut LoadTimingInfo,
    ) -> bool {
        let Some(socket) = self.socket.as_deref() else {
            return false;
        };
        load_timing_info.socket_log_id = socket.net_log().source().id;
        load_timing_info.socket_reused = is_reused;
        if is_reused {
            return true;
        }
        load_timing_info.connect_timing = self.connect_timing;
        true
    }

    /// Returns how the socket was reused.
    pub fn reuse_type(&self) -> SocketReuseType {
        self.reuse_type
    }

    /// Sets how the socket was reused.
    pub fn set_reuse_type(&mut self, reuse_type: SocketReuseType) {
        self.reuse_type = reuse_type;
    }

    /// Returns the connect times.
    pub fn connect_timing(&self) -> &ConnectTiming {
        &self.connect_timing
    }

    /// Sets the connect times.
    pub fn set_connect_timing(&mut self, connect_timing: ConnectTiming) {
        self.connect_timing = connect_timing;
    }

    /// Records that `pool` sits above this handle. The C++ body is empty, so
    /// this does nothing.
    pub fn add_higher_layered_pool(&mut self, _pool: &mut dyn HigherLayeredPool) {}

    /// Records that `pool` no longer sits above this handle. The C++ body is
    /// empty, so this does nothing.
    pub fn remove_higher_layered_pool(&mut self, _pool: &mut dyn HigherLayeredPool) {}
}
