// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_partition_key.h`: the site and ancestor bit that keep
//! partitioned cookies apart.

use chromium_base::token::UnguessableToken;
use net_base_s1::schemeful_site::SchemefulSite;

/// `CookiePartitionKey::AncestorChainBit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AncestorChainBit {
    SameSite = 0,
    CrossSite = 1,
}

/// `CookiePartitionKey::SerializedCookiePartitionKey`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerializedCookiePartitionKey {
    top_level_site: String,
    has_cross_site_ancestor: bool,
}

impl SerializedCookiePartitionKey {
    pub(crate) fn new(top_level_site: String, has_cross_site_ancestor: bool) -> Self {
        Self {
            top_level_site,
            has_cross_site_ancestor,
        }
    }
    /// `TopLevelSite`.
    pub fn top_level_site(&self) -> &str {
        &self.top_level_site
    }
    /// `has_cross_site_ancestor`.
    pub fn has_cross_site_ancestor(&self) -> bool {
        self.has_cross_site_ancestor
    }
}

/// `net::CookiePartitionKey`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CookiePartitionKey {
    site: SchemefulSite,
    nonce: Option<UnguessableToken>,
    ancestor_chain_bit: AncestorChainBit,
}

impl CookiePartitionKey {
    /// `FromWire`.
    pub fn from_wire(
        site: SchemefulSite,
        ancestor_chain_bit: AncestorChainBit,
        nonce: Option<UnguessableToken>,
    ) -> Self {
        Self {
            site,
            nonce,
            ancestor_chain_bit,
        }
    }
    /// `site`.
    pub fn site(&self) -> &SchemefulSite {
        &self.site
    }
    /// `nonce`.
    pub fn nonce(&self) -> Option<&UnguessableToken> {
        self.nonce.as_ref()
    }
    /// `IsThirdParty`.
    pub fn is_third_party(&self) -> bool {
        self.ancestor_chain_bit == AncestorChainBit::CrossSite
    }
}
