// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of services/network/public/cpp/cookie_manager_mojom_traits_unittest.cc.
//!
//! The C++ tests serialize a value through a Mojo message and read it back.
//! Here a round trip is `to_mojom` followed by `from_mojom`, which has the
//! same `Read` rules but no bytes.

use std::collections::BTreeSet;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use chromium_base::token::UnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as WireToken;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;
use net_cookies_s1::canonical_cookie::{
    CanonicalCookie, CookieAndLineWithAccessResult, CookieWithAccessResult,
};
use net_cookies_s1::cookie_util::CookieEnv;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::{
    CookieAccessSemantics, CookieEffectiveSameSite, CookiePriority, CookieSameSite,
    CookieScopeSemantics, CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_inclusion_status::{
    CookieInclusionStatus, ExclusionReason, ExemptionReason, WarningReason,
};
use net_cookies_s2::cookie_options::{
    ContextDowngradeType, ContextMetadata, ContextRedirectTypeBug1221316, ContextType,
    CookieOptions, HttpMethod, SameSiteCookieContext,
};
use net_cookies_s2::cookie_partition_key::{AncestorChainBit, CookiePartitionKey};
use net_disk_cache_s2::cookie_partition_key_collection::CookiePartitionKeyCollection;
use net_disk_cache_s3::cookies::cookie_change_dispatcher::{CookieChangeCause, CookieChangeInfo};
use third_party_api::icu::Idna;
use url_parse_s1::{gurl, Url};
use url_s1::parsed::{PORT_INVALID, PORT_UNSPECIFIED};
use url_s3::origin::{Nonce, Origin};

use crate::cookie_manager_mojom_traits::*;

/// IDNA without ICU, as in the fixture of the C++ tests: no host that is not
/// ASCII can be converted.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The state that a `CookieEnv` borrows, as in the fixtures of the cookie tests.
struct Fixture {
    features: FeatureList,
    histograms: Histograms,
    now: Time,
    deps: Url<'static>,
    idna: NoIdna,
    suffixes: RuleList,
    should_record: Box<dyn Fn() -> bool>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            features: FeatureList::default(),
            histograms: Histograms::default(),
            now: Time::default(),
            deps: Url::default(),
            idna: NoIdna,
            suffixes: RuleList::new(&["com", "net", "org"], &[]),
            should_record: Box::new(|| true),
        }
    }

    fn env(&self) -> CookieEnv<'_, Url<'static>> {
        CookieEnv {
            deps: &self.deps,
            idna: &self.idna,
            suffixes: &self.suffixes,
            features: &self.features,
            now: self.now,
            histograms: &self.histograms,
            should_record_subsampled: &*self.should_record,
        }
    }
}

/// `net::CanonicalCookie::CreateUnsafeCookieForTesting` with the arguments of
/// the tests. The `partition_key` is `None`, and `source_port` is given.
#[allow(clippy::too_many_arguments)]
fn unsafe_cookie(
    name: &str,
    value: &str,
    domain: &str,
    path: &str,
    secure: bool,
    httponly: bool,
    same_site: CookieSameSite,
    priority: CookiePriority,
    source_type: CookieSourceType,
    partition_key: Option<CookiePartitionKey>,
    source_scheme: CookieSourceScheme,
    source_port: i32,
) -> CanonicalCookie {
    CanonicalCookie::create_unsafe_cookie_for_testing(
        name,
        value,
        domain,
        path,
        Time::default(),
        Time::default(),
        Time::default(),
        Time::default(),
        secure,
        httponly,
        same_site,
        priority,
        source_type,
        partition_key,
        source_scheme,
        source_port,
    )
}

/// The cookie of the tests that build `CreateUnsafeCookieForTesting` with the
/// defaults: `A=B` on `x.y`, path `/path`, port unset.
fn default_cookie(secure: bool, httponly: bool, same_site: CookieSameSite) -> CanonicalCookie {
    unsafe_cookie(
        "A",
        "B",
        "x.y",
        "/path",
        secure,
        httponly,
        same_site,
        CookiePriority::Low,
        CookieSourceType::Other,
        None,
        CookieSourceScheme::Unset,
        PORT_UNSPECIFIED,
    )
}

