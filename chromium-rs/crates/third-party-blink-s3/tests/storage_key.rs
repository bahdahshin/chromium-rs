// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/storage_key/storage_key_unittest.cc`.
//!
//! The C++ fixture uses the real public suffix list and global feature flags.
//! Here the suffix list is the small list of [`Ctx::new`], and the feature
//! flags are a [`FeatureList`] that each test sets up. Rules that the C++
//! tests depend on are listed in the rules of [`Ctx::new`].

use chromium_base::feature::FeatureList;
use chromium_base::token::UnguessableToken;
use chromium_mojom::third_party::blink::public::mojom::storage_key::ancestor_chain_bit::AncestorChainBit as Bit;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s3::features::THIRD_PARTY_STORAGE_PARTITIONING;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use third_party_blink_s3::storage_key::{StorageKey, StorageKeyEnv};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;

/// The state of one test: the URL parser, the suffix list and the features.
struct Ctx {
    deps: Url<'static>,
    graph: RuleList,
    features: FeatureList,
}

impl Ctx {
    /// The C++ fixture: storage partitioning has its default state.
    fn new() -> Self {
        Self {
            deps: Url::default(),
            graph: RuleList::new(&["com", "org", "example", "test", "co.uk"], &[]),
            features: FeatureList::default(),
        }
    }

    /// The state of `ScopedFeatureList::InitAndDisableFeature` or
    /// `InitAndEnableFeature`.
    fn with_partitioning(enabled: bool) -> Self {
        let mut ctx = Self::new();
        ctx.features
            .set_enabled(&THIRD_PARTY_STORAGE_PARTITIONING, enabled);
        ctx
    }

    fn env(&self) -> StorageKeyEnv<'_, Url<'static>> {
        StorageKeyEnv {
            deps: &self.deps,
            graph: &self.graph,
            features: &self.features,
        }
    }

    /// `url::Origin::Create(GURL(text))`.
    fn origin(&self, text: &str) -> Origin {
        Origin::create(&self.deps, &GURL::from_bytes(&self.deps, text.as_bytes()))
    }

    /// `net::SchemefulSite(GURL(text))`.
    fn site(&self, text: &str) -> SchemefulSite {
        SchemefulSite::from_url(
            &self.deps,
            &self.graph,
            &GURL::from_bytes(&self.deps, text.as_bytes()),
        )
    }

    /// `net::SchemefulSite(origin)`.
    fn site_of(&self, origin: &Origin) -> SchemefulSite {
        SchemefulSite::from_origin(&self.deps, &self.graph, origin)
    }

    /// `IsThirdPartyStoragePartitioningEnabled()`, the default argument of
    /// `StorageKey::Create`.
    fn partitioning(&self) -> bool {
        StorageKey::is_third_party_storage_partitioning_enabled(&self.features)
    }

    /// `StorageKey::Create(origin, site, bit)` with the default argument.
    fn create(&self, origin: &Origin, site: &SchemefulSite, bit: Bit) -> StorageKey {
        StorageKey::create(&self.env(), origin, site, bit, self.partitioning())
    }

    fn first_party(&self, origin: &Origin) -> StorageKey {
        StorageKey::create_first_party(&self.env(), origin)
    }

    fn with_nonce(&self, origin: &Origin, nonce: &UnguessableToken) -> StorageKey {
        StorageKey::create_with_nonce(&self.env(), origin, nonce)
    }

    fn key_from_text(&self, text: &str) -> StorageKey {
        StorageKey::create_from_string_for_testing(&self.env(), text)
    }

    fn deserialize(&self, text: &[u8]) -> Option<StorageKey> {
        StorageKey::deserialize(&self.env(), text)
    }

    fn serialize(&self, key: &StorageKey) -> Vec<u8> {
        key.serialize(&self.env())
    }

    /// `base::UnguessableToken::CreateForTesting(high, low)`.
    fn token(high: u64, low: u64) -> UnguessableToken {
        UnguessableToken::deserialize(high, low).expect("test tokens are not zero")
    }

    /// `GetOpaqueSite`: an opaque site with a nonce and a precursor.
    fn opaque_site(&self, high: u64, low: u64, url: &str) -> SchemefulSite {
        let tuple =
            SchemeHostPort::from_gurl(&self.deps, &GURL::from_bytes(&self.deps, url.as_bytes()));
        let origin = Origin::create_with_nonce(Self::token(high, low), tuple);
        self.site_of(&origin)
    }
}

/// `IsOpaque`: both the origin and the top-level site are opaque.
fn is_opaque(key: &StorageKey) -> bool {
    key.origin().opaque() && key.top_level_site().opaque()
}

/// `StorageKeyTest.ConstructionValidity`.
#[test]
fn construction_validity() {
    let ctx = Ctx::new();
    let empty = StorageKey::default();
    assert!(is_opaque(&empty));

    // These cases will have the same origin for both `origin` and
    // `top_level_site`.
    let valid_origin = ctx.origin("https://example.com");
    let valid = ctx.first_party(&valid_origin);
    assert!(!is_opaque(&valid));
    // Since the same origin is used for both `origin` and `top_level_site`, it
    // is by definition same-site.
    assert_eq!(valid.ancestor_chain_bit(), Bit::kSameSite);

    let invalid_origin = ctx.origin("I'm not a valid URL.");
    let invalid = ctx.first_party(&invalid_origin);
    assert!(is_opaque(&invalid));
}

/// `StorageKeyTest.EquivalenceUnpartitioned`.
#[test]
fn equivalence_unpartitioned() {
    let ctx = Ctx::with_partitioning(false);
    let origin1 = ctx.origin("https://example.com");
    let origin2 = ctx.origin("https://test.example");
    let origin3 = Origin::new();
    // Create another opaque origin different from origin3.
    let origin4 = Origin::new();
    let nonce1 = Ctx::token(1, 2);
    let nonce2 = Ctx::token(3, 4);

    // Ensure that the opaque origins produce opaque StorageKeys.
    assert!(is_opaque(&ctx.first_party(&origin3)));
    assert!(is_opaque(&ctx.first_party(&origin4)));

    let site1 = ctx.site_of(&origin1);
    let site2 = ctx.site_of(&origin2);
    let cases = vec![
        // StorageKeys made from the same origin are equivalent.
        (ctx.first_party(&origin1), ctx.first_party(&origin1), true),
        (ctx.first_party(&origin2), ctx.first_party(&origin2), true),
        (ctx.first_party(&origin3), ctx.first_party(&origin3), true),
        (ctx.first_party(&origin4), ctx.first_party(&origin4), true),
        // StorageKeys made from the same origin and nonce are equivalent.
        (
            ctx.with_nonce(&origin1, &nonce1),
            ctx.with_nonce(&origin1, &nonce1),
            true,
        ),
        (
            ctx.with_nonce(&origin1, &nonce2),
            ctx.with_nonce(&origin1, &nonce2),
            true,
        ),
        (
            ctx.with_nonce(&origin2, &nonce1),
            ctx.with_nonce(&origin2, &nonce1),
            true,
        ),
        // StorageKeys made from different origins are not equivalent.
        (ctx.first_party(&origin1), ctx.first_party(&origin2), false),
        (ctx.first_party(&origin3), ctx.first_party(&origin4), false),
        (
            ctx.with_nonce(&origin1, &nonce1),
            ctx.with_nonce(&origin2, &nonce1),
            false,
        ),
        // StorageKeys made from different nonces are not equivalent.
        (
            ctx.with_nonce(&origin1, &nonce1),
            ctx.with_nonce(&origin1, &nonce2),
            false,
        ),
        // StorageKeys made from different origins and nonce are not equivalent.
        (
            ctx.with_nonce(&origin1, &nonce1),
            ctx.with_nonce(&origin2, &nonce2),
            false,
        ),
        // When storage partitioning is disabled, the top-level site isn't taken
        // into account for equivalence.
        (
            ctx.create(&origin1, &site2, Bit::kCrossSite),
            ctx.first_party(&origin1),
            true,
        ),
        (
            ctx.create(&origin2, &site1, Bit::kCrossSite),
            ctx.first_party(&origin2),
            true,
        ),
    ];
    for (key1, key2, expected_equivalent) in cases {
        assert_eq!(key1 == key2, expected_equivalent);
    }
}

