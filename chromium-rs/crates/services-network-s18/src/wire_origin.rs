// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The mojom conversions of `url::Origin` and `net::SchemefulSite`, which the
//! C++ mojom traits of this slice use: `url/mojom/origin_mojom_traits.{h,cc}`
//! and `services/network/public/cpp/schemeful_site_mojom_traits.h`. The
//! `SchemefulSite` traits are in no crate of the port, so the same logic is
//! written here, as in `services-network-s10`.
//!
//! The C++ `Read` of an origin uses `UnsafelyCreate...WithoutNormalization`,
//! which canonicalizes nothing. Its host is canonical ASCII or it is refused,
//! so the ICU step of the C++ is replaced by an [`Idna`] that converts nothing.

use chromium_base::token::UnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as wire_token;
use chromium_mojom::services::network::public::mojom::schemeful_site as wire_site;
use chromium_mojom::url::mojom::origin::Origin as wire_origin;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use third_party_api::icu::Idna;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::{Nonce, Origin};

/// `IDNA` that converts no host. A host that is not ASCII cannot be canonical,
/// so it is refused without ICU.
pub struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// `mojo::StructTraits<UnguessableTokenDataView, base::UnguessableToken>`:
/// the two halves of the token.
pub fn token_to_wire(token: &UnguessableToken) -> wire_token {
    let token = token.token();
    wire_token {
        high: token.high,
        low: token.low,
    }
}

/// The read of an unguessable token. A zero token is refused, as in C++.
pub fn token_from_wire(token: &wire_token) -> Option<UnguessableToken> {
    UnguessableToken::deserialize(token.high, token.low)
}

/// `StructTraits<url::mojom::OriginDataView, url::Origin>::Write`: the scheme,
/// host and port of the tuple (of the precursor tuple for an opaque origin),
/// and the nonce if the origin is opaque. `None` if a part is not UTF-8.
pub fn origin_to_wire(origin: &Origin) -> Option<wire_origin> {
    let tuple = origin.get_tuple_or_precursor_tuple_if_opaque();
    let scheme = std::str::from_utf8(tuple.scheme()).ok()?.to_owned();
    let host = std::str::from_utf8(tuple.host()).ok()?.to_owned();
    // `get_nonce_for_testing` is the only public accessor of the nonce in
    // url-s3. It returns the nonce of an opaque origin.
    let nonce_if_opaque = origin
        .get_nonce_for_testing()
        .map(|token| token_to_wire(&token));
    Some(wire_origin {
        scheme,
        host,
        port: tuple.port(),
        nonce_if_opaque,
    })
}

/// `StructTraits<url::mojom::OriginDataView, url::Origin>::Read`. A wire origin
/// with a nonce is read as an opaque origin with that nonce. A zero nonce, or a
/// tuple that is not canonical, refuses the origin, as in C++. `None` if a part
/// is not UTF-8.
pub fn origin_from_wire(origin: &wire_origin) -> Option<Origin> {
    let scheme = origin.scheme.as_bytes();
    let host = origin.host.as_bytes();
    match &origin.nonce_if_opaque {
        None => Origin::unsafely_create_tuple_origin_without_normalization(
            &NoIdna,
            scheme,
            host,
            origin.port,
        ),
        Some(token) => {
            let token = token_from_wire(token)?;
            Origin::unsafely_create_opaque_origin_without_normalization(
                &NoIdna,
                scheme,
                host,
                origin.port,
                Nonce::from_token(token),
            )
        }
    }
}

/// `StructTraits<SchemefulSite>::Write`: the site as its origin, the tuple of
/// the origin (or of its precursor). `None` if a part is not UTF-8.
pub fn schemeful_site_to_wire(site: &SchemefulSite) -> Option<wire_site::SchemefulSite> {
    Some(wire_site::SchemefulSite {
        site_as_origin: origin_to_wire(site.internal_value())?,
    })
}

/// `StructTraits<SchemefulSite>::Read`, then the check of
/// `SchemefulSite::FromWire`: the origin must be a site. `None` if the read
/// fails, or if the origin is not the site of its own origin.
pub fn schemeful_site_from_wire<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    site: &wire_site::SchemefulSite,
) -> Option<SchemefulSite> {
    let origin = origin_from_wire(&site.site_as_origin)?;
    SchemefulSite::from_wire(deps, graph, &origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_round_trips_through_wire() {
        let origin =
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"a.test".to_vec(), 443);
        let wire = origin_to_wire(&origin).expect("ASCII origin");
        assert_eq!(wire.scheme, "https");
        assert_eq!(wire.host, "a.test");
        assert_eq!(wire.port, 443);
        assert_eq!(wire.nonce_if_opaque, None);
        assert_eq!(origin_from_wire(&wire), Some(origin));
    }

    #[test]
    fn zero_nonce_refuses_origin() {
        let wire = wire_origin {
            scheme: "https".to_owned(),
            host: "a.test".to_owned(),
            port: 443,
            nonce_if_opaque: Some(wire_token { high: 0, low: 0 }),
        };
        assert_eq!(origin_from_wire(&wire), None);
    }

    #[test]
    fn token_round_trips() {
        let token = UnguessableToken::deserialize(1, 2).expect("non-zero token");
        assert_eq!(token_from_wire(&token_to_wire(&token)), Some(token));
        assert_eq!(token_from_wire(&wire_token { high: 0, low: 0 }), None);
    }
}