/// A partition key for `url`, as `FromURLForTesting` builds it.
fn partition_key(
    fixture: &Fixture,
    url: &str,
    bit: AncestorChainBit,
    nonce: Option<UnguessableToken>,
) -> CookiePartitionKey {
    CookiePartitionKey::from_url_for_testing(
        &fixture.deps,
        &fixture.suffixes,
        &gurl(url),
        bit,
        nonce,
    )
}

/// Checks that the fields of two cookies agree on the attributes that the
/// C++ tests compare.
fn assert_same_cookie(original: &CanonicalCookie, copied: &CanonicalCookie) {
    assert_eq!(original.name(), copied.name());
    assert_eq!(original.value(), copied.value());
    assert_eq!(original.domain(), copied.domain());
    assert_eq!(original.path(), copied.path());
    assert_eq!(original.creation_date(), copied.creation_date());
    assert_eq!(original.last_access_date(), copied.last_access_date());
    assert_eq!(original.expiry_date(), copied.expiry_date());
    assert_eq!(original.last_update_date(), copied.last_update_date());
    assert_eq!(original.secure_attribute(), copied.secure_attribute());
    assert_eq!(original.is_http_only(), copied.is_http_only());
    assert_eq!(original.same_site(), copied.same_site());
    assert_eq!(original.priority(), copied.priority());
    assert_eq!(original.source_type(), copied.source_type());
}

/// `CanonicalCookie` round trip through the mojom form and back through
/// `FromStorage`. `None` if either direction refuses the value.
fn cookie_round_trip(fixture: &Fixture, cookie: &CanonicalCookie) -> Option<CanonicalCookie> {
    let wire = canonical_cookie_to_mojom(cookie)?;
    canonical_cookie_from_mojom(&fixture.env(), wire)
}

#[test]
fn roundtrips_canonical_cookie() {
    let fixture = Fixture::new();
    let original = unsafe_cookie(
        "A",
        "B",
        "x.y",
        "/path",
        false,
        false,
        CookieSameSite::NoRestriction,
        CookiePriority::Low,
        CookieSourceType::Other,
        None,
        CookieSourceScheme::Secure,
        8433,
    );
    let copied = cookie_round_trip(&fixture, &original).expect("a canonical cookie round trips");
    assert_same_cookie(&original, &copied);
    assert_eq!(copied.partition_key(), None);
    assert_eq!(original.source_scheme(), copied.source_scheme());
    assert_eq!(original.source_port(), copied.source_port());
    assert_eq!(original.source_type(), copied.source_type());

    // Port edge cases: unspecified.
    let original_unspecified = unsafe_cookie(
        "A",
        "B",
        "x.y",
        "/path",
        false,
        false,
        CookieSameSite::NoRestriction,
        CookiePriority::Low,
        CookieSourceType::Other,
        None,
        CookieSourceScheme::Secure,
        PORT_UNSPECIFIED,
    );
    let copied_unspecified =
        cookie_round_trip(&fixture, &original_unspecified).expect("unspecified port round trips");
    assert_eq!(
        original_unspecified.source_port(),
        copied_unspecified.source_port()
    );

    // Port edge cases: invalid.
    let original_invalid = unsafe_cookie(
        "A",
        "B",
        "x.y",
        "/path",
        false,
        false,
        CookieSameSite::NoRestriction,
        CookiePriority::Low,
        CookieSourceType::Other,
        None,
        CookieSourceScheme::Secure,
        PORT_INVALID,
    );
    let copied_invalid =
        cookie_round_trip(&fixture, &original_invalid).expect("invalid port round trips");
    assert_eq!(original_invalid.source_port(), copied_invalid.source_port());

    // The serializer refuses a cookie that is not canonical: a newline in the name.
    let non_canonical = unsafe_cookie(
        "A\n",
        "B",
        "x.y",
        "/path",
        false,
        false,
        CookieSameSite::NoRestriction,
        CookiePriority::Low,
        CookieSourceType::Other,
        None,
        CookieSourceScheme::Unset,
        PORT_UNSPECIFIED,
    );
    assert!(cookie_round_trip(&fixture, &non_canonical).is_none());
}

