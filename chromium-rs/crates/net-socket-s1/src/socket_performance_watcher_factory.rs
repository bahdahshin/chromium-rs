// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socket_performance_watcher_factory.h`.
//!
//! The C++ takes `const IPAddress&`. The `IPAddress` type is in `net-base-s1`,
//! which this crate does not depend on yet, so the address type is a parameter
//! `A`. Callers use `net_base_s1::ip_address::IPAddress`.

use crate::socket_performance_watcher::SocketPerformanceWatcher;

/// The transport layer protocol of a watched socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Tcp,
    Quic,
}

/// Creates a [`SocketPerformanceWatcher`] for each new socket.
pub trait SocketPerformanceWatcherFactory<A> {
    /// Creates a watcher for one socket that uses `protocol`. `ip_address` is
    /// the address the socket connects to. Every call returns a new watcher.
    fn create_socket_performance_watcher(
        &self,
        protocol: Protocol,
        ip_address: &A,
    ) -> Box<dyn SocketPerformanceWatcher>;
}
