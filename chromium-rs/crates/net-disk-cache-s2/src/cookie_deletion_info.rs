// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cookies/cookie_deletion_info.h` and `.cc`.
//!
//! The C++ functions that need the URL functions, the public suffix list and the
//! feature flags take a `CookieEnv`, as the other cookie ports do.

use std::collections::BTreeSet;

use chromium_base::time::Time;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_as_string_piece, PrivateRegistryFilter,
};
use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s1::cookie_base::CookieBaseOps;
use net_cookies_s1::cookie_util::{cookie_domain_as_host, CookieEnv};
use net_cookies_s2::cookie_access_params::CookieAccessParams;
use net_cookies_s2::cookie_options::CookieOptions;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::cookie_partition_key_collection::CookiePartitionKeyCollection;

/// `CookieDeletionInfo::TimeRange`: the times from `start` (inclusive) to `end`
/// (exclusive). A null bound is unbounded. When `start` equals `end` (and is not
/// null), only that time matches, which is the special case of iOS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeRange {
    start: Time,
    end: Time,
}

impl TimeRange {
    /// `TimeRange(base::Time start, base::Time end)`.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `end` is before `start` (the `DCHECK`).
    pub fn new(start: Time, end: Time) -> Self {
        debug_assert!(start.is_null() || end.is_null() || end >= start);
        Self { start, end }
    }

    /// `Contains(time)`: whether `time` is in the range. `time` must not be null.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `time` is null (the `DCHECK`).
    pub fn contains(&self, time: Time) -> bool {
        debug_assert!(!time.is_null());
        if !self.start.is_null() && self.start == self.end {
            return time == self.start;
        }
        (self.start.is_null() || self.start <= time) && (self.end.is_null() || time < self.end)
    }

    /// `SetStart`. A null time is an unbounded lower end.
    pub fn set_start(&mut self, value: Time) {
        self.start = value;
    }

    /// `SetEnd`. A null time is an unbounded upper end.
    pub fn set_end(&mut self, value: Time) {
        self.end = value;
    }

    /// `start()`.
    pub fn start(&self) -> Time {
        self.start
    }

    /// `end()`.
    pub fn end(&self) -> Time {
        self.end
    }
}

/// `CookieDeletionInfo::SessionControl`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionControl {
    /// Deletes both session and persistent cookies.
    #[default]
    IgnoreControl,
    SessionCookies,
    PersistentCookies,
}

/// `CookieDeletionInfo`: which cookies a deletion removes. All the set filters
/// must match.
#[derive(Clone, Debug)]
pub struct CookieDeletionInfo {
    /// The creation times that match. See `TimeRange`.
    pub creation_range: TimeRange,
    /// Which kind of cookie matches. By default both kinds.
    pub session_control: SessionControl,
    /// If set, the cookie's host must equal this.
    pub host: Option<String>,
    /// If set, the cookie's name must equal this.
    pub name: Option<String>,
    /// If set, the cookie must be included in a request for this URL.
    pub url: Option<GURL>,
    /// If set, cookies whose domain or IP is in this set are deleted. Domains
    /// have no leading period.
    pub domains_and_ips_to_delete: Option<BTreeSet<String>>,
    /// If set, cookies whose domain or IP is in this set are not deleted. This
    /// takes precedence over `domains_and_ips_to_delete`.
    pub domains_and_ips_to_ignore: Option<BTreeSet<String>>,
    /// Used only for testing: if set, the cookie's value must equal this.
    pub value_for_testing: Option<String>,
    /// Partitioned cookies are deleted only if their key is in this collection.
    /// By default, all partitions are cleared.
    pub cookie_partition_key_collection: CookiePartitionKeyCollection,
    /// If true, only partitioned cookies are deleted.
    pub partitioned_state_only: bool,
}

impl Default for CookieDeletionInfo {
    /// `CookieDeletionInfo()`: matches every cookie.
    fn default() -> Self {
        Self::new(Time::default(), Time::default())
    }
}

impl CookieDeletionInfo {
    /// `CookieDeletionInfo(base::Time start_time, base::Time end_time)`.
    pub fn new(start_time: Time, end_time: Time) -> Self {
        Self {
            creation_range: TimeRange::new(start_time, end_time),
            session_control: SessionControl::IgnoreControl,
            host: None,
            name: None,
            url: None,
            domains_and_ips_to_delete: None,
            domains_and_ips_to_ignore: None,
            value_for_testing: None,
            cookie_partition_key_collection: CookiePartitionKeyCollection::contains_all(),
            partitioned_state_only: false,
        }
    }