#[test]
fn roundtrips_cookie_access_result() {
    let original = CookieAccessResult {
        effective_same_site: CookieEffectiveSameSite::LaxMode,
        status: CookieInclusionStatus::make_from_reasons_for_testing(
            BTreeSet::from([ExclusionReason::SamesiteUnspecifiedTreatedAsLax]),
            BTreeSet::from([WarningReason::SamesiteUnspecifiedCrossSiteContext]),
            ExemptionReason::None,
        ),
        access_semantics: CookieAccessSemantics::Legacy,
        scope_semantics: CookieScopeSemantics::Legacy,
        is_allowed_to_access_secure_cookies: true,
    };
    let wire = cookie_access_result_to_mojom(&original);
    let copied = cookie_access_result_from_mojom(&wire).expect("the status is valid");
    assert_eq!(original.effective_same_site, copied.effective_same_site);
    assert!(copied
        .status
        .has_exactly_exclusion_reasons_for_testing(BTreeSet::from([
            ExclusionReason::SamesiteUnspecifiedTreatedAsLax
        ])));
    assert!(copied
        .status
        .has_exactly_warning_reasons_for_testing(BTreeSet::from([
            WarningReason::SamesiteUnspecifiedCrossSiteContext
        ])));
    assert_eq!(
        original.is_allowed_to_access_secure_cookies,
        copied.is_allowed_to_access_secure_cookies
    );
}

#[test]
fn roundtrips_cookie_with_access_result() {
    let fixture = Fixture::new();
    let original_cookie = default_cookie(true, false, CookieSameSite::NoRestriction);
    let original = CookieWithAccessResult {
        cookie: original_cookie.clone(),
        access_result: CookieAccessResult::default(),
    };
    let wire = cookie_with_access_result_to_mojom(&original).expect("the cookie converts");
    let copied = cookie_with_access_result_from_mojom(&fixture.env(), wire).expect("it reads back");
    assert_same_cookie(&original.cookie, &copied.cookie);
    assert_eq!(
        original.access_result.effective_same_site,
        copied.access_result.effective_same_site
    );
    assert_eq!(original.access_result.status, copied.access_result.status);
}

#[test]
fn roundtrips_cookie_and_line_with_access_result() {
    let fixture = Fixture::new();
    let original_cookie = default_cookie(true, false, CookieSameSite::NoRestriction);
    let original = CookieAndLineWithAccessResult {
        cookie: Some(original_cookie.clone()),
        cookie_string: "cookie-string".to_owned(),
        access_result: CookieAccessResult::default(),
    };
    let wire = cookie_and_line_with_access_result_to_mojom(&original).expect("the cookie converts");
    let copied =
        cookie_and_line_with_access_result_from_mojom(&fixture.env(), wire).expect("it reads back");
    let copied_cookie = copied.cookie.expect("the cookie is present");
    assert_same_cookie(&original_cookie, &copied_cookie);
    assert_eq!(
        original.access_result.effective_same_site,
        copied.access_result.effective_same_site
    );
    assert_eq!(original.cookie_string, copied.cookie_string);
}

#[test]
fn roundtrips_cookie_same_site() {
    for cookie_state in [
        CookieSameSite::NoRestriction,
        CookieSameSite::LaxMode,
        CookieSameSite::StrictMode,
        CookieSameSite::Unspecified,
    ] {
        let roundtrip = cookie_same_site_from_mojom(cookie_same_site_to_mojom(cookie_state));
        assert_eq!(cookie_state, roundtrip);
    }
}

#[test]
fn roundtrips_cookie_effective_same_site() {
    for cookie_state in [
        CookieEffectiveSameSite::NoRestriction,
        CookieEffectiveSameSite::LaxMode,
        CookieEffectiveSameSite::StrictMode,
        CookieEffectiveSameSite::LaxModeAllowUnsafe,
        CookieEffectiveSameSite::Undefined,
    ] {
        let roundtrip = cookie_effective_same_site_from_mojom(cookie_effective_same_site_to_mojom(
            cookie_state,
        ));
        assert_eq!(cookie_state, roundtrip);
    }
}