/// `StorageKeyTest.EquivalencePartitioned`.
#[test]
fn equivalence_partitioned() {
    let ctx = Ctx::with_partitioning(true);
    let origin1 = ctx.origin("https://example.com");
    let origin2 = ctx.origin("https://test.example");
    let site1 = SchemefulSite::from_origin(&ctx.deps, &ctx.graph, &origin1);
    let site2 = SchemefulSite::from_origin(&ctx.deps, &ctx.graph, &origin2);

    // Keys should only match when both the origin and top-level site are the
    // same, such as keys made from the single argument constructor and keys
    // created by the two argument constructor when both arguments are the same
    // origin.
    let one_arg_origin1 = ctx.first_party(&origin1);
    let one_arg_origin2 = ctx.first_party(&origin2);
    let two_arg_origin1_origin1 = ctx.create(&origin1, &site1, Bit::kSameSite);
    let two_arg_origin2_origin2 = ctx.create(&origin2, &site2, Bit::kSameSite);
    assert_eq!(one_arg_origin1, two_arg_origin1_origin1);
    assert_eq!(one_arg_origin2, two_arg_origin2_origin2);

    // And when the two argument constructor gets different values.
    let two_arg1_origin1_origin2 = ctx.create(&origin1, &site2, Bit::kCrossSite);
    let two_arg2_origin1_origin2 = ctx.create(&origin1, &site2, Bit::kCrossSite);
    let two_arg_origin2_origin1 = ctx.create(&origin2, &site1, Bit::kCrossSite);
    assert_eq!(two_arg1_origin1_origin2, two_arg2_origin1_origin2);

    // Otherwise they're not equivalent.
    assert_ne!(two_arg1_origin1_origin2, two_arg_origin1_origin1);
    assert_ne!(two_arg_origin2_origin1, two_arg_origin2_origin2);
    assert_ne!(two_arg1_origin1_origin2, two_arg_origin2_origin1);
}

/// `StorageKeyTest.SerializeFirstParty`.
#[test]
fn serialize_first_party() {
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        let cases = [
            ("https://example.com/", "https://example.com/"),
            // Trailing slash is added.
            ("https://example.com", "https://example.com/"),
            // Subdomains are preserved.
            ("http://sub.test.example/", "http://sub.test.example/"),
            // file: origins all serialize to "file:///".
            ("file:///", "file:///"),
            ("file:///foo/bar", "file:///"),
            ("file://example.fileshare.com/foo/bar", "file:///"),
        ];
        for (origin_str, expected_serialization) in cases {
            let key = ctx.key_from_text(origin_str);
            assert_eq!(
                ctx.serialize(&key),
                expected_serialization.as_bytes(),
                "origin {origin_str}, partitioning {toggle}"
            );
        }
    }
}

/// `StorageKeyTest.SerializeFirstPartyForLocalStorage`.
#[test]
fn serialize_first_party_for_local_storage() {
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        let cases = [
            // Trailing slash is removed.
            ("https://example.com/", "https://example.com"),
            ("https://example.com", "https://example.com"),
            // Subdomains are preserved.
            ("http://sub.test.example/", "http://sub.test.example"),
            // file: origins all serialize to "file://".
            ("file://", "file://"),
            ("file:///foo/bar", "file://"),
            ("file://example.fileshare.com/foo/bar", "file://"),
        ];
        for (origin_str, expected_serialization) in cases {
            let key = ctx.key_from_text(origin_str);
            assert_eq!(
                key.serialize_for_local_storage(&ctx.env()),
                expected_serialization.as_bytes(),
                "origin {origin_str}, partitioning {toggle}"
            );
        }
    }
}

/// `StorageKeyTest.SerializePartitioned`.
#[test]
fn serialize_partitioned() {
    let ctx = Ctx::with_partitioning(true);
    let site_example = ctx.site("https://example.com");
    let site_test = ctx.site("https://test.example");
    let cases = [
        // 3p context cases.
        (
            "https://example.com/",
            &site_test,
            Bit::kCrossSite,
            "https://example.com/^0https://test.example",
        ),
        (
            "https://sub.test.example/",
            &site_example,
            Bit::kCrossSite,
            "https://sub.test.example/^0https://example.com",
        ),
        (
            "https://example.com/",
            &site_example,
            Bit::kCrossSite,
            "https://example.com/^31",
        ),
    ];
    for (origin_str, top_level_site, bit, expected_serialization) in cases {
        let origin = ctx.origin(origin_str);
        let key = ctx.create(&origin, top_level_site, bit);
        assert_eq!(
            ctx.serialize(&key),
            expected_serialization.as_bytes(),
            "{origin_str}"
        );
        assert_eq!(
            key.serialize_for_local_storage(&ctx.env()),
            expected_serialization.as_bytes(),
            "{origin_str}"
        );
    }
}

/// `StorageKeyTest.SerializeNonce`.
#[test]
fn serialize_nonce() {
    let ctx = Ctx::new();
    let cases = [
        (
            "https://example.com/",
            Ctx::token(12345, 67890),
            "https://example.com/^112345^267890",
        ),
        (
            "https://test.example",
            Ctx::token(22222, 99999),
            "https://test.example/^122222^299999",
        ),
        (
            "https://sub.test.example/",
            Ctx::token(9876, 54321),
            "https://sub.test.example/^19876^254321",
        ),
        (
            "https://other.example/",
            Ctx::token(3735928559, 110521),
            "https://other.example/^13735928559^2110521",
        ),
    ];
    for (origin_str, nonce, expected_serialization) in cases {
        let origin = ctx.origin(origin_str);
        let key = ctx.with_nonce(&origin, &nonce);
        assert_eq!(
            ctx.serialize(&key),
            expected_serialization.as_bytes(),
            "{origin_str}"
        );
    }
}

