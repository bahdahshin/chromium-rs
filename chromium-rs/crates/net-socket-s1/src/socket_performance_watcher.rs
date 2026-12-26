// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socket_performance_watcher.h`.

use chromium_base::time::TimeDelta;

/// Watches the performance of one socket, and receives its round-trip times.
pub trait SocketPerformanceWatcher {
    /// Returns true if this watcher wants an updated RTT estimate, which is
    /// then passed to [`SocketPerformanceWatcher::on_updated_rtt_available`].
    fn should_notify_updated_rtt(&self) -> bool;

    /// Receives an updated transport layer RTT from this device to the remote
    /// endpoint. It is called right after the observation is made. It is not
    /// called every time an RTT is available, because the socket may throttle
    /// the calls.
    fn on_updated_rtt_available(&mut self, rtt: TimeDelta);

    /// Called when this watcher is reused for a socket on a different
    /// transport layer connection with the same protocol.
    fn on_connection_changed(&mut self);
}
