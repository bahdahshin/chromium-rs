// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_usage.h` and `session_usage.cc`.

use std::collections::BTreeMap;

use crate::session_key::SessionKey;

/// `net::device_bound_sessions::SessionUsage`: the per-request usage of a
/// session, for use counters. A request only moves from lower-valued usages to
/// higher-valued ones. The values are persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SessionUsage {
    /// Usage is unknown.
    #[default]
    Unknown = 0,
    /// Request site does not match session site.
    NoSiteMatchNotInScope = 1,
    /// Request site matches session site, but request is not in scope of the
    /// session.
    SiteMatchNotInScope = 2,
    /// Request site is in scope of session, but session doesn't need
    /// refreshing yet.
    InScopeRefreshNotYetNeeded = 3,
    /// Request site is in scope of session, but request is not allowed to
    /// trigger refresh.
    InScopeRefreshNotAllowed = 4,
    /// Request site is in scope of session, but a proactive refresh is not
    /// possible.
    InScopeProactiveRefreshNotPossible = 5,
    /// Request site is in scope of session, and a proactive refresh is
    /// attempted.
    InScopeProactiveRefreshAttempted = 6,
    /// Request site is in scope of session, and refresh defers request.
    Deferred = 7,
}

impl SessionUsage {
    /// `kMaxValue`.
    pub const MAX_VALUE: SessionUsage = SessionUsage::Deferred;
}

/// `IsInScope`: whether `usage` says that the request was in scope of a
/// session.
pub fn is_in_scope(usage: SessionUsage) -> bool {
    usage >= SessionUsage::InScopeRefreshNotYetNeeded
}

/// `GetMaxUsage`: the largest usage in `device_bound_session_usage`. It is
/// `NoSiteMatchNotInScope` when the map is empty.
#[allow(clippy::mutable_key_type)]
pub fn get_max_usage(
    device_bound_session_usage: &BTreeMap<SessionKey, SessionUsage>,
) -> SessionUsage {
    let mut max_usage = SessionUsage::NoSiteMatchNotInScope;
    for &usage in device_bound_session_usage.values() {
        if usage > max_usage {
            max_usage = usage;
        }
    }
    max_usage
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s1::schemeful_site::SchemefulSite;
    use url_parse_s1::{gurl, Url};

    #[test]
    #[allow(clippy::mutable_key_type)]
    fn max_usage_of_map() {
        let deps = Url::default();
        let graph = RuleList::new(&["com"], &[]);
        let site = |spec: &str| SchemefulSite::from_url(&deps, &graph, &gurl(spec));
        let mut usage_map = BTreeMap::new();
        // Empty map returns kNoSiteMatchNotInScope.
        assert_eq!(
            get_max_usage(&usage_map),
            SessionUsage::NoSiteMatchNotInScope
        );

        let key1 = SessionKey {
            site: site("https://a.com"),
            id: crate::session_key::Id("1".to_owned()),
        };
        let key2 = SessionKey {
            site: site("https://b.com"),
            id: crate::session_key::Id("2".to_owned()),
        };
        let key3 = SessionKey {
            site: site("https://c.com"),
            id: crate::session_key::Id("3".to_owned()),
        };

        // Max usage of one entry is that entry.
        usage_map.insert(key1.clone(), SessionUsage::InScopeProactiveRefreshAttempted);
        assert_eq!(
            get_max_usage(&usage_map),
            SessionUsage::InScopeProactiveRefreshAttempted
        );

        // Adding a lower value should not change the max.
        usage_map.insert(key2, SessionUsage::InScopeRefreshNotYetNeeded);
        assert_eq!(
            get_max_usage(&usage_map),
            SessionUsage::InScopeProactiveRefreshAttempted
        );

        // Adding a higher value should change the max.
        usage_map.insert(key3, SessionUsage::Deferred);
        assert_eq!(get_max_usage(&usage_map), SessionUsage::Deferred);
    }

    #[test]
    fn in_scope_usages() {
        assert!(!is_in_scope(SessionUsage::Unknown));
        assert!(!is_in_scope(SessionUsage::NoSiteMatchNotInScope));
        assert!(!is_in_scope(SessionUsage::SiteMatchNotInScope));
        assert!(is_in_scope(SessionUsage::InScopeRefreshNotYetNeeded));
        assert!(is_in_scope(SessionUsage::InScopeRefreshNotAllowed));
        assert!(is_in_scope(
            SessionUsage::InScopeProactiveRefreshNotPossible
        ));
        assert!(is_in_scope(SessionUsage::InScopeProactiveRefreshAttempted));
        assert!(is_in_scope(SessionUsage::Deferred));
    }
}
