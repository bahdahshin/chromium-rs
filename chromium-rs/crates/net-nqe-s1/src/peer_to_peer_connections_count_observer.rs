// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/peer_to_peer_connections_count_observer.h`.

/// `PeerToPeerConnectionsCountObserver`: observes changes in the count of
/// peer to peer connections.
pub trait PeerToPeerConnectionsCountObserver {
    /// Called when there is a change in the count of peer to peer connections.
    fn on_peer_to_peer_connections_count_change(&self, count: u32);
}