/// `StorageKeyTest.Deserialize`.
#[test]
fn deserialize() {
    let ctx = Ctx::with_partitioning(true);
    // (serialized, expected has value, expected opaque)
    let cases: [(&str, bool, bool); 21] = [
        // Correct usage of origin.
        ("https://example.com/", true, false),
        // Correct usage of test.example origin.
        ("https://test.example/", true, false),
        // Correct usage of origin with port.
        ("https://example.com:90/", true, false),
        // Invalid origin URL.
        ("I'm not a valid URL.", false, false),
        // Empty string origin URL.
        ("", false, false),
        // Correct usage of origin and top-level site.
        ("https://example.com/^0https://test.example", true, false),
        // Incorrect separator value used for top-level site.
        ("https://example.com/^1https://test.example", false, false),
        // Correct usage of origin and top-level site with test.example.
        ("https://test.example/^0https://example.com", true, false),
        // Invalid top-level site.
        ("https://example.com/^0I'm not a valid URL.", false, false),
        // Invalid origin with top-level site scheme.
        ("I'm not a valid URL.^0https://example.com", false, false),
        // Correct usage of origin and nonce.
        ("https://example.com/^112345^267890", true, false),
        // Nonce high not followed by nonce low.
        ("https://example.com/^112345^167890", false, false),
        // Nonce high not followed by nonce low; invalid separator value.
        ("https://example.com/^112345^967890", false, false),
        // Values encoded with nonce separator not a valid nonce.
        ("https://example.com/^1nota^2nonce", false, false),
        // Invalid origin with nonce scheme.
        ("I'm not a valid URL.^112345^267890", false, false),
        // Nonce low was incorrectly encoded before nonce high.
        ("https://example.com/^212345^167890", false, false),
        // Malformed usage of three separator carets.
        ("https://example.com/^112345^267890^", false, false),
        // Incorrect: Separator not followed by data.
        ("https://example.com/^1^267890", false, false),
        // Malformed first party serialization.
        (
            "https://www.example.com/^0https://example.com",
            false,
            false,
        ),
        // Malformed ancestor chain bit value - outside range.
        ("https://example.com/^35", false, false),
        // Correct ancestor chain bit value.
        ("https://example.com/^31", true, false),
    ];
    for (serialized, expected_has_value, expected_opaque) in cases {
        let key = ctx.deserialize(serialized.as_bytes());
        assert_eq!(key.is_some(), expected_has_value, "{serialized}");
        if let Some(key) = key {
            assert_eq!(is_opaque(&key), expected_opaque, "{serialized}");
        }
    }
}

/// `StorageKeyTest.CreateFromStringForTesting`.
#[test]
fn create_from_string_for_testing() {
    let ctx = Ctx::new();
    let key1 = ctx.key_from_text("https://example.com/");
    let key2 = ctx.key_from_text("I'm not a valid URL.");
    let key3 = ctx.key_from_text("");
    assert!(!is_opaque(&key1));
    assert_eq!(key1, ctx.key_from_text("https://example.com/"));
    assert!(is_opaque(&key2));
    assert!(is_opaque(&key3));
}

/// `StorageKeyTest.SerializeDeserialize`.
#[test]
fn serialize_deserialize() {
    let ctx = Ctx::new();
    for test in [
        "https://example.com",
        "https://sub.test.example",
        "https://example.com:90",
        "file://",
        "file://example.fileshare.com",
    ] {
        let origin = ctx.origin(test);
        let key = ctx.first_party(&origin);
        let key_string = ctx.serialize(&key);
        let key_string_for_local_storage = key.serialize_for_local_storage(&ctx.env());
        let key_deserialized = ctx.deserialize(&key_string);
        let key_deserialized_from_local_storage =
            StorageKey::deserialize_for_local_storage(&ctx.env(), &key_string_for_local_storage);
        let key_deserialized = key_deserialized.expect("deserializes");
        let key_deserialized_from_local_storage =
            key_deserialized_from_local_storage.expect("deserializes for local storage");
        if origin.scheme() != b"file" {
            assert_eq!(key, key_deserialized, "{test}");
            assert_eq!(key, key_deserialized_from_local_storage, "{test}");
        } else {
            // file origins are all collapsed to file:// by serialization.
            assert_eq!(ctx.key_from_text("file://"), key_deserialized, "{test}");
            assert_eq!(
                ctx.key_from_text("file://"),
                key_deserialized_from_local_storage,
                "{test}"
            );
        }
    }
}

/// `StorageKeyTest.SerializeDeserializePartitioned`.
#[test]
fn serialize_deserialize_partitioned() {
    let ctx = Ctx::with_partitioning(true);
    let site_example = ctx.site("https://example.com");
    let site_test = ctx.site("https://test.example");
    let site_port = ctx.site("https://example.com:90");
    let site_file = ctx.site("file:///");
    let cases = [
        // 1p context case.
        ("https://example.com/", &site_example),
        ("https://test.example", &site_test),
        ("https://sub.test.example/", &site_test),
        ("https://example.com:90", &site_port),
        // 3p context case.
        ("https://example.com/", &site_test),
        ("https://sub.test.example/", &site_example),
        ("https://sub.test.example/", &site_port),
        // File case.
        ("file:///foo/bar", &site_file),
    ];
    for (origin_str, site) in cases {
        let origin = ctx.origin(origin_str);
        let bit = if ctx.site_of(&origin) == *site {
            Bit::kSameSite
        } else {
            Bit::kCrossSite
        };
        let key = ctx.create(&origin, site, bit);
        let key_string = ctx.serialize(&key);
        let key_string_for_local_storage = key.serialize_for_local_storage(&ctx.env());
        let key_deserialized = ctx.deserialize(&key_string);
        let key_deserialized_from_local_storage =
            StorageKey::deserialize_for_local_storage(&ctx.env(), &key_string_for_local_storage);
        let key_deserialized = key_deserialized.expect("deserializes");
        let key_deserialized_from_local_storage =
            key_deserialized_from_local_storage.expect("deserializes for local storage");
        if origin.scheme() != b"file" {
            assert_eq!(key, key_deserialized, "{origin_str}");
            assert_eq!(key, key_deserialized_from_local_storage, "{origin_str}");
        } else {
            // file origins are all collapsed to file:// by serialization.
            let expected = ctx.create(&ctx.origin("file://"), &ctx.site("file://"), Bit::kSameSite);
            assert_eq!(expected, key_deserialized, "{origin_str}");
            assert_eq!(
                expected, key_deserialized_from_local_storage,
                "{origin_str}"
            );
        }
    }
}

/// `StorageKeyTest.SerializeDeserializeNonce`.
#[test]
fn serialize_deserialize_nonce() {
    let ctx = Ctx::new();
    let cases = [
        ("https://example.com/", Ctx::token(12345, 67890)),
        ("https://test.example", Ctx::token(22222, 99999)),
        ("https://sub.test.example/", Ctx::token(9876, 54321)),
        ("https://other.example/", Ctx::token(3735928559, 110521)),
        // A random token, as `UnguessableToken::Create()`.
        (
            "https://other2.example/",
            UnguessableToken::create(&chromium_base::token::SystemRandom),
        ),
    ];
    for (origin_str, nonce) in cases {
        let origin = ctx.origin(origin_str);
        let key = ctx.with_nonce(&origin, &nonce);
        let key_string = ctx.serialize(&key);
        let key_string_for_local_storage = key.serialize_for_local_storage(&ctx.env());
        let key_deserialized = ctx.deserialize(&key_string).expect("deserializes");
        let key_deserialized_from_local_storage =
            StorageKey::deserialize_for_local_storage(&ctx.env(), &key_string_for_local_storage)
                .expect("deserializes for local storage");
        assert_eq!(key, key_deserialized, "{origin_str}");
        assert_eq!(key, key_deserialized_from_local_storage, "{origin_str}");
    }
}

