// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/shared_dictionary/shared_dictionary_isolation_key.h` and
//! `shared_dictionary_isolation_key.cc`.

use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use net_base_s4::isolation_info::IsolationInfo;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// The domain of the pervasive key. A frame origin with this host is refused.
const PERVASIVE_DOMAIN: &[u8] = b"shared-dictionary-pervasive.invalid";
/// The URL of the pervasive key.
const PERVASIVE_URL: &str = "https://shared-dictionary-pervasive.invalid";

/// `SharedDictionaryIsolationKey`: the key that isolates shared dictionary
/// storages.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SharedDictionaryIsolationKey {
    frame_origin: Origin,
    top_frame_site: SchemefulSite,
}

impl Default for SharedDictionaryIsolationKey {
    /// The C++ default constructor: an opaque frame origin and an opaque site.
    fn default() -> Self {
        Self {
            frame_origin: Origin::new(),
            top_frame_site: SchemefulSite::default(),
        }
    }
}

impl SharedDictionaryIsolationKey {
    /// `SharedDictionaryIsolationKey(frame_origin, top_frame_site)`.
    ///
    /// # Panics
    ///
    /// Panics if either the origin or the site is opaque, as the C++ `CHECK`s do.
    pub fn new(frame_origin: Origin, top_frame_site: SchemefulSite) -> Self {
        assert!(!frame_origin.opaque());
        assert!(!top_frame_site.opaque());
        Self {
            frame_origin,
            top_frame_site,
        }
    }

