// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The URL parser, IDNA support and public suffix list that the C++ code gets
//! from global state (`url::`, `net::registry_controlled_domains::` and
//! `GetDomainAndRegistry`). The Rust crates take them as arguments, so they are
//! bundled here.

use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_host, get_domain_and_registry_for_url, PrivateRegistryFilter,
    SuffixSet,
};
use third_party_api::icu::Idna;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// The parser, IDNA support and suffix list used by a call.
#[derive(Clone, Copy)]
pub struct UrlEnv<'a> {
    idna: &'a dyn Idna,
    suffixes: &'a dyn SuffixSet,
}

impl<'a> UrlEnv<'a> {
    /// `idna` converts host names outside ASCII. `suffixes` is the public
    /// suffix list that the C++ registry code reads from its generated graph.
    pub fn new(idna: &'a dyn Idna, suffixes: &'a dyn SuffixSet) -> Self {
        Self { idna, suffixes }
    }

    /// The URL functions: the parser and canonicalizers, with `idna`.
    pub fn url(&self) -> Url<'a> {
        Url::with_idna(self.idna)
    }

    /// The IDNA support.
    pub fn idna(&self) -> &'a dyn Idna {
        self.idna
    }

    /// The public suffix list.
    pub fn suffixes(&self) -> &'a dyn SuffixSet {
        self.suffixes
    }

    /// `GURL(spec)`.
    pub fn gurl(&self, spec: &[u8]) -> GURL {
        GURL::from_bytes(&self.url(), spec)
    }

    /// `net::registry_controlled_domains::GetDomainAndRegistry(host, filter)`
    /// for a host name, which is canonicalized first.
    pub fn domain_and_registry_for_host(
        &self,
        host: &str,
        filter: PrivateRegistryFilter,
    ) -> String {
        get_domain_and_registry_for_host(self.idna, self.suffixes, host, filter)
    }

    /// `net::registry_controlled_domains::GetDomainAndRegistry(url, filter)`.
    pub fn domain_and_registry(&self, url: &GURL, filter: PrivateRegistryFilter) -> String {
        get_domain_and_registry_for_url(&self.url(), self.suffixes, url, filter)
    }
}
