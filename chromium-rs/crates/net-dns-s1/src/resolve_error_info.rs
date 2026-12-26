// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/public/resolve_error_info.h and resolve_error_info.cc.

use net_base_s2::net_error_list::OK;

/// `net::ResolveErrorInfo`: a host resolution error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolveErrorInfo {
    /// The net error code. OK on success.
    pub error: i32,
    /// Whether `error` came from a DNS-over-HTTPS lookup. False for answers from
    /// the cache, and always false when `error` is OK. It identifies secure DNS
    /// network failures.
    pub is_secure_network_error: bool,
}

impl Default for ResolveErrorInfo {
    fn default() -> Self {
        Self {
            error: OK,
            is_secure_network_error: false,
        }
    }
}

impl ResolveErrorInfo {
    /// `ResolveErrorInfo(int resolve_error, bool is_secure_network_error)`.
    /// The C++ DCHECK that a secure network error is not OK is not checked here.
    pub fn new(resolve_error: i32, is_secure_network_error: bool) -> Self {
        Self {
            error: resolve_error,
            is_secure_network_error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_ok_and_not_secure() {
        let info = ResolveErrorInfo::default();
        assert_eq!(info.error, OK);
        assert!(!info.is_secure_network_error);
    }

    #[test]
    fn new_sets_both_fields() {
        let info = ResolveErrorInfo::new(-105, true);
        assert_eq!(info.error, -105);
        assert!(info.is_secure_network_error);
    }
}
