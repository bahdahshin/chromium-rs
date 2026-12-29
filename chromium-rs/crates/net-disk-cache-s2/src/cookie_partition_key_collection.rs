// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cookies/cookie_partition_key_collection.h` and `.cc`.
//!
//! The C++ `std::optional<flat_set<>>` is an `Option<BTreeSet<>>`. `None` is the
//! collection that matches every key.

// `CookiePartitionKey` has a `Cell` inside its nonce. The set orders keys by
// their values, and the cell does not change what a key is, so the key type is
// a valid set key.
#![allow(clippy::mutable_key_type)]

use std::collections::BTreeSet;
use std::fmt;

use net_base_s1::schemeful_site::SchemefulSite;
use net_cookies_s2::cookie_partition_key::{AncestorChainBit, CookiePartitionKey};

/// `CookiePartitionKeyCollection`: a set of partition keys, or all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CookiePartitionKeyCollection {
    /// If `None`, the collection matches all keys. Otherwise it matches exactly
    /// the keys in the set.
    state: Option<BTreeSet<CookiePartitionKey>>,
}

impl Default for CookiePartitionKeyCollection {
    /// `CookiePartitionKeyCollection()`: an empty collection.
    fn default() -> Self {
        Self::from_keys(BTreeSet::new())
    }
}

impl CookiePartitionKeyCollection {
    /// `CookiePartitionKeyCollection(CookiePartitionKey key)`: a collection
    /// with one element.
    pub fn from_key(key: CookiePartitionKey) -> Self {
        Self::from_keys(BTreeSet::from([key]))
    }

    /// `CookiePartitionKeyCollection(base::flat_set<CookiePartitionKey> keys)`.
    pub fn from_keys(keys: BTreeSet<CookiePartitionKey>) -> Self {
        Self { state: Some(keys) }
    }

    /// `CookiePartitionKeyCollection(std::optional<CookiePartitionKey>)`: one
    /// element if there is a key, else the empty collection.
    pub fn from_optional_key(opt_key: Option<CookiePartitionKey>) -> Self {
        match opt_key {
            Some(key) => Self::from_key(key),
            None => Self::default(),
        }
    }

    /// `ContainsAll()`: a collection that matches every key.
    pub fn contains_all() -> Self {
        Self { state: None }
    }

    /// `MatchesSite`: the same-site and cross-site keys of `top_level_site`.
    pub fn matches_site(top_level_site: &SchemefulSite) -> Self {
        let same_site_key =
            CookiePartitionKey::from_wire(top_level_site.clone(), AncestorChainBit::SameSite, None);
        let cross_site_key = CookiePartitionKey::from_wire(
            top_level_site.clone(),
            AncestorChainBit::CrossSite,
            None,
        );
        Self::from_keys(BTreeSet::from([same_site_key, cross_site_key]))
    }

    /// `IsEmpty()`: true only for a collection with no keys. A collection that
    /// matches all keys is not empty.
    pub fn is_empty(&self) -> bool {
        self.state.as_ref().is_some_and(BTreeSet::is_empty)
    }

    /// `ContainsAllKeys()`.
    pub fn contains_all_keys(&self) -> bool {
        self.state.is_none()
    }

    /// `PartitionKeys()`: the keys of the collection.
    ///
    /// # Panics
    ///
    /// Panics if the collection matches all keys, as the C++ `CHECK` does.
    pub fn partition_keys(&self) -> &BTreeSet<CookiePartitionKey> {
        match &self.state {
            Some(keys) => keys,
            None => panic!("Do not call PartitionKeys when ContainsAllKeys is true"),
        }
    }

    /// `Contains(key)`: whether the collection has `key`.
    pub fn contains(&self, key: &CookiePartitionKey) -> bool {
        match &self.state {
            Some(keys) => keys.contains(key),
            None => true,
        }
    }
}

/// `operator<<`: `(all keys)`, or the keys in braces.
impl fmt::Display for CookiePartitionKeyCollection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.state {
            None => write!(f, "(all keys)"),
            Some(keys) => {
                write!(f, "{{")?;
                for (i, key) in keys.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{key}")?;
                }
                write!(f, "}}")
            }
        }
    }
}

#[cfg(test)]
#[path = "cookie_partition_key_collection_tests.rs"]
mod tests;