#[test]
fn roundtrips_context_type() {
    for context_type in [
        ContextType::CrossSite,
        ContextType::SameSiteLaxMethodUnsafe,
        ContextType::SameSiteLax,
        ContextType::SameSiteStrict,
    ] {
        let roundtrip = context_type_from_mojom(context_type_to_mojom(context_type));
        assert_eq!(context_type, roundtrip);
    }
}

#[test]
fn roundtrips_cookie_access_semantics() {
    for access_semantics in [
        CookieAccessSemantics::Unknown,
        CookieAccessSemantics::Nonlegacy,
        CookieAccessSemantics::Legacy,
    ] {
        let roundtrip =
            cookie_access_semantics_from_mojom(cookie_access_semantics_to_mojom(access_semantics));
        assert_eq!(access_semantics, roundtrip);
    }
}

#[test]
fn roundtrips_cookie_source_scheme() {
    for source_scheme in [
        CookieSourceScheme::Unset,
        CookieSourceScheme::NonSecure,
        CookieSourceScheme::Secure,
    ] {
        let roundtrip =
            cookie_source_scheme_from_mojom(cookie_source_scheme_to_mojom(source_scheme));
        assert_eq!(source_scheme, roundtrip);
    }
}

#[test]
fn roundtrips_cookie_change_cause() {
    for change_cause in [
        CookieChangeCause::Inserted,
        CookieChangeCause::Explicit,
        CookieChangeCause::UnknownDeletion,
        CookieChangeCause::Overwrite,
        CookieChangeCause::Expired,
        CookieChangeCause::Evicted,
        CookieChangeCause::ExpiredOverwrite,
        CookieChangeCause::InsertedNoChangeOverwrite,
        CookieChangeCause::InsertedNoValueChangeOverwrite,
    ] {
        let roundtrip = cookie_change_cause_from_mojom(cookie_change_cause_to_mojom(change_cause));
        assert_eq!(change_cause, roundtrip);
    }
}

#[test]
fn roundtrips_cookie_same_site_context_metadata_downgrade_type() {
    for downgrade in [
        ContextDowngradeType::NoDowngrade,
        ContextDowngradeType::StrictToLax,
        ContextDowngradeType::StrictToCross,
        ContextDowngradeType::LaxToCross,
    ] {
        let roundtrip =
            context_downgrade_type_from_mojom(context_downgrade_type_to_mojom(downgrade));
        assert_eq!(downgrade, roundtrip);
    }
}

#[test]
fn roundtrips_context_redirect_type_bug_1221316() {
    for redirect in [
        ContextRedirectTypeBug1221316::Unset,
        ContextRedirectTypeBug1221316::NoRedirect,
        ContextRedirectTypeBug1221316::CrossSiteRedirect,
        ContextRedirectTypeBug1221316::PartialSameSiteRedirect,
        ContextRedirectTypeBug1221316::AllSameSiteRedirect,
    ] {
        let roundtrip = context_redirect_type_bug_1221316_from_mojom(
            context_redirect_type_bug_1221316_to_mojom(redirect),
        );
        assert_eq!(redirect, roundtrip);
    }
}

#[test]
fn roundtrips_cookie_same_site_context_metadata() {
    let mut metadata = ContextMetadata::default();
    let roundtrip = context_metadata_from_mojom(&context_metadata_to_mojom(&metadata));
    assert_eq!(metadata, roundtrip);

    metadata.cross_site_redirect_downgrade = ContextDowngradeType::StrictToLax;
    metadata.redirect_type_bug_1221316 = ContextRedirectTypeBug1221316::PartialSameSiteRedirect;
    let roundtrip = context_metadata_from_mojom(&context_metadata_to_mojom(&metadata));
    assert_eq!(metadata, roundtrip);
}

