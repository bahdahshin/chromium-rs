// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/unique_cookie_key.h` and `unique_cookie_key.cc`: a key such
//! that two cookies with the same key are equivalent.

use net_cookies_s2::cookie_constants::CookieSourceScheme;
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;

/// `net::UniqueCookieKey::KeyType`. Keys of different types are never equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum KeyType {
    Strict,
    Host,
    Domain,
    Legacy,
}

/// `net::UniqueCookieKey`. It owns its strings, so it can be kept.
///
/// The fields are compared in the order of the C++ declarations, as in the
/// defaulted `operator<=>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UniqueCookieKey {
    key_type: KeyType,
    partition_key: Option<CookiePartitionKey>,
    name: String,
    domain: String,
    path: String,
    // `None` in Legacy keys; may be `None` in Domain and Host keys.
    source_scheme: Option<CookieSourceScheme>,
    // `None` in Legacy and Domain keys; may be `None` in Host keys.
    port: Option<i32>,
}

impl UniqueCookieKey {
    /// `UniqueCookieKey::Strict`. Always populates the source scheme and the
    /// source port.
    pub(crate) fn strict(
        partition_key: Option<CookiePartitionKey>,
        name: String,
        domain: String,
        path: String,
        source_scheme: CookieSourceScheme,
        source_port: i32,
    ) -> Self {
        Self::new(
            KeyType::Strict,
            partition_key,
            name,
            domain,
            path,
            Some(source_scheme),
            Some(source_port),
        )
    }

    /// `UniqueCookieKey::Host`. The source scheme and the port are kept when
    /// they are given.
    pub(crate) fn host(
        partition_key: Option<CookiePartitionKey>,
        name: String,
        domain: String,
        path: String,
        source_scheme: Option<CookieSourceScheme>,
        source_port: Option<i32>,
    ) -> Self {
        Self::new(
            KeyType::Host,
            partition_key,
            name,
            domain,
            path,
            source_scheme,
            source_port,
        )
    }

    /// `UniqueCookieKey::Domain`. Like `host`, but a domain cookie does not
    /// consider the source port.
    pub(crate) fn domain_key(
        partition_key: Option<CookiePartitionKey>,
        name: String,
        domain: String,
        path: String,
        source_scheme: Option<CookieSourceScheme>,
    ) -> Self {
        Self::new(
            KeyType::Domain,
            partition_key,
            name,
            domain,
            path,
            source_scheme,
            None,
        )
    }

    /// `UniqueCookieKey::Legacy`. Legacy scoped cookies consider neither the
    /// source port nor the source scheme.
    pub(crate) fn legacy(
        partition_key: Option<CookiePartitionKey>,
        name: String,
        domain: String,
        path: String,
    ) -> Self {
        Self::new(
            KeyType::Legacy,
            partition_key,
            name,
            domain,
            path,
            None,
            None,
        )
    }

    fn new(
        key_type: KeyType,
        partition_key: Option<CookiePartitionKey>,
        name: String,
        domain: String,
        path: String,
        source_scheme: Option<CookieSourceScheme>,
        port: Option<i32>,
    ) -> Self {
        Self {
            key_type,
            partition_key,
            name,
            domain,
            path,
            source_scheme,
            port,
        }
    }

    /// `name()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `domain()`.
    pub fn domain(&self) -> &str {
        &self.domain
    }

    /// `path()`.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// `source_scheme()`.
    pub fn source_scheme(&self) -> Option<CookieSourceScheme> {
        self.source_scheme
    }

    /// `port()`.
    pub fn port(&self) -> Option<i32> {
        self.port
    }
}
