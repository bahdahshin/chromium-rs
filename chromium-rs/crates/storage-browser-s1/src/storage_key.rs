// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `blink::StorageKey` that the file system URL uses.
//!
//! The C++ class is in `third_party/blink/public/common/storage_key/storage_key.h`,
//! which is not ported. The mojom struct of the same name is ported in
//! `chromium-mojom`, and `BucketLocator` already holds it, so the file system
//! URL holds the mojom struct too. This module makes the keys that the C++
//! factory functions make, and converts between the mojom origin and
//! `url::Origin`.
//!
//! Only the origin, the nonce, and the first-party site are set. The third-party
//! fields are set to the same values as the first-party ones, since the only
//! keys made here are first-party keys.

use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojoToken;
use chromium_mojom::services::network::public::mojom::schemeful_site::SchemefulSite;
use chromium_mojom::third_party::blink::public::mojom::storage_key::ancestor_chain_bit::AncestorChainBit;
use chromium_mojom::url::mojom::origin::Origin as MojoOrigin;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;

/// `blink::StorageKey`, as the mojom struct.
pub use chromium_mojom::third_party::blink::public::mojom::storage_key::storage_key::StorageKey;

/// A mojom token, as the `UnguessableToken` of Chromium's `base`.
fn to_mojom_token(token: UnguessableToken) -> MojoToken {
    let token = token.token();
    MojoToken {
        high: token.high,
        low: token.low,
    }
}

/// The `base::UnguessableToken` of a mojom token. A token with both halves
/// zero is not a valid `UnguessableToken`, and gives `None`.
fn from_mojom_token(token: &MojoToken) -> Option<UnguessableToken> {
    UnguessableToken::deserialize(token.high, token.low)
}

/// The mojom form of an origin. The scheme and host of a tuple origin are ASCII,
/// since they are canonical. An opaque origin has its nonce, and no scheme or
/// host.
pub fn to_mojom_origin(origin: &Origin) -> MojoOrigin {
    if origin.opaque() {
        return MojoOrigin {
            scheme: String::new(),
            host: String::new(),
            port: 0,
            // Every opaque origin in this port has a nonce.
            nonce_if_opaque: origin.get_nonce_for_testing().map(to_mojom_token),
        };
    }
    MojoOrigin {
        scheme: String::from_utf8_lossy(origin.scheme()).into_owned(),
        host: String::from_utf8_lossy(origin.host()).into_owned(),
        port: origin.port(),
        nonce_if_opaque: None,
    }
}

/// The `url::Origin` of a mojom origin. An opaque origin whose token is not
/// valid is given a new nonce, since the mojom value has no valid identity.
pub fn from_mojom_origin(origin: &MojoOrigin) -> Origin {
    if let Some(token) = &origin.nonce_if_opaque {
        return match from_mojom_token(token) {
            Some(token) => Origin::create_with_nonce(token, SchemeHostPort::default()),
            None => Origin::new(),
        };
    }
    Origin::create_from_normalized_tuple(
        origin.scheme.clone().into_bytes(),
        origin.host.clone().into_bytes(),
        origin.port,
    )
}

/// `StorageKey::origin()`: the origin of the key.
pub fn origin_of(key: &StorageKey) -> Origin {
    from_mojom_origin(&key.origin)
}

/// `StorageKey::CreateFirstParty(origin)`: the key of a first-party context,
/// whose top-level site is the site of the origin.
pub fn create_first_party(origin: &Origin) -> StorageKey {
    let origin = to_mojom_origin(origin);
    // The site of a tuple origin has no port. The site of an opaque origin is
    // the same opaque origin.
    let site = SchemefulSite {
        site_as_origin: MojoOrigin {
            scheme: origin.scheme.clone(),
            host: origin.host.clone(),
            port: 0,
            nonce_if_opaque: origin.nonce_if_opaque.clone(),
        },
    };
    StorageKey {
        origin,
        top_level_site: site.clone(),
        nonce: None,
        ancestor_chain_bit: AncestorChainBit::kSameSite,
        top_level_site_if_third_party_enabled: site,
        ancestor_chain_bit_if_third_party_enabled: AncestorChainBit::kSameSite,
    }
}

/// `StorageKey()`: the key of an opaque origin, with a new nonce.
pub fn default_storage_key() -> StorageKey {
    create_first_party(&Origin::new())
}

/// `StorageKey::CreateFromStringForTesting(url)`: the first-party key of the
/// origin of `url`.
pub fn create_from_string_for_testing(url: &str) -> StorageKey {
    let url: GURL = gurl(url);
    create_first_party(&Origin::create(&Url::default(), &url))
}

/// `StorageKey::GetDebugString()`: the debug string of the origin, with the
/// nonce of an opaque origin. The C++ string also has the top-level site, which
/// is not here.
pub fn debug_string(key: &StorageKey) -> Vec<u8> {
    origin_of(key).get_debug_string(true)
}

/// `StorageKey::origin()` compared with `IsSameOriginWith(url)`.
pub fn origin_is_same_as_url(key: &StorageKey, url: &GURL) -> bool {
    origin_of(key).is_same_origin_with_url(&Url::default(), url)
}

/// The `url::Origin` that `url` is in.
pub fn origin_of_url(url: &GURL) -> Origin {
    Origin::create(&Url::default(), url)
}

/// A new random nonce, for origins that need one.
pub fn new_nonce() -> UnguessableToken {
    UnguessableToken::create(&SystemRandom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_party_key_has_the_origin() {
        let key = create_from_string_for_testing("http://foo");
        assert!(!origin_of(&key).opaque());
        assert_eq!(origin_of(&key).host(), b"foo");
        assert_eq!(key.origin.scheme, "http");
        assert_eq!(key.origin.port, 80);
    }

    #[test]
    fn default_keys_are_opaque_and_differ() {
        let a = default_storage_key();
        let b = default_storage_key();
        assert!(origin_of(&a).opaque());
        assert_ne!(a, b);
    }

    #[test]
    fn same_origin_check() {
        let key = create_from_string_for_testing("http://chromium.org/");
        assert!(origin_is_same_as_url(&key, &gurl("http://chromium.org/x")));
        assert!(!origin_is_same_as_url(&key, &gurl("https://chromium.org/")));
    }
}
