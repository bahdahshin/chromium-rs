// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/ref_unique_cookie_key.h` and `ref_unique_cookie_key.cc`: the
//! same key as `UniqueCookieKey`, without copies. It borrows from the cookie,
//! so it must not outlive it.

use net_cookies_s2::cookie_constants::CookieSourceScheme;
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;

/// `net::RefUniqueCookieKey::KeyType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum KeyType {
    Host,
    Domain,
}

/// `net::RefUniqueCookieKey`. It is move-only in C++; here it is not `Clone`
/// either.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RefUniqueCookieKey<'a> {
    key_type: KeyType,
    partition_key: Option<&'a CookiePartitionKey>,
    name: &'a str,
    domain: &'a str,
    path: &'a str,
    // May be `None` in Host and Domain keys.
    source_scheme: Option<CookieSourceScheme>,
    // `None` in Domain keys; may be `None` in Host keys.
    port: Option<i32>,
}

impl<'a> RefUniqueCookieKey<'a> {
    /// `RefUniqueCookieKey::Host`. The source scheme and the port are kept when
    /// they are given.
    pub(crate) fn host(
        partition_key: Option<&'a CookiePartitionKey>,
        name: &'a str,
        domain: &'a str,
        path: &'a str,
        source_scheme: Option<CookieSourceScheme>,
        source_port: Option<i32>,
    ) -> Self {
        Self {
            key_type: KeyType::Host,
            partition_key,
            name,
            domain,
            path,
            source_scheme,
            port: source_port,
        }
    }

    /// `RefUniqueCookieKey::Domain`. Like `host`, but a domain cookie does not
    /// consider the source port.
    pub(crate) fn domain_key(
        partition_key: Option<&'a CookiePartitionKey>,
        name: &'a str,
        domain: &'a str,
        path: &'a str,
        source_scheme: Option<CookieSourceScheme>,
    ) -> Self {
        Self {
            key_type: KeyType::Domain,
            partition_key,
            name,
            domain,
            path,
            source_scheme,
            port: None,
        }
    }
}
