// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_partition_key.h` and `cookie_partition_key.cc`: the site
//! and ancestor bit that keep partitioned cookies apart.
//!
//! The Android-only parts (`DisablePartitioningInWebView` and the checks that
//! read it) are not ported. The URL functions and the list of public suffixes
//! are parameters, as in `site_for_cookies`.
//!
//! ## Differences from the C++
//! - `DLOG(WARNING)` messages are not logged. Each message is returned as the
//!   error, as the C++ does.
//! - The `CHECK`s in `FromNetworkIsolationKey` for the shared-worker partition
//!   return `None` instead of stopping the program.

use chromium_base::token::UnguessableToken;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

use crate::cookie_constants::EMPTY_COOKIE_PARTITION_KEY;
use crate::site_for_cookies::SiteForCookies;

/// `CookiePartitionKey::AncestorChainBit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AncestorChainBit {
    SameSite = 0,
    CrossSite = 1,
}

/// `CookiePartitionKey::ParsingMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParsingMode {
    Strict,
    Loose,
}

/// `CookiePartitionKey::SerializedCookiePartitionKey`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerializedCookiePartitionKey {
    top_level_site: String,
    has_cross_site_ancestor: bool,
}

impl SerializedCookiePartitionKey {
    /// `SerializedCookiePartitionKey(PassKey, site, has_cross_site_ancestor)`.
    /// Only `CookiePartitionKey` makes these, as the pass key ensured in C++.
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
    /// `GetDebugString`: the site, then "cross-site" or "same-site".
    pub fn get_debug_string(&self) -> String {
        format!(
            "{}, {}",
            self.top_level_site(),
            if self.has_cross_site_ancestor() {
                "cross-site"
            } else {
                "same-site"
            }
        )
    }
}

/// `net::CookiePartitionKey`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CookiePartitionKey {
    site: SchemefulSite,
    nonce: Option<UnguessableToken>,
    ancestor_chain_bit: AncestorChainBit,
}

/// `WarnAndCreateUnexpected`: the error for a rejected input. The C++ also
/// logs the message, which is not done here.
fn warn_and_create_unexpected<T>(message: &str) -> Result<T, String> {
    Err(message.to_owned())
}

/// `SerializeSchemefulSite`: file sites keep their host, the others are plain.
fn serialize_schemeful_site<D: UrlFunctions>(deps: &D, site: &SchemefulSite) -> String {
    let bytes = if site.get_url(deps).scheme_is_file() {
        site.serialize_file_site_with_host()
    } else {
        site.serialize()
    };
    // The serialized site is always ASCII, so the conversion keeps every byte.
    String::from_utf8_lossy(&bytes).into_owned()
}

impl CookiePartitionKey {
    /// The constructor from `mojo::DefaultConstruct::Tag`: the default site,
    /// no nonce, and the cross-site bit.
    pub fn default_construct() -> Self {
        Self::new(SchemefulSite::default(), None, AncestorChainBit::CrossSite)
    }

    /// The private constructor from a site, a nonce and an ancestor bit.
    fn new(
        site: SchemefulSite,
        nonce: Option<UnguessableToken>,
        ancestor_chain_bit: AncestorChainBit,
    ) -> Self {
        Self {
            site,
            nonce,
            ancestor_chain_bit,
        }
    }