#[test]
fn roundtrips_cookie_same_site_context() {
    let all_context_types = [
        ContextType::CrossSite,
        ContextType::SameSiteLaxMethodUnsafe,
        ContextType::SameSiteLax,
        ContextType::SameSiteStrict,
    ];
    let metadata1 = ContextMetadata {
        cross_site_redirect_downgrade: ContextDowngradeType::StrictToLax,
        redirect_type_bug_1221316: ContextRedirectTypeBug1221316::CrossSiteRedirect,
        ..Default::default()
    };
    let metadata2 = ContextMetadata {
        cross_site_redirect_downgrade: ContextDowngradeType::LaxToCross,
        redirect_type_bug_1221316: ContextRedirectTypeBug1221316::NoRedirect,
        ..Default::default()
    };
    let metadatas = [ContextMetadata::default(), metadata1, metadata2];

    for context_type in all_context_types {
        for schemeful_context_type in all_context_types {
            for metadata in &metadatas {
                for schemeful_metadata in &metadatas {
                    let mut context_in = SameSiteCookieContext::new(
                        context_type,
                        context_type,
                        *metadata,
                        *schemeful_metadata,
                    );
                    context_in.set_context_types_for_testing(context_type, schemeful_context_type);
                    let copy = same_site_cookie_context_from_mojom(
                        &same_site_cookie_context_to_mojom(&context_in),
                    );
                    // The C++ round trip fails exactly when the schemeful context
                    // is more trusting than the context.
                    assert_eq!(copy.is_some(), schemeful_context_type <= context_type);
                    if let Some(copy) = copy {
                        assert!(context_in.complete_equivalence_for_testing(&copy));
                    }
                }
            }
        }
    }
}

#[test]
fn roundtrips_cookie_partition_key() {
    let fixture = Fixture::new();
    let nonce = UnguessableToken::deserialize(1, 2);
    let originals = [
        partition_key(
            &fixture,
            "https://toplevelsite.com",
            AncestorChainBit::SameSite,
            None,
        ),
        partition_key(
            &fixture,
            "https://toplevelsite.com",
            AncestorChainBit::SameSite,
            None,
        ),
        partition_key(
            &fixture,
            "https://toplevelsite.com",
            AncestorChainBit::CrossSite,
            None,
        ),
        partition_key(
            &fixture,
            "https://toplevelsite.com",
            AncestorChainBit::SameSite,
            nonce,
        ),
        partition_key(
            &fixture,
            "https://toplevelsite.com",
            AncestorChainBit::CrossSite,
            nonce,
        ),
    ];
    for original in originals {
        let wire = cookie_partition_key_to_mojom(&original).expect("the site converts");
        let copied = cookie_partition_key_from_mojom(&fixture.env(), &wire).expect("it reads back");
        assert_eq!(original, copied);
    }
}

/// The site of an opaque origin with `token` as its nonce, and the precursor
/// `https://toplevelsite.com`.
fn opaque_site_with_nonce(fixture: &Fixture, token: UnguessableToken) -> SchemefulSite {
    let origin = Origin::create_opaque_from_normalized_precursor_tuple(
        b"https".to_vec(),
        b"toplevelsite.com".to_vec(),
        0,
        Nonce::from_token(token),
    );
    SchemefulSite::from_origin(&fixture.deps, &fixture.suffixes, &origin)
}

#[test]
fn roundtrips_cookie_partition_key_with_opaque_site() {
    let fixture = Fixture::new();
    let token = UnguessableToken::deserialize(3, 4).expect("a nonzero token");
    let site = opaque_site_with_nonce(&fixture, token);
    assert!(site.internal_value().opaque());
    for bit in [AncestorChainBit::SameSite, AncestorChainBit::CrossSite] {
        for nonce in [None, UnguessableToken::deserialize(5, 6)] {
            let original = CookiePartitionKey::from_wire(site.clone(), bit, nonce);
            let wire = cookie_partition_key_to_mojom(&original).expect("an opaque site converts");
            // The precursor tuple is sent, with the nonce of the origin.
            let origin = &wire.site.site_as_origin;
            assert_eq!(origin.scheme, "https");
            assert_eq!(origin.host, "toplevelsite.com");
            assert_eq!(origin.port, 0);
            let sent = origin.nonce_if_opaque.as_ref().expect("the nonce is sent");
            assert_eq!(
                (sent.high, sent.low),
                (token.token().high, token.token().low)
            );
            let copied =
                cookie_partition_key_from_mojom(&fixture.env(), &wire).expect("it reads back");
            assert_eq!(original, copied);
            assert!(copied.site().internal_value().opaque());
        }
    }
}

