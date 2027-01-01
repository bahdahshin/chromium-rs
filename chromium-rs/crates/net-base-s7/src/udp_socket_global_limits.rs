// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/udp_socket_global_limits.{h,cc}`: a process-wide
//! limit on the number of open UDP sockets.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The number of UDP sockets that may be open at once in this process.
const MAX_UDP_SOCKETS: usize = 6000;

/// The count of UDP sockets that are open (`GlobalUDPSocketCounts`).
static GLOBAL_UDP_SOCKET_COUNT: AtomicUsize = AtomicUsize::new(0);

/// `net::OwnedUDPSocketCount`: holds one count of the global limit. The count
/// is released when the value is dropped or reset. A default value holds none.
#[derive(Debug)]
pub struct OwnedUDPSocketCount {
    empty: bool,
}

impl Default for OwnedUDPSocketCount {
    /// The default value is empty (it owns no count).
    fn default() -> Self {
        OwnedUDPSocketCount { empty: true }
    }
}

impl OwnedUDPSocketCount {
    /// `OwnedUDPSocketCount::kMaxUdpSockets`.
    pub const MAX_UDP_SOCKETS: usize = MAX_UDP_SOCKETS;

    /// Returns true if this value does not own a socket count. When it is
    /// empty, dropping it does not change the global count.
    pub fn empty(&self) -> bool {
        self.empty
    }

    /// Resets this value to the empty state. If it owned a count, the global
    /// count is decremented.
    pub fn reset(&mut self) {
        if !self.empty {
            release_socket();
            self.empty = true;
        }
    }
}

impl Drop for OwnedUDPSocketCount {
    fn drop(&mut self) {
        self.reset();
    }
}

/// `TryAcquireGlobalUDPSocketCount`: takes one count of the global limit.
/// The result is empty if the limit has been reached.
#[must_use]
pub fn try_acquire_global_udp_socket_count() -> OwnedUDPSocketCount {
    let success = try_acquire_socket();
    OwnedUDPSocketCount { empty: !success }
}

/// `GetGlobalUDPSocketCountForTesting`.
pub fn get_global_udp_socket_count_for_testing() -> i32 {
    // The count is never more than MAX_UDP_SOCKETS, which fits in an i32.
    i32::try_from(GLOBAL_UDP_SOCKET_COUNT.load(Ordering::SeqCst)).unwrap_or(i32::MAX)
}

/// `GlobalUDPSocketCounts::TryAcquireSocket`.
fn try_acquire_socket() -> bool {
    let previous = GLOBAL_UDP_SOCKET_COUNT.fetch_add(1, Ordering::SeqCst);
    if previous >= MAX_UDP_SOCKETS {
        GLOBAL_UDP_SOCKET_COUNT.fetch_sub(1, Ordering::SeqCst);
        return false;
    }
    true
}

/// `GlobalUDPSocketCounts::ReleaseSocket`.
fn release_socket() {
    GLOBAL_UDP_SOCKET_COUNT.fetch_sub(1, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The global count is shared, so the tests that read it run one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    #[test]
    fn default_is_empty() {
        let _guard = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let count = OwnedUDPSocketCount::default();
        assert!(count.empty());
    }

    #[test]
    fn acquire_and_drop_restores_the_count() {
        let _guard = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let before = get_global_udp_socket_count_for_testing();
        let owned = try_acquire_global_udp_socket_count();
        assert!(!owned.empty());
        assert_eq!(get_global_udp_socket_count_for_testing(), before + 1);
        drop(owned);
        assert_eq!(get_global_udp_socket_count_for_testing(), before);
    }

    #[test]
    fn reset_releases_and_makes_empty() {
        let _guard = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let before = get_global_udp_socket_count_for_testing();
        let mut owned = try_acquire_global_udp_socket_count();
        owned.reset();
        assert!(owned.empty());
        assert_eq!(get_global_udp_socket_count_for_testing(), before);
        // A second reset releases nothing.
        owned.reset();
        assert_eq!(get_global_udp_socket_count_for_testing(), before);
    }

    #[test]
    fn limit_is_enforced_and_failed_acquire_is_empty() {
        let _guard = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let before = get_global_udp_socket_count_for_testing();
        let mut held = Vec::new();
        while usize::try_from(get_global_udp_socket_count_for_testing()).unwrap_or(0)
            < OwnedUDPSocketCount::MAX_UDP_SOCKETS
        {
            held.push(try_acquire_global_udp_socket_count());
        }
        let refused = try_acquire_global_udp_socket_count();
        assert!(refused.empty());
        assert_eq!(
            get_global_udp_socket_count_for_testing(),
            i32::try_from(OwnedUDPSocketCount::MAX_UDP_SOCKETS).unwrap_or(i32::MAX)
        );
        drop(refused);
        held.clear();
        assert_eq!(get_global_udp_socket_count_for_testing(), before);
    }
}