    /// `FromURLForTesting`: the key for `url`, with the given bit and nonce.
    pub fn from_url_for_testing<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        url: &GURL,
        ancestor_chain_bit: AncestorChainBit,
        nonce: Option<UnguessableToken>,
    ) -> Self {
        Self::new(
            SchemefulSite::from_url(deps, graph, url),
            nonce,
            ancestor_chain_bit,
        )
    }

    /// `BoolToAncestorChainBit`.
    pub fn bool_to_ancestor_chain_bit(cross_site: bool) -> AncestorChainBit {
        if cross_site {
            AncestorChainBit::CrossSite
        } else {
            AncestorChainBit::SameSite
        }
    }

    /// `FromWire`.
    pub fn from_wire(
        site: SchemefulSite,
        ancestor_chain_bit: AncestorChainBit,
        nonce: Option<UnguessableToken>,
    ) -> Self {
        Self::new(site, nonce, ancestor_chain_bit)
    }

    /// `Serialize`: `None` (no partition) becomes the empty key, which is
    /// cross-site. Keys with an opaque site or a nonce cannot be serialized.
    pub fn serialize<D: UrlFunctions>(
        deps: &D,
        input: Option<&CookiePartitionKey>,
    ) -> Result<SerializedCookiePartitionKey, String> {
        let Some(key) = input else {
            return Ok(SerializedCookiePartitionKey::new(
                EMPTY_COOKIE_PARTITION_KEY.to_owned(),
                true,
            ));
        };
        if !key.is_serializeable() {
            return warn_and_create_unexpected("CookiePartitionKey is not serializeable");
        }
        Ok(SerializedCookiePartitionKey::new(
            serialize_schemeful_site(deps, &key.site),
            key.is_third_party(),
        ))
    }

    /// `FromNetworkIsolationKey`: the partition key of a request, or `None` when
    /// the request is not partitioned.
    pub fn from_network_isolation_key<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        network_isolation_key: &NetworkIsolationKey,
        site_for_cookies: &SiteForCookies,
        request_site: &SchemefulSite,
        main_frame_navigation: bool,
    ) -> Option<CookiePartitionKey> {
        match network_isolation_key.get_network_isolation_partition() {
            NetworkIsolationPartition::General => {}
            NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone => {
                // The C++ CHECKs both conditions. A caller that breaks them is
                // a bug, and no key is made here instead.
                if !site_for_cookies.is_null() || main_frame_navigation {
                    return None;
                }
            }
            NetworkIsolationPartition::FedCmUncredentialedRequests
            | NetworkIsolationPartition::DnsOverHttps => return None,
        }
        let nonce = network_isolation_key.get_nonce();
        let partition_key_site = if nonce.is_some() {
            network_isolation_key.get_frame_site_for_cookie_partition_key()
        } else {
            network_isolation_key.get_top_frame_site()
        }?;
        let ancestor_chain_bit = if nonce.is_some() {
            AncestorChainBit::CrossSite
        } else if main_frame_navigation {
            AncestorChainBit::SameSite
        } else if site_for_cookies.is_null() {
            AncestorChainBit::CrossSite
        } else {
            Self::bool_to_ancestor_chain_bit(!site_for_cookies.is_first_party(
                deps,
                graph,
                &request_site.get_url(deps),
            ))
        };
        Some(Self::new(
            partition_key_site.clone(),
            nonce.cloned(),
            ancestor_chain_bit,
        ))
    }

    /// `FromStorageKeyComponents`.
    pub fn from_storage_key_components(
        site: SchemefulSite,
        ancestor_chain_bit: AncestorChainBit,
        nonce: Option<UnguessableToken>,
    ) -> Option<Self> {
        Some(Self::from_wire(site, ancestor_chain_bit, nonce))
    }

    /// `FromStorage`: `Ok(None)` for the empty key. Strict parsing: the text
    /// must be exactly the serialized form.
    pub fn from_storage<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        top_level_site: &str,
        has_cross_site_ancestor: bool,
    ) -> Result<Option<CookiePartitionKey>, String> {
        if top_level_site == EMPTY_COOKIE_PARTITION_KEY {
            return Ok(None);
        }
        Self::deserialize_internal(
            deps,
            graph,
            top_level_site,
            Self::bool_to_ancestor_chain_bit(has_cross_site_ancestor),
            ParsingMode::Strict,
        )
        .map(Some)
    }

    /// `FromUntrustedInput`: loose parsing of text from a peer.
    pub fn from_untrusted_input<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        top_level_site: &str,
        has_cross_site_ancestor: bool,
    ) -> Result<CookiePartitionKey, String> {
        if top_level_site.is_empty() {
            return warn_and_create_unexpected("top_level_site is unexpectedly empty");
        }
        Self::deserialize_internal(
            deps,
            graph,
            top_level_site,
            Self::bool_to_ancestor_chain_bit(has_cross_site_ancestor),
            ParsingMode::Loose,
        )
    }

    /// `DeserializeInternal`.
    fn deserialize_internal<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        top_level_site: &str,
        has_cross_site_ancestor: AncestorChainBit,
        parsing_mode: ParsingMode,
    ) -> Result<CookiePartitionKey, String> {
        let schemeful_site = SchemefulSite::deserialize(deps, graph, top_level_site.as_bytes());
        if schemeful_site.opaque() {
            return warn_and_create_unexpected(
                "Cannot deserialize opaque origin to CookiePartitionKey",
            );
        } else if parsing_mode == ParsingMode::Strict
            && serialize_schemeful_site(deps, &schemeful_site) != top_level_site
        {
            return warn_and_create_unexpected(
                "Cannot deserialize malformed top_level_site to CookiePartitionKey",
            );
        }
        Ok(Self::new(schemeful_site, None, has_cross_site_ancestor))
    }

    /// `site`.
    pub fn site(&self) -> &SchemefulSite {
        &self.site
    }

    /// `IsSerializeable`: an opaque site and a nonce cannot be stored.
    pub fn is_serializeable(&self) -> bool {
        !self.site.opaque() && self.nonce.is_none()
    }

    /// `ForbidsUnpartitionedCookieAccess`: a key with a nonce.
    pub fn forbids_unpartitioned_cookie_access(&self) -> bool {
        self.nonce.is_some()
    }

    /// `nonce`.
    pub fn nonce(&self) -> Option<&UnguessableToken> {
        self.nonce.as_ref()
    }

    /// `HasNonce`: whether the key exists and has a nonce.
    pub fn has_nonce(key: Option<&CookiePartitionKey>) -> bool {
        key.is_some_and(|key| key.nonce().is_some())
    }

    /// `IsThirdParty`.
    pub fn is_third_party(&self) -> bool {
        self.ancestor_chain_bit == AncestorChainBit::CrossSite
    }
}

