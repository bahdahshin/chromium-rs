// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/storage_key/storage_key_proto_converter.h`
//! and `.cc`: the conversion of a fuzzer's `storage_key_proto::StorageKey` to a
//! `blink::StorageKey`.
//!
//! The message is defined in `storage_key.proto`, which is in the source tree
//! but not in `chromium-proto`. The messages are in [`proto`], with the fields
//! of the `.proto` file. A proto2 `optional` field that is not set is `None`,
//! and the getter of C++ returns its default value for it.
//!
//! The C++ `base::UnguessableToken::Create()` is [`UnguessableToken::create`]
//! with the random source of the caller.

use chromium_base::token::{Random, UnguessableToken};
use chromium_mojom::third_party::blink::public::mojom::storage_key::ancestor_chain_bit::AncestorChainBit;
use net_base_s1::schemeful_site::SchemefulSite;
use third_party_blink_s3::storage_key::{StorageKey, StorageKeyEnv};
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// The messages of `storage_key.proto`, package `storage_key_proto`.
pub mod proto {
    /// `StorageKey::Origin::Scheme`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Scheme {
        /// `HTTP = 0`.
        #[default]
        Http,
        /// `HTTPS = 1`.
        Https,
    }

    /// `StorageKey::Origin`. All three fields are required.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Origin {
        /// `scheme`.
        pub scheme: Scheme,
        /// `host`: an index into the list of hosts of the converter.
        pub host: i32,
        /// `port`.
        pub port: i32,
    }

    /// `StorageKey::TopLevelSite::UrlType`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum UrlType {
        /// `ORIGIN = 0`.
        #[default]
        Origin,
        /// `SCHEMEFUL_SITE = 1`.
        SchemefulSite,
    }

    /// `StorageKey::TopLevelSite`. Both fields are required.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct TopLevelSite {
        /// `origin`.
        pub origin: Origin,
        /// `url_type`.
        pub url_type: UrlType,
    }

    /// `StorageKey::UnguessableToken`, an enum with the one value `CREATE`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum UnguessableTokenValue {
        /// `CREATE = 0`.
        Create,
    }

    /// `StorageKey::AncestorChainBit::BitType`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum BitType {
        /// `SAME_SITE = 0`, the default.
        #[default]
        SameSite,
        /// `CROSS_SITE = 1`.
        CrossSite,
    }

    /// `StorageKey::AncestorChainBit`. Its `bit` is optional, with the default
    /// `SAME_SITE`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AncestorChainBit {
        /// `bit`: `None` is the default, which is `SAME_SITE`.
        pub bit: Option<BitType>,
    }

    /// The `oneof OneOf` of `StorageKey`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum OneOf {
        /// `top_level_site`.
        TopLevelSite(TopLevelSite),
        /// `unguessable_token`.
        UnguessableToken(UnguessableTokenValue),
    }

    /// `storage_key_proto::StorageKey`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct StorageKey {
        /// `origin`, required.
        pub origin: Origin,
        /// The set member of the `oneof`; `None` is `ONEOF_NOT_SET`.
        pub one_of: Option<OneOf>,
        /// `ancestor_chain_bit`; `None` when it is not set.
        pub ancestor_chain_bit: Option<AncestorChainBit>,
    }
}

/// `MakeOrigin`: the origin of `origin_proto`.
///
/// The host is one of four names, chosen by `host % 4`. The C++ `%` converts
/// the `int32_t` to `size_t` first, so a negative host is taken as its
/// unsigned 64-bit value.
fn make_origin(origin_proto: &proto::Origin) -> Origin {
    let scheme: &[u8] = match origin_proto.scheme {
        proto::Scheme::Http => b"http",
        proto::Scheme::Https => b"https",
    };
    let hosts: [&[u8]; 4] = [b"a.test", b"b.test", b"1.2.3.4", b"127.0.0.1"];
    let index = (origin_proto.host as i64 as u64) % hosts.len() as u64;
    let host = hosts[index as usize];
    // The C++ `uint16_t` parameter takes the low 16 bits of the `int32_t`.
    Origin::create_from_normalized_tuple(scheme.to_vec(), host.to_vec(), origin_proto.port as u16)
}

/// `MakeAncestorChainBit`: the bit of the storage key, from the bit of the
/// proto. A cross-site or opaque origin is always `kCrossSite`.
fn make_ancestor_chain_bit<D: UrlFunctions>(
    env: &StorageKeyEnv<'_, D>,
    bit_proto: proto::AncestorChainBit,
    origin: &Origin,
    top_level_site: &SchemefulSite,
) -> AncestorChainBit {
    if origin.opaque() || !top_level_site.is_same_site_with(env.deps, env.graph, origin) {
        return AncestorChainBit::kCrossSite;
    }
    match bit_proto.bit.unwrap_or_default() {
        proto::BitType::SameSite => AncestorChainBit::kSameSite,
        proto::BitType::CrossSite => AncestorChainBit::kCrossSite,
    }
}