    /// `MaybeCreate(const IsolationInfo&)`: `None` when the frame origin or the
    /// top frame origin is missing or opaque, when the isolation info has a
    /// nonce, or when the frame origin is the pervasive domain.
    ///
    /// The C++ reads the URL parser and the registry through globals. Here they
    /// are passed as `deps` and `graph`.
    pub fn maybe_create<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        isolation_info: &IsolationInfo,
    ) -> Option<Self> {
        let frame_origin = isolation_info.frame_origin()?;
        let top_frame_origin = isolation_info.top_frame_origin()?;
        if frame_origin.opaque()
            || top_frame_origin.opaque()
            || isolation_info.nonce().is_some()
            || frame_origin.host() == PERVASIVE_DOMAIN
        {
            return None;
        }
        Some(Self::new(
            frame_origin.clone(),
            SchemefulSite::from_origin(deps, graph, top_frame_origin),
        ))
    }

    /// `MaybeCreate(const NetworkIsolationKey&, const std::optional<url::Origin>&)`.
    /// Returns `None` when the frame origin, the top frame site or the nonce is
    /// missing or opaque, or when the frame origin is the pervasive domain.
    pub fn maybe_create_from_network_isolation_key(
        network_isolation_key: &NetworkIsolationKey,
        frame_origin: &Option<Origin>,
    ) -> Option<Self> {
        let frame_origin = frame_origin.as_ref()?;
        let top_frame_site = network_isolation_key.get_top_frame_site()?;
        if frame_origin.opaque()
            || top_frame_site.opaque()
            || network_isolation_key.get_nonce().is_some()
            || frame_origin.host() == PERVASIVE_DOMAIN
        {
            return None;
        }
        Some(Self::new(frame_origin.clone(), top_frame_site.clone()))
    }

    /// `GetPervasiveIsolationKey`: the pervasive unpartitioned storage scope key.
    /// The C++ returns a reference to a `NoDestructor`. Here it is a value.
    ///
    /// The key is made on each call, from `deps` and `graph`, because an
    /// `Origin` is not `Sync` and cannot be in a shared static.
    pub fn get_pervasive_isolation_key<D: UrlFunctions>(deps: &D, graph: &dyn SuffixSet) -> Self {
        let url = url_parse_s1::gurl(PERVASIVE_URL);
        Self::new(
            Origin::create(deps, &url),
            SchemefulSite::from_url(deps, graph, &url),
        )
    }

    /// `frame_origin()`.
    pub fn frame_origin(&self) -> &Origin {
        &self.frame_origin
    }

    /// `top_frame_site()`.
    pub fn top_frame_site(&self) -> &SchemefulSite {
        &self.top_frame_site
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::{SystemRandom, UnguessableToken};
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
    use net_base_s4::isolation_info::RequestType;
    use net_cookies_s2::site_for_cookies::SiteForCookies;
    use url_parse_s1::{gurl, Url};

    const URL1: &str = "https://origin1.test/";

    fn deps() -> Url<'static> {
        Url::default()
    }

    fn graph() -> RuleList {
        RuleList::new(&["com", "uk", "co.uk", "test"], &["appspot.com"])
    }

    fn origin(spec: &str) -> Origin {
        Origin::create(&deps(), &gurl(spec))
    }

    fn site(spec: &str) -> SchemefulSite {
        SchemefulSite::from_url(&deps(), &graph(), &gurl(spec))
    }

    /// `IsolationInfo::Create(kOther, top, frame, SiteForCookies(), nonce)`.
    fn isolation_info(
        top: Origin,
        frame: Origin,
        nonce: Option<UnguessableToken>,
    ) -> IsolationInfo {
        IsolationInfo::create(
            &deps(),
            &graph(),
            RequestType::Other,
            top,
            frame,
            SiteForCookies::default(),
            nonce,
            NetworkIsolationPartition::General,
            None,
        )
    }

    #[test]
    fn maybe_create() {
        let origin = origin(URL1);
        let isolation_key = SharedDictionaryIsolationKey::maybe_create(
            &deps(),
            &graph(),
            &isolation_info(origin.clone(), origin, None),
        );
        assert!(isolation_key.is_some());
    }

    #[test]
    fn maybe_create_opaque_top_frame_origin() {
        let isolation_key = SharedDictionaryIsolationKey::maybe_create(
            &deps(),
            &graph(),
            &isolation_info(Origin::new(), origin(URL1), None),
        );
        assert!(isolation_key.is_none());
    }

    #[test]
    fn maybe_create_opaque_frame_origin() {
        let origin = origin(URL1);
        let isolation_key = SharedDictionaryIsolationKey::maybe_create(
            &deps(),
            &graph(),
            &isolation_info(origin, Origin::new(), None),
        );
        assert!(isolation_key.is_none());
    }

    #[test]
    fn maybe_create_with_nonce() {
        let nonce = UnguessableToken::create(&SystemRandom);
        let isolation_key = SharedDictionaryIsolationKey::maybe_create(
            &deps(),
            &graph(),
            &isolation_info(origin(URL1), Origin::new(), Some(nonce)),
        );
        assert!(isolation_key.is_none());
    }

    #[test]
    fn same_frame_origin_same_top_frame_site() {
        let key1 = SharedDictionaryIsolationKey::new(origin(URL1), site(URL1));
        let key2 = SharedDictionaryIsolationKey::new(origin(URL1), site(URL1));
        assert_eq!(key1, key2);
    }

    #[test]
    fn different_frame_origin_same_top_frame_site() {
        let key1 =
            SharedDictionaryIsolationKey::new(origin("https://www1.origin1.test/"), site(URL1));
        let key2 =
            SharedDictionaryIsolationKey::new(origin("https://www2.origin1.test/"), site(URL1));
        assert_ne!(key1, key2);
    }

    #[test]
    fn same_frame_origin_different_top_frame_site() {
        let key1 = SharedDictionaryIsolationKey::new(origin(URL1), site(URL1));
        let key2 = SharedDictionaryIsolationKey::new(origin(URL1), site("https://origin2.test/"));
        assert_ne!(key1, key2);
    }

    #[test]
    fn denied_for_pervasive_isolation_key() {
        let pervasive = origin("https://shared-dictionary-pervasive.invalid");
        assert!(SharedDictionaryIsolationKey::maybe_create(
            &deps(),
            &graph(),
            &isolation_info(pervasive.clone(), pervasive.clone(), None),
        )
        .is_none());
        let pervasive_site = SchemefulSite::from_origin(&deps(), &graph(), &pervasive);
        let nik = NetworkIsolationKey::new(
            pervasive_site.clone(),
            pervasive_site,
            None,
            NetworkIsolationPartition::General,
        )
        .expect("the key has no nonce, so it is valid");
        assert!(
            SharedDictionaryIsolationKey::maybe_create_from_network_isolation_key(
                &nik,
                &Some(pervasive),
            )
            .is_none()
        );
    }
}