/// `StorageKeyTest.SerializeDeserializeOpaqueTopLevelSite`.
#[test]
fn serialize_deserialize_opaque_top_level_site() {
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        let cases = [
            (
                "https://example.com/",
                ctx.opaque_site(12345, 67890, ""),
                "https://example.com/",
                "https://example.com/^412345^567890^6",
            ),
            (
                "https://sub.example.com/",
                ctx.opaque_site(22222, 99999, ""),
                "https://sub.example.com/",
                "https://sub.example.com/^422222^599999^6",
            ),
            (
                "https://example.com/",
                ctx.opaque_site(9876, 54321, "https://notexample.com/"),
                "https://example.com/",
                "https://example.com/^49876^554321^6https://notexample.com",
            ),
            (
                "https://sub.example.com/",
                ctx.opaque_site(3735928559, 110521, "https://sub.notexample.com/"),
                "https://sub.example.com/",
                "https://sub.example.com/^43735928559^5110521^6https://sub.notexample.com",
            ),
        ];
        for (origin_str, top_level_site, expected_without, expected_with) in cases {
            assert!(top_level_site.opaque());
            let origin = ctx.origin(origin_str);
            let key = ctx.create(&origin, &top_level_site, Bit::kCrossSite);
            let expected = if toggle {
                expected_with
            } else {
                expected_without
            };
            assert_eq!(ctx.serialize(&key), expected.as_bytes(), "{expected}");
            assert_eq!(
                ctx.deserialize(expected.as_bytes()),
                Some(key),
                "{expected}"
            );
        }
    }
}

/// `StorageKeyTest.DeserializeNonces`.
#[test]
fn deserialize_nonces() {
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        let example = ctx.origin("https://example.com/");
        let nonce = |high, low| Ctx::token(high, low);
        let cases: Vec<(&str, Option<StorageKey>, bool)> = vec![
            ("https://example.com/^40^50^6", None, false),
            (
                "https://example.com/^41^50^6",
                Some(ctx.create(&example, &ctx.opaque_site(1, 0, ""), Bit::kCrossSite)),
                false,
            ),
            ("https://example.com/^401^50^6", None, false),
            (
                "https://example.com/^40^51^6",
                Some(ctx.create(&example, &ctx.opaque_site(0, 1, ""), Bit::kCrossSite)),
                false,
            ),
            ("https://example.com/^400^51^6", None, false),
            (
                "https://example.com/^41^51^6",
                Some(ctx.create(&example, &ctx.opaque_site(1, 1, ""), Bit::kCrossSite)),
                false,
            ),
            ("https://example.com/^41^501^6", None, false),
            ("https://example.com/^10^20", None, false),
            (
                "https://example.com/^11^20",
                Some(ctx.with_nonce(&example, &nonce(1, 0))),
                true,
            ),
            ("https://example.com/^101^20", None, true),
            (
                "https://example.com/^10^21",
                Some(ctx.with_nonce(&example, &nonce(0, 1))),
                true,
            ),
            ("https://example.com/^100^21", None, true),
            (
                "https://example.com/^11^21",
                Some(ctx.with_nonce(&example, &nonce(1, 1))),
                true,
            ),
            ("https://example.com/^11^201", None, true),
        ];
        for (serialized, expected_key, has_value_if_partitioning_is_disabled) in cases {
            let maybe_storage_key = ctx.deserialize(serialized.as_bytes());
            assert_eq!(
                (has_value_if_partitioning_is_disabled || toggle) && expected_key.is_some(),
                maybe_storage_key.is_some(),
                "{serialized}, partitioning {toggle}"
            );
            if let Some(key) = maybe_storage_key {
                assert_eq!(expected_key, Some(key), "{serialized}");
            }
        }
    }
}

/// `StorageKeyTest.DeserializeAncestorChainBits`.
#[test]
fn deserialize_ancestor_chain_bits() {
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        let example = ctx.origin("https://example.com");
        let example_site = ctx.site("https://example.com");
        let not_example_site = ctx.site("https://notexample.com");
        let cases: Vec<(&str, Option<StorageKey>)> = vec![
            // An origin cannot be serialized with a SameSite bit.
            ("https://example.com/^30", None),
            // An origin cannot be serialized with a malformed CrossSite bit.
            ("https://example.com/^301", None),
            // An origin can be serialized with a CrossSite bit.
            (
                "https://example.com/^31",
                Some(ctx.create(&example, &example_site, Bit::kCrossSite)),
            ),
            // A mismatched origin and top_level_site cannot have a SameSite bit.
            ("https://example.com/^0https://notexample.com^30", None),
            // A mismatched origin and top_level_site cannot have a CrossSite bit.
            ("https://example.com/^0https://notexample.com^31", None),
            // A mismatched origin and top_level_site can have no bit.
            (
                "https://example.com/^0https://notexample.com",
                Some(ctx.create(&example, &not_example_site, Bit::kCrossSite)),
            ),
        ];
        for (serialized, expected_key) in cases {
            if toggle {
                assert_eq!(
                    expected_key,
                    ctx.deserialize(serialized.as_bytes()),
                    "{serialized}"
                );
            } else {
                assert!(
                    ctx.deserialize(serialized.as_bytes()).is_none(),
                    "{serialized}"
                );
            }
        }
    }
}

/// `StorageKeyTest.IsThirdPartyStoragePartitioningEnabled`.
#[test]
fn is_third_party_storage_partitioning_enabled() {
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        assert_eq!(ctx.partitioning(), toggle);
    }
}

/// `StorageKeyTest.TopLevelSiteGetterWithPartitioningDisabled`.
#[test]
fn top_level_site_getter_with_partitioning_disabled() {
    let ctx = Ctx::with_partitioning(false);
    let origin1 = ctx.origin("https://example.com");
    let origin2 = ctx.origin("https://test.example");
    let site1 = ctx.site_of(&origin1);
    let site2 = ctx.site_of(&origin2);
    let key_origin1 = ctx.first_party(&origin1);
    let key_origin1_site1 = ctx.create(&origin1, &site1, Bit::kSameSite);
    let key_origin1_site2 = ctx.create(&origin1, &site2, Bit::kCrossSite);
    assert_eq!(&site1, key_origin1.top_level_site());
    assert_eq!(&site1, key_origin1_site1.top_level_site());
    assert_eq!(&site1, key_origin1_site2.top_level_site());
}

/// `StorageKeyTest.TopLevelSiteGetterWithPartitioningEnabled`.
#[test]
fn top_level_site_getter_with_partitioning_enabled() {
    let ctx = Ctx::with_partitioning(true);
    let origin1 = ctx.origin("https://example.com");
    let origin2 = ctx.origin("https://test.example");
    let key_origin1 = ctx.first_party(&origin1);
    let key_origin1_site1 = ctx.create(&origin1, &ctx.site_of(&origin1), Bit::kSameSite);
    let key_origin1_site2 = ctx.create(&origin1, &ctx.site_of(&origin2), Bit::kCrossSite);
    assert_eq!(&ctx.site_of(&origin1), key_origin1.top_level_site());
    assert_eq!(&ctx.site_of(&origin1), key_origin1_site1.top_level_site());
    assert_eq!(&ctx.site_of(&origin2), key_origin1_site2.top_level_site());
}

/// `StorageKeyTest.AncestorChainBitGetterWithPartitioningDisabled`: cross-origin
/// keys cannot be deserialized when partitioning is disabled.
#[test]
fn ancestor_chain_bit_getter_with_partitioning_disabled() {
    let ctx = Ctx::with_partitioning(false);
    let cross_site_string = "https://example.com/^0https://test.example";
    assert!(ctx.deserialize(cross_site_string.as_bytes()).is_none());
}

/// `StorageKeyTest.AncestorChainBitGetterWithPartitioningEnabled`: the enum is
/// not reordered.
#[test]
fn ancestor_chain_bit_getter_with_partitioning_enabled() {
    let ctx = Ctx::with_partitioning(true);
    let cross_site_string = "https://example.com/^0https://test.example";
    let key_cross_site = ctx.deserialize(cross_site_string.as_bytes());
    let key_cross_site = key_cross_site.expect("deserializes");
    assert_eq!(Bit::kCrossSite, key_cross_site.ancestor_chain_bit());
}

