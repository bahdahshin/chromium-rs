// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/client_socket_pool.h` and `net/socket/client_socket_pool.cc`.
//!
//! Only part of this file is here. `ClientSocketPool` and `GroupId` need
//! `SecureDnsPolicy` (`net/dns/public`), `ClientSocketHandle`,
//! `ConnectJobFactory` and `SSLConfig::CertAndStatus`, and none of those has a
//! crate yet. Their rows in `PORTED.tsv` say so.

use std::sync::atomic::{AtomicI64, Ordering};

use chromium_base::time::TimeDelta;
use net_base_s5::privacy_mode::PrivacyMode;

/// A pool that owns sockets above another pool, and can close its idle ones.
/// `HigherLayeredPool` in C++.
pub trait HigherLayeredPool {
    /// Closes one idle connection. Returns true if one was closed.
    fn close_one_idle_connection(&mut self) -> bool;
}

/// A pool that other pools can sit above.
pub trait LowerLayeredPool {
    /// Returns true if the pool cannot open sockets right now.
    fn is_stalled(&self) -> bool;

    /// Records that `higher_pool` uses this pool.
    fn add_higher_layered_pool(&mut self, higher_pool: &mut dyn HigherLayeredPool);

    /// Records that `higher_pool` no longer uses this pool.
    fn remove_higher_layered_pool(&mut self, higher_pool: &mut dyn HigherLayeredPool);
}

/// The default time an idle socket that was used stays in the pool: 300 seconds.
const DEFAULT_USED_IDLE_SOCKET_TIMEOUT_S: i64 = 300;

/// The time, in seconds, that a used idle socket stays in a pool.
static USED_IDLE_SOCKET_TIMEOUT_S: AtomicI64 = AtomicI64::new(DEFAULT_USED_IDLE_SOCKET_TIMEOUT_S);

/// Returns how long a used idle socket stays in a pool.
pub fn used_idle_socket_timeout() -> TimeDelta {
    TimeDelta::from_secs(USED_IDLE_SOCKET_TIMEOUT_S.load(Ordering::Relaxed))
}

/// Sets how long a used idle socket stays in a pool. The timeout must be at
/// least one second. The C++ checks this with `DCHECK_GT`, so this port does
/// the same with a debug assertion.
pub fn set_used_idle_socket_timeout(timeout: TimeDelta) {
    debug_assert!(timeout.in_secs() > 0);
    USED_IDLE_SOCKET_TIMEOUT_S.store(timeout.in_secs(), Ordering::Relaxed);
}

/// Returns the prefix of a group ID for `privacy_mode`.
pub fn get_privacy_mode_group_id_prefix(privacy_mode: PrivacyMode) -> &'static str {
    match privacy_mode {
        PrivacyMode::Disabled => "",
        PrivacyMode::Enabled => "pm/",
        PrivacyMode::EnabledWithoutClientCerts => "pmwocc/",
        PrivacyMode::EnabledPartitionedStateAllowed => "pmpsa/",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_mode_prefixes() {
        assert_eq!(get_privacy_mode_group_id_prefix(PrivacyMode::Disabled), "");
        assert_eq!(
            get_privacy_mode_group_id_prefix(PrivacyMode::Enabled),
            "pm/"
        );
        assert_eq!(
            get_privacy_mode_group_id_prefix(PrivacyMode::EnabledWithoutClientCerts),
            "pmwocc/"
        );
        assert_eq!(
            get_privacy_mode_group_id_prefix(PrivacyMode::EnabledPartitionedStateAllowed),
            "pmpsa/"
        );
    }

    #[test]
    fn used_idle_socket_timeout_round_trip() {
        assert_eq!(used_idle_socket_timeout(), TimeDelta::from_secs(300));
        set_used_idle_socket_timeout(TimeDelta::from_secs(42));
        assert_eq!(used_idle_socket_timeout(), TimeDelta::from_secs(42));
        set_used_idle_socket_timeout(TimeDelta::from_secs(DEFAULT_USED_IDLE_SOCKET_TIMEOUT_S));
    }
}