#[test]
fn roundtrips_cookie_partition_key_with_default_opaque_site() {
    // The default origin is opaque, with an empty precursor and a nonce that is
    // made when it is first sent.
    let fixture = Fixture::new();
    let site = SchemefulSite::from_origin(&fixture.deps, &fixture.suffixes, &Origin::new());
    assert!(site.internal_value().opaque());
    let original = CookiePartitionKey::from_wire(site, AncestorChainBit::CrossSite, None);
    let wire = cookie_partition_key_to_mojom(&original).expect("an opaque site converts");
    let origin = &wire.site.site_as_origin;
    assert_eq!(origin.scheme, "");
    assert_eq!(origin.host, "");
    assert!(origin.nonce_if_opaque.is_some());
    let copied = cookie_partition_key_from_mojom(&fixture.env(), &wire).expect("it reads back");
    assert_eq!(original, copied);
}

#[test]
fn refuses_opaque_site_with_zero_nonce() {
    let fixture = Fixture::new();
    let token = UnguessableToken::deserialize(3, 4).expect("a nonzero token");
    let site = opaque_site_with_nonce(&fixture, token);
    let original = CookiePartitionKey::from_wire(site, AncestorChainBit::SameSite, None);
    let mut wire = cookie_partition_key_to_mojom(&original).expect("an opaque site converts");
    wire.site.site_as_origin.nonce_if_opaque = Some(WireToken { high: 0, low: 0 });
    assert!(cookie_partition_key_from_mojom(&fixture.env(), &wire).is_none());
}

#[test]
fn roundtrips_ancestor_chain_bit() {
    let fixture = Fixture::new();
    let cases = [
        (
            partition_key(
                &fixture,
                "https://toplevelsite.com",
                AncestorChainBit::CrossSite,
                None,
            ),
            true,
        ),
        (
            partition_key(
                &fixture,
                "https://toplevelsite.com",
                AncestorChainBit::SameSite,
                None,
            ),
            false,
        ),
    ];
    for (key, expected_third_party) in cases {
        let wire = cookie_partition_key_to_mojom(&key).expect("the site converts");
        let copied = cookie_partition_key_from_mojom(&fixture.env(), &wire).expect("it reads back");
        assert_eq!(key.is_third_party(), copied.is_third_party());
        assert_eq!(key.is_third_party(), expected_third_party);
    }
}

// The keys hold a nonce cache in a `Cell`, as in the C++ `std::set` of keys.
#[allow(clippy::mutable_key_type)]
#[test]
fn roundtrips_cookie_partition_key_collection() {
    let fixture = Fixture::new();
    let env = fixture.env();
    let round_trip = |original: &CookiePartitionKeyCollection| {
        let wire = cookie_partition_key_collection_to_mojom(original).expect("it converts");
        cookie_partition_key_collection_from_mojom(&env, &wire).expect("it reads back")
    };

    {
        let original = CookiePartitionKeyCollection::from_keys(BTreeSet::new());
        let copied = round_trip(&original);
        assert!(!copied.contains_all_keys());
        assert_eq!(0, copied.partition_keys().len());
    }
    {
        let key = partition_key(
            &fixture,
            "https://www.example.com",
            AncestorChainBit::SameSite,
            None,
        );
        let original = CookiePartitionKeyCollection::from_key(key.clone());
        let copied = round_trip(&original);
        assert!(!copied.contains_all_keys());
        assert_eq!(BTreeSet::from([key]), *copied.partition_keys());
    }
    {
        // The C++ test checks the keys of "a.foo.com" and "b.bar.com" as the
        // keys of "b.foo.com" and "a.bar.com", since the sites are the same.
        let original = CookiePartitionKeyCollection::from_keys(BTreeSet::from([
            partition_key(
                &fixture,
                "https://a.foo.com",
                AncestorChainBit::SameSite,
                None,
            ),
            partition_key(
                &fixture,
                "https://b.bar.com",
                AncestorChainBit::SameSite,
                None,
            ),
        ]));
        let copied = round_trip(&original);
        assert!(!copied.contains_all_keys());
        let expected = BTreeSet::from([
            partition_key(
                &fixture,
                "https://b.foo.com",
                AncestorChainBit::SameSite,
                None,
            ),
            partition_key(
                &fixture,
                "https://a.bar.com",
                AncestorChainBit::SameSite,
                None,
            ),
        ]);
        assert_eq!(expected, *copied.partition_keys());
    }
    {
        let original = CookiePartitionKeyCollection::contains_all();
        let copied = round_trip(&original);
        assert!(copied.contains_all_keys());
    }
}