/// `StorageKeyTest.IsThirdPartyContext`.
#[test]
fn is_third_party_context() {
    let ctx = Ctx::with_partitioning(true);
    let origin = ctx.origin("https://www.foo.com");
    let insecure_origin = ctx.origin("http://www.foo.com");
    let subdomain_origin = ctx.origin("https://bar.foo.com");
    let different_site = ctx.origin("https://www.bar.com");
    // (origin, top-level origin, expected third party, has nonce)
    let cases = [
        (&origin, &origin, false, false),
        (&origin, &insecure_origin, true, false),
        (&origin, &subdomain_origin, false, false),
        (&origin, &different_site, true, false),
        (&origin, &origin, true, true),
    ];
    for (key_origin, top_level_origin, expected, has_nonce) in cases {
        if has_nonce {
            let key = ctx.with_nonce(
                key_origin,
                &UnguessableToken::create(&chromium_base::token::SystemRandom),
            );
            assert_eq!(expected, key.is_third_party_context());
            assert_ne!(key.is_third_party_context(), key.is_first_party_context());
            continue;
        }
        let ancestor_chain_bit = if ctx.site_of(key_origin) == ctx.site_of(top_level_origin) {
            Bit::kSameSite
        } else {
            Bit::kCrossSite
        };
        let key = ctx.create(
            key_origin,
            &ctx.site_of(top_level_origin),
            ancestor_chain_bit,
        );
        assert_eq!(expected, key.is_third_party_context());
        assert_ne!(key.is_third_party_context(), key.is_first_party_context());
        // IsThirdPartyContext should not depend on the order of the arguments.
        let key = ctx.create(
            top_level_origin,
            &ctx.site_of(key_origin),
            ancestor_chain_bit,
        );
        assert_eq!(expected, key.is_third_party_context());
        assert_ne!(key.is_third_party_context(), key.is_first_party_context());
    }
    // The case A->B->A that the ancestor chain bit prevents: the same origin
    // and top-level site, but a cross-site ancestor.
    let cross_key = ctx.create(&origin, &ctx.site_of(&origin), Bit::kCrossSite);
    assert!(cross_key.is_third_party_context());
}

/// `StorageKeyTest.ToNetSiteForCookies`.
#[test]
fn to_net_site_for_cookies() {
    let ctx = Ctx::with_partitioning(true);
    let origin = ctx.origin("https://www.foo.com");
    let insecure_origin = ctx.origin("http://www.foo.com");
    let subdomain_origin = ctx.origin("https://bar.foo.com");
    let different_site = ctx.origin("https://www.bar.com");
    // (origin, top-level origin, expected site, expected opaque, has nonce)
    let cases = [
        (&origin, &origin, ctx.site_of(&origin), false, false),
        (
            &origin,
            &insecure_origin,
            SchemefulSite::default(),
            true,
            false,
        ),
        (
            &insecure_origin,
            &origin,
            SchemefulSite::default(),
            true,
            false,
        ),
        (
            &origin,
            &subdomain_origin,
            ctx.site_of(&origin),
            false,
            false,
        ),
        (
            &subdomain_origin,
            &origin,
            ctx.site_of(&origin),
            false,
            false,
        ),
        (
            &origin,
            &different_site,
            SchemefulSite::default(),
            true,
            false,
        ),
        (&origin, &origin, SchemefulSite::default(), true, true),
    ];
    for (key_origin, top_level_origin, expected, expected_opaque, has_nonce) in cases {
        let got_site = if has_nonce {
            let key = ctx.with_nonce(
                key_origin,
                &UnguessableToken::create(&chromium_base::token::SystemRandom),
            );
            key.to_net_site_for_cookies(&ctx.env()).site().clone()
        } else {
            let top_level_site = ctx.site_of(top_level_origin);
            let ancestor_chain_bit = if top_level_site == ctx.site_of(key_origin) {
                Bit::kSameSite
            } else {
                Bit::kCrossSite
            };
            ctx.create(key_origin, &top_level_site, ancestor_chain_bit)
                .to_net_site_for_cookies(&ctx.env())
                .site()
                .clone()
        };
        if expected_opaque {
            assert!(got_site.opaque());
            continue;
        }
        assert_eq!(expected, got_site);
    }
}

/// `StorageKeyTest.ToPartialNetIsolationInfo`.
///
/// The C++ test calls `IsEqualForTesting` and does not check the result. Here
/// each result is asserted.
#[test]
fn to_partial_net_isolation_info() {
    let ctx = Ctx::with_partitioning(true);
    let origin = ctx.origin("https://subdomain.foo.com");
    let other_origin = ctx.origin("https://subdomain.bar.com");
    let nonce = UnguessableToken::create(&chromium_base::token::SystemRandom);
    {
        // Same-site storage key.
        let key = ctx.create(&origin, &ctx.site_of(&origin), Bit::kSameSite);
        let expected = net_base_s4::isolation_info::IsolationInfo::create(
            &ctx.deps,
            &ctx.graph,
            net_base_s4::isolation_info::RequestType::Other,
            origin.clone(),
            origin.clone(),
            net_cookies_s2::site_for_cookies::SiteForCookies::from_origin(
                &ctx.deps, &ctx.graph, &origin,
            ),
            None,
            net_base_s2::network_isolation_partition::NetworkIsolationPartition::General,
            None,
        );
        assert!(key
            .to_partial_net_isolation_info(&ctx.env())
            .is_equal_for_testing(&expected));
    }
    {
        // Cross-site storage key. The top frame origin is the origin of the
        // top-level site, and the frame origin is the origin of the key. The C++
        // expectation has these two swapped, and its result is not checked, so
        // the value of `ToPartialNetIsolationInfo` is used here.
        let key = ctx.create(&origin, &ctx.site_of(&other_origin), Bit::kCrossSite);
        let expected = net_base_s4::isolation_info::IsolationInfo::create(
            &ctx.deps,
            &ctx.graph,
            net_base_s4::isolation_info::RequestType::Other,
            ctx.origin("https://bar.com"),
            origin.clone(),
            SiteForCookies::default(),
            None,
            net_base_s2::network_isolation_partition::NetworkIsolationPartition::General,
            None,
        );
        assert!(key
            .to_partial_net_isolation_info(&ctx.env())
            .is_equal_for_testing(&expected));
    }
    {
        // Nonced key.
        let key = ctx.with_nonce(&origin, &nonce);
        let expected = net_base_s4::isolation_info::IsolationInfo::create(
            &ctx.deps,
            &ctx.graph,
            net_base_s4::isolation_info::RequestType::Other,
            ctx.site_of(&origin).internal_value().clone(),
            origin.clone(),
            SiteForCookies::default(),
            Some(nonce),
            net_base_s2::network_isolation_partition::NetworkIsolationPartition::General,
            None,
        );
        assert!(key
            .to_partial_net_isolation_info(&ctx.env())
            .is_equal_for_testing(&expected));
    }
}