    /// `Matches(cookie, params)`: whether `cookie` matches all the set filters.
    pub fn matches<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
        cookie: &CanonicalCookie,
        params: &CookieAccessParams,
    ) -> bool {
        if self.session_control != SessionControl::IgnoreControl
            && (cookie.is_persistent()
                != (self.session_control == SessionControl::PersistentCookies))
        {
            return false;
        }
        if !self.creation_range.contains(cookie.creation_date()) {
            return false;
        }
        if let Some(host) = &self.host {
            if !(cookie.is_host_cookie() && cookie.is_domain_match(host)) {
                return false;
            }
        }
        if let Some(name) = &self.name {
            if cookie.name() != name {
                return false;
            }
        }
        if let Some(value) = &self.value_for_testing {
            if value != cookie.value() {
                return false;
            }
        }
        // `MakeAllInclusive()` makes sure that all cookies of the URL match.
        if let Some(url) = &self.url {
            let options = CookieOptions::make_all_inclusive();
            let result = cookie.include_for_request_url(env, url, &options, params);
            if !result.status.is_include() {
                return false;
            }
        }
        if let Some(to_delete) = &self.domains_and_ips_to_delete {
            if !domain_matches_domains(env, cookie, to_delete) {
                return false;
            }
        }
        if let Some(to_ignore) = &self.domains_and_ips_to_ignore {
            if domain_matches_domains(env, cookie, to_ignore) {
                return false;
            }
        }
        if let Some(key) = cookie.partition_key() {
            if !self.cookie_partition_key_collection.contains(key) {
                return false;
            }
        }
        if self.partitioned_state_only && !cookie.is_partitioned() {
            return false;
        }
        true
    }

    /// `SingleMatchingRegistrableDomain()`: the registrable domain (or host
    /// bucket key) that all matching cookies belong to, if one filter
    /// guarantees it. Otherwise `None`.
    pub fn single_matching_registrable_domain<D: UrlFunctions>(
        &self,
        env: &CookieEnv<'_, D>,
    ) -> Option<String> {
        // `host` only matches cookies whose domain is `host`.
        if let Some(host) = &self.host {
            return Some(get_effective_domain_or_host(env, host));
        }
        // `url` matches cookies that domain-match its host.
        if let Some(url) = &self.url {
            if url.is_valid() {
                let host = String::from_utf8_lossy(url.host());
                return Some(get_effective_domain_or_host(env, &host));
            }
        }
        // A single domain whose key is itself. A subdomain entry is not a key, so
        // it matches no cookie in `DomainMatchesDomains` and gives `None`.
        if let Some(domains) = &self.domains_and_ips_to_delete {
            if domains.len() == 1 {
                if let Some(candidate) = domains.iter().next() {
                    let candidate_key = get_effective_domain_or_host(env, candidate);
                    if candidate_key == *candidate {
                        return Some(candidate_key);
                    }
                }
            }
        }
        None
    }
}

/// `GetEffectiveDomainOrHost`: the registrable domain of `domain`. If there is
/// none (an IP address or an internal host), the host of `domain` without its
/// leading dot.
fn get_effective_domain_or_host<D: UrlFunctions>(env: &CookieEnv<'_, D>, domain: &str) -> String {
    let effective = get_domain_and_registry_as_string_piece(
        env.deps,
        env.suffixes,
        domain,
        PrivateRegistryFilter::IncludePrivateRegistries,
    );
    if effective.is_empty() {
        cookie_domain_as_host(domain)
    } else {
        effective.to_owned()
    }
}

/// `DomainMatchesDomains`: whether the effective domain of the cookie is in
/// `match_domains`. An empty set matches nothing.
fn domain_matches_domains<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    cookie: &CanonicalCookie,
    match_domains: &BTreeSet<String>,
) -> bool {
    if match_domains.is_empty() {
        return false;
    }
    match_domains.contains(&get_effective_domain_or_host(env, cookie.domain()))
}

#[cfg(test)]
#[path = "cookie_deletion_info_tests.rs"]
mod tests;
