// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/canonical_cookie.h` and the class it inherits from,
//! `net/cookies/cookie_base.h`.

use chromium_base::time::Time;
use net_cookies_s2::cookie_constants::{
    CookiePriority, CookieSameSite, CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;

/// The data of a `net::CanonicalCookie`, in the order of the C++ constructor.
/// Nothing is checked here.
#[derive(Clone, Debug)]
pub struct CookieData {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub creation: Time,
    pub expiration: Time,
    pub last_access: Time,
    pub last_update: Time,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: CookieSameSite,
    pub priority: CookiePriority,
    pub partition_key: Option<CookiePartitionKey>,
    pub source_scheme: CookieSourceScheme,
    pub source_port: i32,
    pub source_type: CookieSourceType,
}

/// `net::CanonicalCookie`.
#[derive(Clone, Debug)]
pub struct CanonicalCookie {
    data: CookieData,
}

impl CanonicalCookie {
    /// `CreateUnsafeCookieForTesting`: nothing is checked.
    pub fn create_unsafe_cookie_for_testing(data: CookieData) -> Self {
        Self { data }
    }

    /// `Name`.
    pub fn name(&self) -> &str {
        &self.data.name
    }
    /// `Value`.
    pub fn value(&self) -> &str {
        &self.data.value
    }
    /// `Domain`.
    pub fn domain(&self) -> &str {
        &self.data.domain
    }
    /// `Path`.
    pub fn path(&self) -> &str {
        &self.data.path
    }
    /// `CreationDate`.
    pub fn creation_date(&self) -> Time {
        self.data.creation
    }
    /// `ExpiryDate`. Null for a session cookie.
    pub fn expiry_date(&self) -> Time {
        self.data.expiration
    }
    /// `LastAccessDate`.
    pub fn last_access_date(&self) -> Time {
        self.data.last_access
    }
    /// `LastUpdateDate`.
    pub fn last_update_date(&self) -> Time {
        self.data.last_update
    }
    /// `SetLastAccessDate`.
    pub fn set_last_access_date(&mut self, date: Time) {
        self.data.last_access = date;
    }
    /// `SetCreationDate`.
    pub fn set_creation_date(&mut self, date: Time) {
        self.data.creation = date;
    }
    /// `IsPersistent`.
    pub fn is_persistent(&self) -> bool {
        !self.data.expiration.is_null()
    }
    /// `IsExpired`.
    pub fn is_expired(&self, current: Time) -> bool {
        self.is_persistent() && current >= self.data.expiration
    }
    /// `SecureAttribute`.
    pub fn secure_attribute(&self) -> bool {
        self.data.secure
    }
    /// `IsHttpOnly`.
    pub fn is_http_only(&self) -> bool {
        self.data.http_only
    }
    /// `SameSite`.
    pub fn same_site(&self) -> CookieSameSite {
        self.data.same_site
    }
    /// `Priority`.
    pub fn priority(&self) -> CookiePriority {
        self.data.priority
    }
    /// `PartitionKey`.
    pub fn partition_key(&self) -> Option<&CookiePartitionKey> {
        self.data.partition_key.as_ref()
    }
    /// `IsPartitioned`.
    pub fn is_partitioned(&self) -> bool {
        self.data.partition_key.is_some()
    }
    /// `SourceScheme`.
    pub fn source_scheme(&self) -> CookieSourceScheme {
        self.data.source_scheme
    }
    /// `SetSourceScheme`.
    pub fn set_source_scheme(&mut self, source_scheme: CookieSourceScheme) {
        self.data.source_scheme = source_scheme;
    }
    /// `SourcePort`.
    pub fn source_port(&self) -> i32 {
        self.data.source_port
    }
    /// `SourceType`.
    pub fn source_type(&self) -> CookieSourceType {
        self.data.source_type
    }
}