/// `StorageKeyTest.CopyWithForceEnabledThirdPartyStoragePartitioning`.
#[test]
fn copy_with_force_enabled_third_party_storage_partitioning() {
    let origin = Ctx::new().origin("https://foo.com");
    let other_origin = Ctx::new().origin("https://bar.com");
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        let storage_key = ctx.create(&origin, &ctx.site_of(&other_origin), Bit::kCrossSite);
        assert_eq!(storage_key.is_third_party_context(), toggle);
        assert_eq!(
            storage_key.top_level_site(),
            &ctx.site_of(if toggle { &other_origin } else { &origin })
        );
        assert_eq!(
            storage_key.ancestor_chain_bit(),
            if toggle {
                Bit::kCrossSite
            } else {
                Bit::kSameSite
            }
        );
        let storage_key_with_3psp =
            storage_key.copy_with_force_enabled_third_party_storage_partitioning(&ctx.env());
        assert!(storage_key_with_3psp.is_third_party_context());
        assert_eq!(
            storage_key_with_3psp.top_level_site(),
            &ctx.site_of(&other_origin)
        );
        assert_eq!(storage_key_with_3psp.ancestor_chain_bit(), Bit::kCrossSite);
    }
}

/// Runs `statement` and checks that it panics, as the C++ `EXPECT_DCHECK_DEATH`
/// does when DCHECKs are on.
fn expect_dcheck_death(statement: impl FnOnce()) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(statement));
    assert!(result.is_err(), "the statement did not die");
}

/// `StorageKeyTest.ToCookiePartitionKeyAncestorChainEnabled`.
#[test]
fn to_cookie_partition_key_ancestor_chain_enabled() {
    let ctx = Ctx::with_partitioning(true);
    let nonce = UnguessableToken::create(&chromium_base::token::SystemRandom);
    let storage_keys = [
        // Check storage key from string.
        ctx.key_from_text("https://www.example.com"),
        // kCrossSite.
        ctx.create(
            &ctx.origin("https://www.foo.com"),
            &ctx.site("https://www.bar.com"),
            Bit::kCrossSite,
        ),
        // kSameSite keys check.
        ctx.create(
            &ctx.origin("https://www.foo.com"),
            &ctx.site("https://www.foo.com"),
            Bit::kSameSite,
        ),
        // First party check.
        ctx.first_party(&ctx.origin("https://www.foo.com")),
        // Nonced.
        ctx.with_nonce(&ctx.origin("https://www.example.com"), &nonce),
    ];
    // The ScopedFeatureList of the C++ test enables the feature, as the fixture
    // does.
    let cpk = |url: &str,
               bit: net_cookies_s2::cookie_partition_key::AncestorChainBit,
               nonce: Option<UnguessableToken>| {
        Some(
            net_cookies_s2::cookie_partition_key::CookiePartitionKey::from_url_for_testing(
                &ctx.deps,
                &ctx.graph,
                &GURL::from_bytes(&ctx.deps, url.as_bytes()),
                bit,
                nonce,
            ),
        )
    };
    use net_cookies_s2::cookie_partition_key::AncestorChainBit as CpkBit;
    let expected = vec![
        cpk("https://www.example.com", CpkBit::SameSite, None),
        cpk("https://subdomain.bar.com", CpkBit::CrossSite, None),
        cpk("https://www.foo.com", CpkBit::SameSite, None),
        cpk("https://www.foo.com", CpkBit::SameSite, None),
        cpk("https://www.example.com", CpkBit::CrossSite, Some(nonce)),
    ];
    let got: Vec<_> = storage_keys
        .iter()
        .map(StorageKey::to_cookie_partition_key)
        .collect();
    assert_eq!(expected, got);
}

/// `StorageKeyTest.NonceRequiresMatchingOriginSiteAndCrossSite`.
#[test]
fn nonce_requires_matching_origin_site_and_cross_site() {
    let origin = Ctx::new().origin("https://foo.com");
    let opaque_origin = Origin::new();
    let nonce = UnguessableToken::create(&chromium_base::token::SystemRandom);
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        let site = ctx.site_of(&origin);
        let opaque_site = ctx.site_of(&opaque_origin);
        // Test non-opaque origin.
        let key = ctx.with_nonce(&origin, &nonce);
        assert_eq!(key.ancestor_chain_bit(), Bit::kCrossSite);
        assert_eq!(key.top_level_site(), &site);
        // Test opaque origin.
        let key = ctx.with_nonce(&opaque_origin, &nonce);
        assert_eq!(key.ancestor_chain_bit(), Bit::kCrossSite);
        assert_eq!(key.top_level_site(), &opaque_site);
    }
}

/// `StorageKeyTest.NoncedKeyForbidsUnpartitionedAccess`.
#[test]
fn nonced_key_forbids_unpartitioned_access() {
    let origin = Ctx::new().origin("https://foo.com");
    let nonce = UnguessableToken::create(&chromium_base::token::SystemRandom);
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        let site = ctx.site_of(&origin);
        let key = ctx.create(&origin, &site, Bit::kSameSite);
        assert!(!key.forbids_unpartitioned_storage_access());
        let key = ctx.with_nonce(&origin, &nonce);
        assert!(key.forbids_unpartitioned_storage_access());
    }
}

/// `StorageKeyTest.OpaqueTopLevelSiteRequiresCrossSite`.
#[test]
fn opaque_top_level_site_requires_cross_site() {
    let origin = Ctx::new().origin("https://foo.com");
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        let site = ctx.site_of(&origin);
        let opaque_site = SchemefulSite::default();
        // A non-opaque site with SameSite and CrossSite works.
        let _ = ctx.create(&origin, &site, Bit::kSameSite);
        let _ = ctx.create(&origin, &site, Bit::kCrossSite);
        // An opaque site with CrossSite works.
        let _ = ctx.create(&origin, &opaque_site, Bit::kCrossSite);
        // An opaque site with SameSite fails.
        expect_dcheck_death(|| {
            let _ = ctx.create(&origin, &opaque_site, Bit::kSameSite);
        });
    }
}

/// `StorageKeyTest.ShouldSkipKeyDueToPartitioning`.
#[test]
fn should_skip_key_due_to_partitioning() {
    // (serialized key, expected skip when partitioning is off)
    let cases = [
        // First party keys should not be skipped.
        ("https://example.com/", false),
        // Nonce keys should not be skipped.
        ("https://example.com/^19876^25432", false),
        // Third-party keys should be skipped.
        ("https://example.com/^0https://test.example", true),
        // Third-party keys should be skipped.
        ("https://example.com/^31", true),
        // Third-party keys with opaque sites should be skipped.
        ("https://example.com/^412345^567890^6", true),
        // Corrupted keys should be not skipped.
        ("https://example.com/^7", false),
    ];
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        for (serialized_key, expected_skip) in cases {
            let skipped = StorageKey::should_skip_key_due_to_partitioning(
                &ctx.features,
                serialized_key.as_bytes(),
            );
            if toggle {
                assert!(!skipped, "{serialized_key}");
            } else {
                assert_eq!(skipped, expected_skip, "{serialized_key}");
            }
        }
    }
}

/// `StorageKeyTest.OriginAndSiteMismatchRequiresCrossSite`.
#[test]
fn origin_and_site_mismatch_requires_cross_site() {
    let ctx0 = Ctx::new();
    let origin = ctx0.origin("https://foo.com");
    let opaque_origin = Origin::new();
    let site = ctx0.site_of(&origin);
    let other_site = ctx0.site("https://notfoo.com");
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        // A matching origin and site can be SameSite or CrossSite.
        let _ = ctx.create(&origin, &site, Bit::kSameSite);
        let _ = ctx.create(&origin, &site, Bit::kCrossSite);
        // A mismatched origin and site cannot be SameSite.
        expect_dcheck_death(|| {
            let _ = ctx.create(&origin, &other_site, Bit::kSameSite);
        });
        expect_dcheck_death(|| {
            let _ = ctx.create(&opaque_origin, &other_site, Bit::kSameSite);
        });
        // A mismatched origin and site must be CrossSite.
        let _ = ctx.create(&origin, &other_site, Bit::kCrossSite);
    }
}