#[test]
fn roundtrips_cookie_options() {
    {
        let least_trusted = CookieOptions {
            return_excluded_cookies: true,
            ..CookieOptions::default()
        };
        let copy = cookie_options_from_mojom(&cookie_options_to_mojom(&least_trusted))
            .expect("the context is valid");
        assert!(copy.exclude_httponly);
        assert_eq!(
            SameSiteCookieContext::from_context(ContextType::CrossSite),
            copy.same_site_cookie_context
        );
        assert!(copy.return_excluded_cookies);
    }
    {
        let very_trusted = CookieOptions {
            exclude_httponly: false,
            same_site_cookie_context: SameSiteCookieContext::make_inclusive(),
            ..CookieOptions::default()
        };
        let copy = cookie_options_from_mojom(&cookie_options_to_mojom(&very_trusted))
            .expect("the context is valid");
        assert!(!copy.exclude_httponly);
        assert_eq!(
            SameSiteCookieContext::make_inclusive(),
            copy.same_site_cookie_context
        );
        assert!(!copy.return_excluded_cookies);
    }
}

#[test]
fn roundtrips_cookie_change_info() {
    let fixture = Fixture::new();
    let original_cookie = unsafe_cookie(
        "A",
        "B",
        "x.y",
        "/path",
        false,
        false,
        CookieSameSite::Unspecified,
        CookiePriority::Low,
        CookieSourceType::Other,
        None,
        CookieSourceScheme::Unset,
        PORT_UNSPECIFIED,
    );
    let original = CookieChangeInfo::new(
        original_cookie,
        CookieAccessResult {
            effective_same_site: CookieEffectiveSameSite::Undefined,
            status: CookieInclusionStatus::default(),
            access_semantics: CookieAccessSemantics::Legacy,
            scope_semantics: CookieScopeSemantics::Legacy,
            is_allowed_to_access_secure_cookies: false,
        },
        CookieChangeCause::Explicit,
    );
    let wire = cookie_change_info_to_mojom(&original).expect("the cookie converts");
    let copied = cookie_change_info_from_mojom(&fixture.env(), wire).expect("it reads back");
    assert_same_cookie(&original.cookie, &copied.cookie);
    assert_eq!(
        original.access_result.access_semantics,
        copied.access_result.access_semantics
    );
    assert_eq!(
        original.access_result.scope_semantics,
        copied.access_result.scope_semantics
    );
    assert_eq!(original.cause, copied.cause);
}

#[test]
fn roundtrips_http_method() {
    for method in [
        HttpMethod::Unset,
        HttpMethod::Unknown,
        HttpMethod::Get,
        HttpMethod::Head,
        HttpMethod::Post,
        HttpMethod::Put,
        HttpMethod::Delete,
        HttpMethod::Connect,
        HttpMethod::Options,
        HttpMethod::Trace,
        HttpMethod::Patch,
    ] {
        let roundtrip = http_method_from_mojom(http_method_to_mojom(method));
        assert_eq!(method, roundtrip);
    }
}