/// `storage_key_proto::Convert`: the `blink::StorageKey` of `storage_key`.
///
/// `random` gives the token of the `unguessable_token` case, as
/// `base::UnguessableToken::Create()` does in C++.
pub fn convert<D: UrlFunctions>(
    env: &StorageKeyEnv<'_, D>,
    storage_key: &proto::StorageKey,
    random: &dyn Random,
) -> StorageKey {
    let origin = make_origin(&storage_key.origin);
    match storage_key.one_of {
        None => StorageKey::create_first_party(env, &origin),
        Some(proto::OneOf::UnguessableToken(_)) => {
            let nonce = UnguessableToken::create(random);
            StorageKey::create_with_nonce(env, &origin, &nonce)
        }
        Some(proto::OneOf::TopLevelSite(top_level_site)) => {
            let site = SchemefulSite::from_origin(
                env.deps,
                env.graph,
                &make_origin(&top_level_site.origin),
            );
            let bit = make_ancestor_chain_bit(
                env,
                storage_key.ancestor_chain_bit.unwrap_or_default(),
                &origin,
                &site,
            );
            StorageKey::create(
                env,
                &origin,
                &site,
                bit,
                StorageKey::is_third_party_storage_partitioning_enabled(env.features),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::proto::{
        self, BitType, OneOf, Scheme, TopLevelSite, UnguessableTokenValue, UrlType,
    };
    use super::*;
    use crate::test_url_deps::{no_suffixes, TestDeps};
    use chromium_base::feature::FeatureList;

    /// A random source that gives the same value every time.
    struct FixedRandom(u64);

    impl Random for FixedRandom {
        fn next_u64(&self) -> u64 {
            self.0
        }
    }

    fn env(features: &FeatureList) -> StorageKeyEnv<'_, TestDeps> {
        static DEPS: TestDeps = TestDeps;
        StorageKeyEnv {
            deps: &DEPS,
            graph: no_suffixes(),
            features,
        }
    }

    fn proto_origin(scheme: Scheme, host: i32, port: i32) -> proto::Origin {
        proto::Origin { scheme, host, port }
    }

    fn first_party_key(origin: proto::Origin) -> proto::StorageKey {
        proto::StorageKey {
            origin,
            one_of: None,
            ancestor_chain_bit: None,
        }
    }

    #[test]
    fn make_origin_picks_host_and_port() {
        let origin_a = make_origin(&proto_origin(Scheme::Https, 0, 443));
        assert_eq!(origin_a.scheme(), b"https");
        assert_eq!(origin_a.host(), b"a.test");
        assert_eq!(origin_a.port(), 443);

        let origin_b = make_origin(&proto_origin(Scheme::Http, 5, 80));
        assert_eq!(origin_b.scheme(), b"http");
        assert_eq!(origin_b.host(), b"b.test");
        assert_eq!(origin_b.port(), 80);

        // A negative host is taken as an unsigned 64-bit value: -1 is
        // `u64::MAX`, and `u64::MAX % 4` is 3.
        let origin_neg = make_origin(&proto_origin(Scheme::Https, -1, 443));
        assert_eq!(origin_neg.host(), b"127.0.0.1");

        // The port is truncated to 16 bits: 65536 + 443 is 443.
        let origin_port = make_origin(&proto_origin(Scheme::Https, 2, 65536 + 443));
        assert_eq!(origin_port.host(), b"1.2.3.4");
        assert_eq!(origin_port.port(), 443);
    }

    #[test]
    fn first_party_when_one_of_is_not_set() {
        let features = FeatureList::default();
        let key = convert(
            &env(&features),
            &first_party_key(proto_origin(Scheme::Https, 0, 443)),
            &FixedRandom(1),
        );
        assert_eq!(key.origin().host(), b"a.test");
        assert!(key.nonce().is_none());
        assert_eq!(key.ancestor_chain_bit(), AncestorChainBit::kSameSite);
    }

    #[test]
    fn unguessable_token_gives_nonce() {
        let features = FeatureList::default();
        let key = convert(
            &env(&features),
            &proto::StorageKey {
                origin: proto_origin(Scheme::Http, 1, 80),
                one_of: Some(OneOf::UnguessableToken(UnguessableTokenValue::Create)),
                ancestor_chain_bit: None,
            },
            &FixedRandom(7),
        );
        assert_eq!(key.origin().host(), b"b.test");
        assert!(key.nonce().is_some());
        assert_eq!(key.ancestor_chain_bit(), AncestorChainBit::kCrossSite);
    }

    #[test]
    fn top_level_site_same_site_uses_bit_of_proto() {
        let features = FeatureList::default();
        let same_site = proto::StorageKey {
            origin: proto_origin(Scheme::Https, 0, 443),
            one_of: Some(OneOf::TopLevelSite(TopLevelSite {
                origin: proto_origin(Scheme::Https, 0, 443),
                url_type: UrlType::Origin,
            })),
            ancestor_chain_bit: Some(proto::AncestorChainBit {
                bit: Some(BitType::SameSite),
            }),
        };
        let key = convert(&env(&features), &same_site, &FixedRandom(1));
        assert!(key.nonce().is_none());
        assert_eq!(key.ancestor_chain_bit(), AncestorChainBit::kSameSite);

        let cross_site = proto::StorageKey {
            ancestor_chain_bit: Some(proto::AncestorChainBit {
                bit: Some(BitType::CrossSite),
            }),
            ..same_site
        };
        let key = convert(&env(&features), &cross_site, &FixedRandom(1));
        assert_eq!(key.ancestor_chain_bit(), AncestorChainBit::kCrossSite);
    }

    #[test]
    fn top_level_site_of_another_site_is_cross_site() {
        let features = FeatureList::default();
        // `a.test` and `b.test` are different sites, so the bit is cross-site
        // whatever the proto says.
        let key = convert(
            &env(&features),
            &proto::StorageKey {
                origin: proto_origin(Scheme::Https, 0, 443),
                one_of: Some(OneOf::TopLevelSite(TopLevelSite {
                    origin: proto_origin(Scheme::Https, 1, 443),
                    url_type: UrlType::SchemefulSite,
                })),
                ancestor_chain_bit: None,
            },
            &FixedRandom(1),
        );
        assert_eq!(key.ancestor_chain_bit(), AncestorChainBit::kCrossSite);
    }
}