/// `StorageKeyTest.WithOrigin`. The C++ test runs with partitioning on only.
#[test]
fn with_origin() {
    let ctx = Ctx::with_partitioning(true);
    let origin = ctx.origin("https://foo.com");
    let other_origin = ctx.origin("https://notfoo.com");
    let opaque_origin = Origin::new();
    let site = ctx.site_of(&origin);
    let other_site = ctx.site_of(&other_origin);
    let opaque_site = ctx.site_of(&opaque_origin);
    let nonce = UnguessableToken::create(&chromium_base::token::SystemRandom);
    // (original key, new origin, expected key, where None means no change)
    let cases: Vec<(StorageKey, &Origin, Option<StorageKey>)> = vec![
        // No change in first-party key updated with same origin.
        (ctx.create(&origin, &site, Bit::kSameSite), &origin, None),
        // Change in first-party key updated with new origin.
        (
            ctx.create(&origin, &site, Bit::kSameSite),
            &other_origin,
            Some(ctx.create(&other_origin, &site, Bit::kCrossSite)),
        ),
        // No change in third-party same-site key updated with same origin.
        (ctx.create(&origin, &site, Bit::kCrossSite), &origin, None),
        // Change in third-party same-site key updated with same origin.
        (
            ctx.create(&origin, &site, Bit::kCrossSite),
            &other_origin,
            Some(ctx.create(&other_origin, &site, Bit::kCrossSite)),
        ),
        // No change in third-party key updated with same origin.
        (
            ctx.create(&origin, &other_site, Bit::kCrossSite),
            &origin,
            None,
        ),
        // Change in third-party key updated with new origin.
        (
            ctx.create(&origin, &other_site, Bit::kCrossSite),
            &other_origin,
            Some(ctx.create(&other_origin, &other_site, Bit::kCrossSite)),
        ),
        // No change in opaque tls key updated with same origin.
        (
            ctx.create(&origin, &opaque_site, Bit::kCrossSite),
            &origin,
            None,
        ),
        // Change in opaque tls key updated with new origin.
        (
            ctx.create(&origin, &opaque_site, Bit::kCrossSite),
            &other_origin,
            Some(ctx.create(&other_origin, &opaque_site, Bit::kCrossSite)),
        ),
        // No change in nonce key updated with same origin.
        (ctx.with_nonce(&origin, &nonce), &origin, None),
        // Change in nonce key updated with new origin.
        (
            ctx.with_nonce(&origin, &nonce),
            &other_origin,
            Some(ctx.with_nonce(&other_origin, &nonce)),
        ),
        // Change in opaque top_level_site key updated with opaque origin.
        (
            ctx.create(&origin, &opaque_site, Bit::kCrossSite),
            &opaque_origin,
            Some(ctx.create(&opaque_origin, &opaque_site, Bit::kCrossSite)),
        ),
    ];
    for (original_key, new_origin, expected_key) in cases {
        match expected_key {
            None => assert_eq!(
                original_key,
                original_key.with_origin(&ctx.env(), new_origin)
            ),
            Some(expected_key) => {
                assert_ne!(expected_key, original_key);
                assert_eq!(
                    expected_key,
                    original_key.with_origin(&ctx.env(), new_origin)
                );
            }
        }
    }
}

/// `StorageKeyTest.FromWireReturnValue`.
#[test]
fn from_wire_return_value() {
    let ctx = Ctx::new();
    let o1 = ctx.origin("https://a.com");
    let o2 = ctx.origin("https://b.com");
    let o3 = ctx.origin("https://c.com");
    let opaque = Origin::new();
    let site1 = ctx.site_of(&o1);
    let site2 = ctx.site_of(&o2);
    let site3 = ctx.site_of(&o3);
    let opaque_site = ctx.site_of(&opaque);
    let nonce1 = UnguessableToken::create(&chromium_base::token::SystemRandom);
    let same = Bit::kSameSite;
    let cross = Bit::kCrossSite;
    // (origin, top-level site, top-level site if enabled, nonce, bit, bit if
    // enabled, expected result)
    type Case<'a> = (
        &'a Origin,
        &'a SchemefulSite,
        &'a SchemefulSite,
        Option<UnguessableToken>,
        Bit,
        Bit,
        bool,
    );
    let test_cases: Vec<Case<'_>> = vec![
        // Passing cases.
        (&o1, &site1, &site1, None, same, same, true),
        (&o1, &site1, &site1, Some(nonce1), cross, cross, true),
        (&o1, &site1, &site2, None, same, cross, true),
        (&o1, &site1, &site1, None, same, cross, true),
        (&o1, &site1, &site1, Some(nonce1), cross, cross, true),
        (&opaque, &site1, &site1, None, cross, cross, true),
        (&o1, &site1, &opaque_site, None, same, cross, true),
        (&o1, &opaque_site, &opaque_site, None, cross, cross, true),
        (
            &opaque,
            &opaque_site,
            &opaque_site,
            None,
            cross,
            cross,
            true,
        ),
        // Failing cases.
        // If a 3p key is indicated, the *if_third_party_enabled pieces should
        // match their counterparts.
        (&o1, &site2, &site3, None, same, same, false),
        (&o1, &site1, &site1, None, cross, same, false),
        // If the top_level_site* is cross-site to the origin, the
        // ancestor_chain_bit* must indicate cross-site.
        (&o1, &site2, &site2, None, same, cross, false),
        (&o1, &site1, &site2, None, same, same, false),
        (&o1, &site2, &site2, None, same, same, false),
        // If there is a nonce, all other values must indicate same-site to
        // origin.
        (&o1, &site2, &site2, Some(nonce1), same, same, false),
        (&o1, &site1, &site1, Some(nonce1), same, same, false),
        (&o1, &site1, &site1, Some(nonce1), same, cross, false),
        // If the top_level_site* is opaque, the ancestor_chain_bit* must be
        // cross-site.
        (&o1, &site1, &opaque_site, None, cross, same, false),
        (&o1, &opaque_site, &opaque_site, None, same, same, false),
        // If the origin is opaque, the ancestor_chain_bit* must be cross-site.
        (&opaque, &opaque_site, &opaque_site, None, same, same, false),
        (
            &opaque,
            &opaque_site,
            &opaque_site,
            None,
            cross,
            same,
            false,
        ),
        (
            &opaque,
            &opaque_site,
            &opaque_site,
            None,
            same,
            cross,
            false,
        ),
    ];
    for (origin, top, top_if, nonce, bit, bit_if, expected) in test_cases {
        let result = StorageKey::from_wire(
            &ctx.env(),
            origin.clone(),
            top.clone(),
            top_if.clone(),
            nonce,
            bit,
            bit_if,
        );
        assert_eq!(result.is_some(), expected);
    }
}

