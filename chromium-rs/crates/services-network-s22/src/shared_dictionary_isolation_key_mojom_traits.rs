// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/shared_dictionary_isolation_key_mojom_traits.{h,cc}`.
//!
//! The origin and the site are written and read with the conversions of
//! `services_network_s18::wire_origin`, which are the `Origin` and
//! `SchemefulSite` traits that the C++ includes.

use chromium_mojom::services::network::public::mojom::shared_dictionary_isolation_key::SharedDictionaryIsolationKey as WireKey;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use net_device_bound_sessions_s1::shared_dictionary_isolation_key::SharedDictionaryIsolationKey;
use services_network_s18::wire_origin::{
    origin_from_wire, origin_to_wire, schemeful_site_from_wire, schemeful_site_to_wire,
};
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `frame_origin` and `top_frame_site`: the two fields, as the wire carries
/// them. `None` when the origin or the site is opaque.
pub fn read(
    frame_origin: Origin,
    top_frame_site: SchemefulSite,
) -> Option<SharedDictionaryIsolationKey> {
    if frame_origin.opaque() {
        return None;
    }
    if top_frame_site.opaque() {
        return None;
    }
    Some(SharedDictionaryIsolationKey::new(
        frame_origin,
        top_frame_site,
    ))
}

/// `StructTraits<SharedDictionaryIsolationKeyDataView, SharedDictionaryIsolationKey>::
/// frame_origin`: the origin, as its wire form. `None` if a part is not UTF-8.
pub fn frame_origin(
    key: &SharedDictionaryIsolationKey,
) -> Option<chromium_mojom::url::mojom::origin::Origin> {
    origin_to_wire(key.frame_origin())
}

/// `StructTraits<SharedDictionaryIsolationKeyDataView, SharedDictionaryIsolationKey>::
/// top_frame_site`: the site, as its wire form. `None` if a part is not UTF-8.
pub fn top_frame_site(
    key: &SharedDictionaryIsolationKey,
) -> Option<chromium_mojom::services::network::public::mojom::schemeful_site::SchemefulSite> {
    schemeful_site_to_wire(key.top_frame_site())
}

/// `StructTraits<...>::Write`: the wire form of the key. `None` when a part of
/// it cannot be written.
pub fn write(key: &SharedDictionaryIsolationKey) -> Option<WireKey> {
    Some(WireKey {
        frame_origin: frame_origin(key)?,
        top_frame_site: top_frame_site(key)?,
    })
}

/// `StructTraits<...>::Read`. The origin is read first, and an opaque origin
/// fails the read. The site is read next, and an opaque site fails it too. A
/// failed part fails the whole read, and no key is made.
pub fn read_wire<D: UrlFunctions>(
    deps: &D,
    graph: &dyn SuffixSet,
    data: &WireKey,
) -> Option<SharedDictionaryIsolationKey> {
    let frame_origin = origin_from_wire(&data.frame_origin)?;
    if frame_origin.opaque() {
        return None;
    }
    let top_frame_site = schemeful_site_from_wire(deps, graph, &data.top_frame_site)?;
    if top_frame_site.opaque() {
        return None;
    }
    Some(SharedDictionaryIsolationKey::new(
        frame_origin,
        top_frame_site,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s1::schemeful_site::SchemefulSite;
    use url_parse_s1::{gurl, Url};

    fn origin(spec: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(spec))
    }

    fn site(spec: &str) -> SchemefulSite {
        SchemefulSite::from_origin(&Url::default(), &RuleList::default(), &origin(spec))
    }

    /// The wire key that the C++ test builds with `New()` and no fields set.
    fn wire_key(frame_origin: Option<Origin>, top_frame_site: Option<SchemefulSite>) -> WireKey {
        WireKey {
            frame_origin: origin_to_wire(&frame_origin.unwrap_or_default())
                .expect("an ASCII origin"),
            top_frame_site: schemeful_site_to_wire(&top_frame_site.unwrap_or_default())
                .expect("an ASCII site"),
        }
    }

    #[test]
    fn opaque_frame_origin() {
        assert_eq!(read(Origin::default(), site("https://a.test")), None);
    }

    #[test]
    fn opaque_top_frame_site() {
        assert_eq!(
            read(origin("https://a.test"), SchemefulSite::default()),
            None
        );
    }

    #[test]
    fn opaque_frame_origin_and_top_frame_site() {
        assert_eq!(read(Origin::default(), SchemefulSite::default()), None);
    }

    #[test]
    fn valid_fields_are_read() {
        let top = site("https://b.test");
        let key = read(origin("https://a.test"), top.clone()).expect("valid");
        assert_eq!(key.frame_origin(), &origin("https://a.test"));
        assert_eq!(key.top_frame_site(), &top);
    }

    /// `SerializeAndDeserialize`: each key comes back equal.
    #[test]
    fn serialize_and_deserialize() {
        let keys = [
            SharedDictionaryIsolationKey::new(origin("https://a.test"), site("https://a.test")),
            SharedDictionaryIsolationKey::new(origin("https://a.test"), site("https://b.test")),
        ];
        for original in keys {
            let wire = write(&original).expect("the key is written");
            let copied =
                read_wire(&Url::default(), &RuleList::default(), &wire).expect("the key is read");
            assert_eq!(original, copied);
        }
    }

    /// `SerializeFromMojomPtrAndDeserialize`: a wire key that is built by hand
    /// reads back as the key with those parts.
    #[test]
    fn serialize_from_mojom_and_deserialize() {
        let wire = wire_key(Some(origin("https://a.test")), Some(site("https://b.test")));
        let deserialized =
            read_wire(&Url::default(), &RuleList::default(), &wire).expect("the key is read");
        assert_eq!(
            SharedDictionaryIsolationKey::new(origin("https://a.test"), site("https://b.test")),
            deserialized
        );
    }

    /// `OpaqueFrameOrigin`: a key without a frame origin is refused.
    #[test]
    fn wire_opaque_frame_origin() {
        let wire = wire_key(None, Some(site("https://a.test")));
        assert_eq!(
            read_wire(&Url::default(), &RuleList::default(), &wire),
            None
        );
    }

    /// `OpaqueTopFrameSite`: a key without a top frame site is refused.
    #[test]
    fn wire_opaque_top_frame_site() {
        let wire = wire_key(Some(origin("https://a.test")), None);
        assert_eq!(
            read_wire(&Url::default(), &RuleList::default(), &wire),
            None
        );
    }

    /// `OpaqueFrameOriginOpaqueTopFrameSite`: neither is set, so it is refused.
    #[test]
    fn wire_opaque_frame_origin_and_top_frame_site() {
        let wire = wire_key(None, None);
        assert_eq!(
            read_wire(&Url::default(), &RuleList::default(), &wire),
            None
        );
    }
}