/// `operator<<`: the site, then ",nonced" when there is a nonce, then
/// ",cross_site" or ",same_site".
impl std::fmt::Display for CookiePartitionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.site())?;
        if self.nonce().is_some() {
            f.write_str(",nonced")?;
        }
        f.write_str(if self.is_third_party() {
            ",cross_site"
        } else {
            ",same_site"
        })
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::token::{SystemRandom, UnguessableToken};
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
    use url_parse_s1::{gurl, Url};

    use super::AncestorChainBit::{CrossSite, SameSite};
    use super::*;

    fn graph() -> RuleList {
        RuleList::new(&["com", "org", "test", "net", "co.uk"], &[])
    }

    /// A case for `test_from_storage`: the site, the cross-site flag, and the result.
    type FromStorageCase = (
        &'static str,
        bool,
        Result<Option<CookiePartitionKey>, String>,
    );
    /// A case for `serialization`: the input, and the expected serialization if it works.
    type SerializeCase = (Option<CookiePartitionKey>, Option<(&'static str, bool)>);
    /// A case for `from_network_isolation_key`.
    type NetworkIsolationCase = (
        &'static str,
        NetworkIsolationKey,
        Option<CookiePartitionKey>,
        SiteForCookies,
        SchemefulSite,
        bool,
    );

    fn token() -> UnguessableToken {
        UnguessableToken::create(&SystemRandom)
    }

    /// `CookiePartitionKey::FromURLForTesting`.
    fn key_for_url(
        url: &str,
        ancestor_chain_bit: AncestorChainBit,
        nonce: Option<UnguessableToken>,
    ) -> CookiePartitionKey {
        CookiePartitionKey::from_url_for_testing(
            &Url::default(),
            &graph(),
            &gurl(url),
            ancestor_chain_bit,
            nonce,
        )
    }

    /// `FromURLForTesting(url)`, with the cross-site bit.
    fn key(url: &str) -> CookiePartitionKey {
        key_for_url(url, CrossSite, None)
    }

    fn site(url: &str) -> SchemefulSite {
        SchemefulSite::from_url(&Url::default(), &graph(), &gurl(url))
    }

    fn sfc(url: &str) -> SiteForCookies {
        SiteForCookies::from_url(&Url::default(), &graph(), &gurl(url))
    }

    /// `CookiePartitionKeyTest.TestFromStorage`.
    #[test]
    fn test_from_storage() {
        let deps = &Url::default();
        let graph = graph();
        let cases: [FromStorageCase; 5] = [
            // Empty site.
            ("", true, Ok(None)),
            // Invalid site.
            (
                "Invalid",
                true,
                Err("Cannot deserialize opaque origin to CookiePartitionKey".to_owned()),
            ),
            // Malformed site.
            (
                "https://toplevelsite.com/",
                true,
                Err("Cannot deserialize malformed top_level_site to CookiePartitionKey".to_owned()),
            ),
            // Valid site: cross site.
            (
                "https://toplevelsite.com",
                true,
                Ok(Some(key("https://toplevelsite.com"))),
            ),
            // Valid site: same site.
            (
                "https://toplevelsite.com",
                false,
                Ok(Some(key_for_url(
                    "https://toplevelsite.com",
                    SameSite,
                    None,
                ))),
            ),
        ];
        for (top_level_site, third_party, expected) in cases {
            assert_eq!(
                expected,
                CookiePartitionKey::from_storage(deps, &graph, top_level_site, third_party),
                "{top_level_site}"
            );
        }
    }

    /// `CookiePartitionKeyTest.TestFromUntrustedInput`.
    #[test]
    fn test_from_untrusted_input() {
        let deps = &Url::default();
        let graph = graph();
        const VALID_SITE: &str = "https://toplevelsite.com";
        // (top_level_site, has_cross_site_ancestor, expected third-party bit if valid).
        let cases = [
            ("", AncestorChainBit::CrossSite, None),
            ("", AncestorChainBit::SameSite, None),
            (VALID_SITE, AncestorChainBit::CrossSite, Some(true)),
            (VALID_SITE, AncestorChainBit::SameSite, Some(false)),
            (
                "https://toplevelsite.com/",
                AncestorChainBit::SameSite,
                Some(false),
            ),
            ("toplevelsite.com", AncestorChainBit::CrossSite, None),
            ("toplevelsite.com", AncestorChainBit::SameSite, None),
            ("abc123foobar!!", AncestorChainBit::CrossSite, None),
            ("abc123foobar!!", AncestorChainBit::SameSite, None),
        ];
        for (top_level_site, bit, expected_output) in cases {
            let got = CookiePartitionKey::from_untrusted_input(
                deps,
                &graph,
                top_level_site,
                bit == AncestorChainBit::CrossSite,
            );
            assert_eq!(got.is_ok(), expected_output.is_some(), "{top_level_site}");
            if let (Ok(got), Some(third_party)) = (got, expected_output) {
                assert_eq!(got.site().serialize(), VALID_SITE.as_bytes());
                assert_eq!(got.is_third_party(), third_party);
            }
        }
    }

    /// `CookiePartitionKeyTest.Serialization`.
    #[test]
    fn serialization() {
        let deps = &Url::default();
        let nonce = token();
        // (input, expected: None if it is an error, else (top_level_site, cross_site)).
        let cases: [SerializeCase; 10] = [
            // No partition key.
            (None, Some((EMPTY_COOKIE_PARTITION_KEY, true))),
            // Partition key present.
            (
                Some(key("https://toplevelsite.com")),
                Some(("https://toplevelsite.com", true)),
            ),
            // Local file URL.
            (
                Some(key("file:///path/to/file.txt")),
                Some(("file://", true)),
            ),
            // File URL with host.
            (
                Some(key("file://toplevelsite.com/path/to/file.pdf")),
                Some(("file://toplevelsite.com", true)),
            ),
            // Opaque origin.
            (Some(key("")), None),
            // AncestorChain::kSameSite.
            (
                Some(key_for_url("https://toplevelsite.com", SameSite, None)),
                Some(("https://toplevelsite.com", false)),
            ),
            // AncestorChain::kCrossSite.
            (
                Some(key_for_url("https://toplevelsite.com", CrossSite, None)),
                Some(("https://toplevelsite.com", true)),
            ),
            // With nonce.
            (
                Some(key_for_url(
                    "https://cookiesite.com",
                    CrossSite,
                    Some(nonce),
                )),
                None,
            ),
            // Same site w/ nonce.
            (
                Some(key_for_url(
                    "https://toplevelsite.com",
                    SameSite,
                    Some(nonce),
                )),
                None,
            ),
            // Invalid partition key.
            (Some(key("abc123foobar!!")), None),
        ];
        for (input, expected_output) in cases {
            let got = CookiePartitionKey::serialize(deps, input.as_ref());
            assert_eq!(expected_output.is_some(), got.is_ok());
            if let (Some((top_level_site, cross_site)), Ok(got)) = (expected_output, got) {
                assert_eq!(top_level_site, got.top_level_site());
                assert_eq!(cross_site, got.has_cross_site_ancestor());
            }
        }
    }

    /// `CookiePartitionKeyTest.FromNetworkIsolationKey`.
    #[test]
    fn from_network_isolation_key() {
        let deps = &Url::default();
        let graph = graph();
        let top_level_site = site("https://toplevelsite.com");
        let cookie_site = site("https://cookiesite.com");
        let localhost = site("https://localhost:8000");
        let nonce = token();
        let nik = |top: &SchemefulSite,
                   frame: &SchemefulSite,
                   nonce: Option<UnguessableToken>,
                   partition: NetworkIsolationPartition| {
            NetworkIsolationKey::new(top.clone(), frame.clone(), nonce, partition)
                .expect("the key is valid")
        };
        let general = NetworkIsolationPartition::General;
        let empty_sfc = SiteForCookies::default();
        let top_url = "https://toplevelsite.com";
        let cookie_url = "https://cookiesite.com";
        // (description, key, expected, site_for_cookies, request_site, main_frame_navigation).
        let test_cases: Vec<NetworkIsolationCase> = vec![
            (
                "Empty",
                NetworkIsolationKey::default(),
                None,
                SiteForCookies::default(),
                SchemefulSite::default(),
                false,
            ),
            (
                "WithTopLevelSite",
                nik(&top_level_site, &cookie_site, None, general),
                Some(key(top_url)),
                empty_sfc.clone(),
                top_level_site.clone(),
                false,
            ),
            (
                "WithNonce",
                nik(&top_level_site, &cookie_site, Some(nonce), general),
                Some(key_for_url(cookie_url, CrossSite, Some(nonce))),
                empty_sfc.clone(),
                top_level_site.clone(),
                false,
            ),
            (
                "WithNetworkIsolationPartition",
                nik(
                    &top_level_site,
                    &cookie_site,
                    None,
                    NetworkIsolationPartition::FedCmUncredentialedRequests,
                ),
                None,
                empty_sfc.clone(),
                top_level_site.clone(),
                false,
            ),
            (
                "WithSharedWorkerSameSiteCookiesNoneNetworkIsolationPartition",
                nik(
                    &top_level_site,
                    &cookie_site,
                    None,
                    NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone,
                ),
                Some(key_for_url(top_url, CrossSite, None)),
                empty_sfc.clone(),
                top_level_site.clone(),
                false,
            ),
            (
                "WithCrossSiteAncestorSameSite",
                nik(&top_level_site, &top_level_site, None, general),
                Some(key_for_url(top_url, SameSite, None)),
                sfc(top_url),
                top_level_site.clone(),
                false,
            ),
            (
                "Nonced first party NIK results in kCrossSite partition key",
                nik(&top_level_site, &top_level_site, Some(nonce), general),
                Some(key_for_url(top_url, CrossSite, Some(nonce))),
                sfc(top_url),
                top_level_site.clone(),
                false,
            ),
            (
                "WithCrossSiteAncestorNotSameSite",
                nik(&top_level_site, &top_level_site, None, general),
                Some(key_for_url(top_url, CrossSite, None)),
                empty_sfc.clone(),
                cookie_site.clone(),
                false,
            ),
            (
                "TestMainFrameNavigationParam",
                nik(&top_level_site, &top_level_site, None, general),
                Some(key_for_url(top_url, SameSite, None)),
                sfc(top_url),
                cookie_site.clone(),
                true,
            ),
            (
                "PresenceOfNonceTakesPriorityOverMainFrameNavigation",
                nik(&top_level_site, &top_level_site, Some(nonce), general),
                Some(key_for_url(top_url, CrossSite, Some(nonce))),
                sfc(top_url),
                top_level_site.clone(),
                true,
            ),
            (
                "LocalhostABA",
                nik(&localhost, &localhost, None, general),
                Some(key_for_url("https://localhost:8000", CrossSite, None)),
                empty_sfc.clone(),
                localhost.clone(),
                false,
            ),
            (
                "LocalhostCrossSite",
                nik(&localhost, &cookie_site, None, general),
                Some(key_for_url("https://localhost:8000", CrossSite, None)),
                empty_sfc.clone(),
                localhost.clone(),
                false,
            ),
            // Different request_site results in cross site ancestor.
            (
                "DifferentRequestSite",
                nik(&top_level_site, &top_level_site, None, general),
                Some(key_for_url(top_url, CrossSite, None)),
                sfc(top_url),
                cookie_site.clone(),
                false,
            ),
            (
                "DifferentRequestSiteMainFrameNavigation",
                nik(&top_level_site, &top_level_site, None, general),
                Some(key_for_url(top_url, SameSite, None)),
                sfc(top_url),
                cookie_site.clone(),
                true,
            ),
            (
                "DifferentRequestSiteMainFrameNavigationNullSiteForCookies",
                nik(&top_level_site, &top_level_site, None, general),
                Some(key_for_url(top_url, SameSite, None)),
                empty_sfc.clone(),
                cookie_site.clone(),
                true,
            ),
        ];
        for (desc, network_isolation_key, expected, site_for_cookies, request_site, main_frame) in
            test_cases
        {
            let got = CookiePartitionKey::from_network_isolation_key(
                deps,
                &graph,
                &network_isolation_key,
                &site_for_cookies,
                &request_site,
                main_frame,
            );
            assert_eq!(expected, got, "{desc}");
            if let Some(got) = got {
                assert_eq!(network_isolation_key.get_nonce(), got.nonce(), "{desc}");
            }
        }
    }

    /// `CookiePartitionKeyTest.FromWire`.
    #[test]
    fn from_wire() {
        let cases = [
            ("https://foo.com", None, CrossSite),
            ("https://foo.com", None, SameSite),
            ("", None, CrossSite),
            ("https://foo.com", Some(token()), CrossSite),
        ];
        for (url, nonce, bit) in cases {
            let want = key_for_url(url, bit, nonce);
            let got = CookiePartitionKey::from_wire(
                want.site().clone(),
                if want.is_third_party() {
                    CrossSite
                } else {
                    SameSite
                },
                want.nonce().copied(),
            );
            assert_eq!(want, got);
        }
    }

    /// `CookiePartitionKeyTest.FromStorageKeyComponents`.
    #[test]
    fn from_storage_key_components() {
        let cases = [
            ("https://foo.com", None, CrossSite),
            ("https://foo.com", None, SameSite),
            ("", None, CrossSite),
            ("https://foo.com", Some(token()), CrossSite),
        ];
        for (url, nonce, bit) in cases {
            let want = key_for_url(url, bit, nonce);
            let got = CookiePartitionKey::from_storage_key_components(
                want.site().clone(),
                if want.is_third_party() {
                    CrossSite
                } else {
                    SameSite
                },
                want.nonce().copied(),
            );
            assert_eq!(got, Some(want));
        }
    }

    /// `CookiePartitionKeyTest.IsSerializeable`.
    #[test]
    fn is_serializeable() {
        assert!(!key("").is_serializeable());
        assert!(key("https://www.example.com").is_serializeable());
    }

    /// `CookiePartitionKeyTest.Equality`.
    #[test]
    fn equality() {
        // Same eTLD+1 but different scheme are not equal.
        assert_ne!(key("https://foo.com"), key("http://foo.com"));
        // Different subdomains of the same site are equal.
        assert_eq!(key("https://a.foo.com"), key("https://b.foo.com"));
    }

    /// `CookiePartitionKeyTest.Equality_WithAncestorChain`.
    #[test]
    fn equality_with_ancestor_chain() {
        let key1 = key_for_url("https://foo.com", SameSite, None);
        let key2 = key_for_url("https://foo.com", CrossSite, None);
        assert_ne!(key1, key2);
        assert_eq!(key1, key_for_url("https://foo.com", SameSite, None));
    }

    /// `CookiePartitionKeyTest.Equality_WithNonce`.
    #[test]
    fn equality_with_nonce() {
        let nonce1 = token();
        let nonce2 = token();
        assert_ne!(nonce1, nonce2);
        let key1 = key_for_url("https://cookiesite.com", CrossSite, Some(nonce1));
        let key2 = key_for_url("https://cookiesite.com", CrossSite, Some(nonce2));
        assert_ne!(key1, key2);
        let key3 = key_for_url("https://cookiesite.com", CrossSite, Some(nonce1));
        assert_eq!(key1, key3);
        let unnonced_key = key_for_url("https://cookiesite.com", CrossSite, None);
        assert_ne!(key1, unnonced_key);
    }

    /// `CookiePartitionKeyTest.NoncedKeyForbidsUnpartitionedAccess`.
    #[test]
    fn nonced_key_forbids_unpartitioned_access() {
        assert!(!key_for_url("https://cookiesite.com", CrossSite, None)
            .forbids_unpartitioned_cookie_access());
        assert!(
            key_for_url("https://cookiesite.com", CrossSite, Some(token()))
                .forbids_unpartitioned_cookie_access()
        );
    }
}