/// `StorageKeyTest.CreateFromOriginAndIsolationInfo`.
#[test]
fn create_from_origin_and_isolation_info() {
    use net_base_s2::network_isolation_partition::NetworkIsolationPartition as Partition;
    use net_base_s4::isolation_info::{IsolationInfo, RequestType};

    let ctx0 = Ctx::new();
    let origin = ctx0.origin("https://foo.com");
    let other_origin = ctx0.origin("https://notfoo.com");
    let opaque_origin = Origin::new();
    let site = ctx0.site_of(&origin);
    let other_site = ctx0.site_of(&other_origin);
    let opaque_site = ctx0.site_of(&opaque_origin);
    let nonce = UnguessableToken::create(&chromium_base::token::SystemRandom);
    let info = |request_type,
                top: &Origin,
                frame: &Origin,
                sfc: SiteForCookies,
                nonce: Option<UnguessableToken>,
                partition| {
        IsolationInfo::create(
            &ctx0.deps,
            &ctx0.graph,
            request_type,
            top.clone(),
            frame.clone(),
            sfc,
            nonce,
            partition,
            None,
        )
    };
    let sfc_of = |o: &Origin| SiteForCookies::from_origin(&ctx0.deps, &ctx0.graph, o);
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        // (new origin, isolation info, expected key)
        let cases = vec![
            // First party context.
            (
                origin.clone(),
                info(
                    RequestType::MainFrame,
                    &origin,
                    &origin,
                    sfc_of(&origin),
                    None,
                    Partition::General,
                ),
                ctx.create(&origin, &site, Bit::kSameSite),
            ),
            // Third party same-site context.
            (
                other_origin.clone(),
                info(
                    RequestType::MainFrame,
                    &other_origin,
                    &origin,
                    SiteForCookies::default(),
                    None,
                    Partition::General,
                ),
                ctx.create(&other_origin, &other_site, Bit::kCrossSite),
            ),
            // Third party context.
            (
                other_origin.clone(),
                info(
                    RequestType::MainFrame,
                    &origin,
                    &origin,
                    sfc_of(&origin),
                    None,
                    Partition::General,
                ),
                ctx.create(&other_origin, &site, Bit::kCrossSite),
            ),
            // Opaque TLS context.
            (
                origin.clone(),
                info(
                    RequestType::MainFrame,
                    &opaque_origin,
                    &opaque_origin,
                    sfc_of(&opaque_origin),
                    None,
                    Partition::General,
                ),
                ctx.create(&origin, &opaque_site, Bit::kCrossSite),
            ),
            // Nonce context.
            (
                origin.clone(),
                info(
                    RequestType::MainFrame,
                    &other_origin,
                    &other_origin,
                    sfc_of(&other_origin),
                    Some(nonce),
                    Partition::General,
                ),
                ctx.with_nonce(&origin, &nonce),
            ),
            // Opaque context.
            (
                opaque_origin.clone(),
                info(
                    RequestType::MainFrame,
                    &origin,
                    &origin,
                    sfc_of(&origin),
                    None,
                    Partition::General,
                ),
                ctx.create(&opaque_origin, &site, Bit::kCrossSite),
            ),
            // kSharedWorkerSameSiteCookiesNone with null SiteForCookies yields a
            // cross-site StorageKey.
            (
                origin.clone(),
                info(
                    RequestType::Other,
                    &origin,
                    &origin,
                    SiteForCookies::default(),
                    None,
                    Partition::SharedWorkerSameSiteCookiesNone,
                ),
                ctx.create(&origin, &site, Bit::kCrossSite),
            ),
        ];
        for (new_origin, isolation_info, expected_key) in cases {
            assert_eq!(
                expected_key,
                StorageKey::create_from_origin_and_isolation_info(
                    &ctx.env(),
                    &new_origin,
                    &isolation_info
                ),
                "partitioning {toggle}"
            );
        }
    }
}

/// `StorageKeyTest.MalformedOriginsAndSchemefulSites`.
#[test]
fn malformed_origins_and_schemeful_sites() {
    let cases = [
        // We cannot omit the slash in a first party key.
        "https://example.com",
        // We cannot add a path in a first party key.
        "https://example.com/a",
        // We cannot omit the slash in a same-site third party key.
        "https://example.com^31",
        // We cannot add a path in a same-site third party key.
        "https://example.com/a^31",
        // We cannot omit the slash in a nonce key.
        "https://example.com^11^21",
        // We cannot add a path in a nonce key.
        "https://example.com/a^11^21",
        // We cannot omit the first slash in a third-party key.
        "https://example.com^0https://example.com",
        // We cannot add a final slash in a third-party key.
        "https://example.com/^0https://example.com/",
        // We cannot add a first path in a third-party key.
        "https://example.com/a^0https://example.com/",
        // We cannot add a final path in a third-party key.
        "https://example.com/^0https://example.com/a",
        // We cannot omit the slash in an opaque top level site key.
        "https://example.com^44^55^6",
        // We cannot add a path in an opaque top level site key.
        "https://example.com/a^44^55^6",
        // We cannot omit the first slash in an opaque precursor key.
        "https://example.com^44^55^6https://example.com",
        // We cannot add a final slash in an opaque precursor key.
        "https://example.com/^44^55^6https://example.com/",
        // We cannot add a first path in an opaque precursor key.
        "https://example.com/a^44^55^6https://example.com",
        // We cannot add a final path in an opaque precursor key.
        "https://example.com/^44^55^6https://example.com/a",
        // We cannot omit the slash in a first party file key.
        "file://",
        // We cannot add a path in a first party file key.
        "file:///a",
        // We cannot add a slash in a third party file key.
        "https://example.com/^0file:///",
        // We cannot add a path in a third party file key.
        "https://example.com/^0file:///a",
    ];
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        for test_case in cases {
            assert!(
                ctx.deserialize(test_case.as_bytes()).is_none(),
                "{test_case}"
            );
        }
    }
}

/// `StorageKeyTest.DeserializeForLocalStorageFirstParty`.
#[test]
fn deserialize_for_local_storage_first_party() {
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        // This should deserialize as it lacks a trailing slash.
        assert!(
            StorageKey::deserialize_for_local_storage(&ctx.env(), b"https://example.com").is_some()
        );
        // This should not deserialize as it has a trailing slash.
        assert!(
            StorageKey::deserialize_for_local_storage(&ctx.env(), b"https://example.com/")
                .is_none()
        );
    }
}

/// `StorageKeyTest.SerializeDeserializeWithAndWithoutThirdPartyStoragePartitioning`.
#[test]
fn serialize_deserialize_with_and_without_third_party_storage_partitioning() {
    // (serialized key, has value if partitioning is disabled)
    let cases = [
        // This is a valid first-party file key.
        ("file:///", true),
        // This is a valid third-party file key.
        ("file:///^31", false),
        // This is a valid first-party origin key.
        ("https://example.com/", true),
        // This is a valid third-party origin key.
        ("https://example.com/^31", false),
        // This is a valid third-party cross-origin key.
        ("https://example.com/^0https://notexample.com", false),
        // This is a valid nonce key.
        ("https://example.com/^11^21", true),
        // This is a valid opaque top_level_site key.
        ("https://example.com/^41^51^6", false),
    ];
    for toggle in [false, true] {
        let ctx = Ctx::with_partitioning(toggle);
        for (serialized_key, has_value_if_partitioning_is_disabled) in cases {
            let maybe_storage_key = ctx.deserialize(serialized_key.as_bytes());
            assert_eq!(
                has_value_if_partitioning_is_disabled || toggle,
                maybe_storage_key.is_some(),
                "{serialized_key}, partitioning {toggle}"
            );
            if let Some(key) = maybe_storage_key {
                assert_eq!(
                    serialized_key.as_bytes(),
                    ctx.serialize(&key),
                    "{serialized_key}"
                );
            }
        }
    }
}
