// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cookie_manager_shared_mojom_traits.h`
//! and `.cc`: conversions of `net::SiteForCookies`, the cookie exemption
//! reason and `net::CookieInclusionStatus` with its reason bitsets.
//!
//! The C++ `EnumMask` bitsets are `BTreeSet`s here. The bitmask of a set is the
//! sum of `1 << value` over its reasons, as in `ToEnumBitmask`. A bitmask is
//! read only if the set it gives has the same bitmask, which is the C++ check
//! `mask == out->ToEnumBitmask()`.
//!
//! The `SchemefulSite` conversions are not in any crate. The C++ reads and
//! writes them with `schemeful_site_mojom_traits.h`, so the functions here take
//! them as closures.

use chromium_mojom::services::network::public::mojom::cookie_manager as wire;
use chromium_mojom::services::network::public::mojom::schemeful_site as wire_site;
use chromium_mojom::services::network::public::mojom::site_for_cookies as wire_site_for_cookies;
use net_base_s1::schemeful_site::SchemefulSite;
use net_cookies_s2::cookie_inclusion_status::{
    CookieInclusionStatus, ExclusionReason, ExclusionReasonBitset, ExemptionReason, WarningReason,
    WarningReasonBitset, ALL_EXCLUSION_REASONS, ALL_WARNING_REASONS,
};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use services_network_s2::crash_keys::set_deserialization_crash_key_string;
use url_s2::url_util::UrlFunctions;

/// `StructTraits<SiteForCookiesDataView, net::SiteForCookies>::site` and
/// `schemefully_same`, written as a `SiteForCookies` wire struct. `site_to_mojom`
/// writes the `SchemefulSite`, and `None` from it fails the whole write.
pub fn site_for_cookies_to_mojom(
    input: &SiteForCookies,
    site_to_mojom: impl FnOnce(&SchemefulSite) -> Option<wire_site::SchemefulSite>,
) -> Option<wire_site_for_cookies::SiteForCookies> {
    Some(wire_site_for_cookies::SiteForCookies {
        site: site_to_mojom(input.site())?,
        schemefully_same: input.schemefully_same(),
    })
}

/// `StructTraits<SiteForCookiesDataView, net::SiteForCookies>::Read`.
///
/// `read_site` reads the `SchemefulSite` (`data.ReadSite`). If it fails, or if
/// `SiteForCookies::FromWire` refuses the pair, the read fails. A refused pair
/// sets the deserialization crash key, as in C++.
pub fn site_for_cookies_from_mojom<D: UrlFunctions>(
    deps: &D,
    data: wire_site_for_cookies::SiteForCookies,
    read_site: impl FnOnce(wire_site::SchemefulSite) -> Option<SchemefulSite>,
) -> Option<SiteForCookies> {
    let site = read_site(data.site)?;
    let result = SiteForCookies::from_wire(deps, &site, data.schemefully_same);
    if result.is_none() {
        set_deserialization_crash_key_string(b"site_for_cookie");
    }
    result
}

/// `EnumTraits<CookieExemptionReason, ExemptionReason>::ToMojom`.
pub fn exemption_reason_to_mojom(input: ExemptionReason) -> wire::CookieExemptionReason {
    match input {
        ExemptionReason::None => wire::CookieExemptionReason::kNone,
        ExemptionReason::UserSetting => wire::CookieExemptionReason::kUserSetting,
        ExemptionReason::EnterprisePolicy => wire::CookieExemptionReason::kEnterprisePolicy,
        ExemptionReason::StorageAccess => wire::CookieExemptionReason::kStorageAccess,
        ExemptionReason::Scheme => wire::CookieExemptionReason::kScheme,
        ExemptionReason::SameSiteNoneCookiesInSandbox => {
            wire::CookieExemptionReason::kSameSiteNoneCookiesInSandbox
        }
    }
}

/// `EnumTraits<CookieExemptionReason, ExemptionReason>::FromMojom`.
pub fn exemption_reason_from_mojom(input: wire::CookieExemptionReason) -> ExemptionReason {
    match input {
        wire::CookieExemptionReason::kNone => ExemptionReason::None,
        wire::CookieExemptionReason::kUserSetting => ExemptionReason::UserSetting,
        wire::CookieExemptionReason::kEnterprisePolicy => ExemptionReason::EnterprisePolicy,
        wire::CookieExemptionReason::kStorageAccess => ExemptionReason::StorageAccess,
        wire::CookieExemptionReason::kScheme => ExemptionReason::Scheme,
        wire::CookieExemptionReason::kSameSiteNoneCookiesInSandbox => {
            ExemptionReason::SameSiteNoneCookiesInSandbox
        }
    }
}

/// `ExclusionReasonBitset::ToEnumBitmask`.
pub fn exclusion_reasons_to_bitmask(reasons: &ExclusionReasonBitset) -> u64 {
    reasons
        .iter()
        .fold(0u64, |mask, reason| mask | (1u64 << (*reason as u32)))
}

/// `ExclusionReasonBitset::FromEnumBitmask`, with the C++ check of `Read`: the
/// result is `None` if some bit of `mask` is not a reason of the enum, so the
/// bitmask of the result is not `mask`.
pub fn exclusion_reasons_from_bitmask(mask: u64) -> Option<ExclusionReasonBitset> {
    let reasons: ExclusionReasonBitset = ALL_EXCLUSION_REASONS
        .iter()
        .copied()
        .filter(|reason| mask & (1u64 << (*reason as u32)) != 0)
        .collect();
    (exclusion_reasons_to_bitmask(&reasons) == mask).then_some(reasons)
}

/// `WarningReasonBitset::ToEnumBitmask`.
pub fn warning_reasons_to_bitmask(reasons: &WarningReasonBitset) -> u64 {
    reasons
        .iter()
        .fold(0u64, |mask, reason| mask | (1u64 << (*reason as u32)))
}

/// `WarningReasonBitset::FromEnumBitmask`, with the check of `Read`.
pub fn warning_reasons_from_bitmask(mask: u64) -> Option<WarningReasonBitset> {
    let reasons: WarningReasonBitset = ALL_WARNING_REASONS
        .iter()
        .copied()
        .filter(|reason| mask & (1u64 << (*reason as u32)) != 0)
        .collect();
    (warning_reasons_to_bitmask(&reasons) == mask).then_some(reasons)
}

/// `StructTraits<CookieInclusionStatusDataView, net::CookieInclusionStatus>`
/// getters `exclusion_reasons`, `warning_reasons` and `exemption_reason`, as a
/// wire struct.
pub fn cookie_inclusion_status_to_mojom(
    input: &CookieInclusionStatus,
) -> wire::CookieInclusionStatus {
    wire::CookieInclusionStatus {
        exclusion_reasons: wire::ExclusionReasons {
            exclusions_bitmask: exclusion_reasons_to_bitmask(input.exclusion_reasons()),
        },
        warning_reasons: wire::WarningReasons {
            warnings_bitmask: warning_reasons_to_bitmask(input.warning_reasons()),
        },
        exemption_reason: exemption_reason_to_mojom(input.exemption_reason()),
    }
}

/// `StructTraits<CookieInclusionStatusDataView, net::CookieInclusionStatus>::Read`.
///
/// The three parts are read first. Then `MakeFromComponents` decides: `None`
/// when it refuses them, which fails the read.
pub fn cookie_inclusion_status_from_mojom(
    status: wire::CookieInclusionStatus,
) -> Option<CookieInclusionStatus> {
    let exclusion_reasons =
        exclusion_reasons_from_bitmask(status.exclusion_reasons.exclusions_bitmask)?;
    let warning_reasons = warning_reasons_from_bitmask(status.warning_reasons.warnings_bitmask)?;
    let exemption_reason = exemption_reason_from_mojom(status.exemption_reason);
    CookieInclusionStatus::make_from_components(
        exclusion_reasons,
        warning_reasons,
        exemption_reason,
    )
}

/// `ExclusionReason` values, for callers that need the bit of one reason.
pub fn exclusion_reason_bit(reason: ExclusionReason) -> u64 {
    1u64 << (reason as u32)
}

/// `WarningReason` values, for callers that need the bit of one reason.
pub fn warning_reason_bit(reason: WarningReason) -> u64 {
    1u64 << (reason as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::Time;
    use chromium_base::token::UnguessableToken;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_cookies_s1::cookie_util::CookieEnv;
    use net_cookies_s2::cookie_inclusion_status::ExemptionReason as Exemption;
    use net_cookies_s2::cookie_partition_key::{AncestorChainBit, CookiePartitionKey};
    use services_network_s10::cookie_manager_mojom_traits::{
        cookie_partition_key_from_mojom, cookie_partition_key_to_mojom, schemeful_site_to_mojom,
    };
    use third_party_api::icu::Idna;
    use url_parse_s1::{gurl, Url};
    use url_s3::origin::{Nonce, Origin};

    /// IDNA without ICU, as in the fixture of the C++ cookie tests: no host that
    /// is not ASCII can be converted.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    /// The state that a `CookieEnv` borrows.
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

    /// `SchemefulSite` from its wire form, as `StructTraits<SchemefulSite>::Read`
    /// with `SchemefulSite::FromWire`: a nonce makes the origin opaque.
    fn schemeful_site_from_wire(
        fixture: &Fixture,
        site: wire_site::SchemefulSite,
    ) -> Option<SchemefulSite> {
        let wire_origin = site.site_as_origin;
        let scheme = wire_origin.scheme.as_bytes();
        let host = wire_origin.host.as_bytes();
        let origin = match &wire_origin.nonce_if_opaque {
            None => Origin::unsafely_create_tuple_origin_without_normalization(
                &fixture.idna,
                scheme,
                host,
                wire_origin.port,
            )?,
            Some(token) => {
                let token = UnguessableToken::deserialize(token.high, token.low)?;
                Origin::unsafely_create_opaque_origin_without_normalization(
                    &fixture.idna,
                    scheme,
                    host,
                    wire_origin.port,
                    Nonce::from_token(token),
                )?
            }
        };
        SchemefulSite::from_wire(&fixture.deps, &fixture.suffixes, &origin)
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

    /// `SerializeAndDeserialize<network::mojom::SiteForCookies>`: the traits of
    /// the site, then `SiteForCookies::FromWire`.
    #[test]
    fn serialize_and_deserialize() {
        let fixture = Fixture::new();
        let keys = [
            SiteForCookies::default(),
            SiteForCookies::from_url(&fixture.deps, &fixture.suffixes, &gurl("file:///whatver")),
            SiteForCookies::from_url(
                &fixture.deps,
                &fixture.suffixes,
                &gurl("ws://127.0.0.1/things"),
            ),
            SiteForCookies::from_url(
                &fixture.deps,
                &fixture.suffixes,
                &gurl("https://example.com"),
            ),
        ];
        for original in keys {
            let wire = site_for_cookies_to_mojom(&original, schemeful_site_to_mojom)
                .expect("the site converts");
            let copied = site_for_cookies_from_mojom(&fixture.deps, wire, |site| {
                schemeful_site_from_wire(&fixture, site)
            })
            .expect("it reads back");
            assert!(original.is_equivalent(&copied));
            assert_eq!(original.schemefully_same(), copied.schemefully_same());
        }
    }

    /// `SerializeAndDeserialize<network::mojom::CookiePartitionKey>`.
    #[test]
    fn serialize_and_deserialize_cookie_partition_key() {
        let fixture = Fixture::new();
        let keys = [
            partition_key(
                &fixture,
                "https://origin.com",
                AncestorChainBit::SameSite,
                None,
            ),
            partition_key(
                &fixture,
                "https://origin.com",
                AncestorChainBit::CrossSite,
                UnguessableToken::deserialize(7, 8),
            ),
            partition_key(
                &fixture,
                "https://origin.com",
                AncestorChainBit::SameSite,
                None,
            ),
        ];
        for key in keys {
            let wire = cookie_partition_key_to_mojom(&key).expect("the site converts");
            let copied =
                cookie_partition_key_from_mojom(&fixture.env(), &wire).expect("it reads back");
            assert_eq!(key, copied);
        }
    }

    fn status_with(
        exclusions: &[ExclusionReason],
        warnings: &[WarningReason],
        exemption: ExemptionReason,
    ) -> CookieInclusionStatus {
        CookieInclusionStatus::make_from_reasons_for_testing(
            exclusions.iter().copied().collect(),
            warnings.iter().copied().collect(),
            exemption,
        )
    }

    /// `Roundtrips_CookieInclusionStatus`. The status and warning combination
    /// does not make sense: it only exercises the serialization.
    #[test]
    fn roundtrips_cookie_inclusion_status() {
        let original = status_with(
            &[
                ExclusionReason::SamesiteLax,
                ExclusionReason::InvalidPrefix,
                ExclusionReason::SecureOnly,
            ],
            &[
                WarningReason::SamesiteUnspecifiedCrossSiteContext,
                WarningReason::SamesiteNoneInsecure,
                WarningReason::SamesiteUnspecifiedLaxAllowUnsafe,
            ],
            Exemption::None,
        );
        let copied =
            cookie_inclusion_status_from_mojom(cookie_inclusion_status_to_mojom(&original));
        let Some(copied) = copied else {
            panic!("the status must be read back");
        };
        assert!(copied.has_exactly_exclusion_reasons_for_testing(
            [
                ExclusionReason::SamesiteLax,
                ExclusionReason::InvalidPrefix,
                ExclusionReason::SecureOnly,
            ]
            .into_iter()
            .collect()
        ));
        assert!(copied.has_exactly_warning_reasons_for_testing(
            [
                WarningReason::SamesiteUnspecifiedCrossSiteContext,
                WarningReason::SamesiteNoneInsecure,
                WarningReason::SamesiteUnspecifiedLaxAllowUnsafe,
            ]
            .into_iter()
            .collect()
        ));
        assert_eq!(copied.exemption_reason(), Exemption::None);
    }

    /// `Roundtrips_CookieInclusionStatus_ExemptionReason`: the exemption is kept
    /// with a warning, since an exclusion would reset it.
    #[test]
    fn roundtrips_cookie_inclusion_status_exemption_reason() {
        let original = status_with(
            &[],
            &[WarningReason::SamesiteUnspecifiedCrossSiteContext],
            Exemption::UserSetting,
        );
        let copied =
            cookie_inclusion_status_from_mojom(cookie_inclusion_status_to_mojom(&original));
        let Some(copied) = copied else {
            panic!("the status must be read back");
        };
        assert!(copied.is_include());
        assert!(copied.has_exactly_warning_reasons_for_testing(
            [WarningReason::SamesiteUnspecifiedCrossSiteContext]
                .into_iter()
                .collect()
        ));
        assert_eq!(copied.exemption_reason(), Exemption::UserSetting);
    }

    /// `Roundtrips_CookieExemptionReason`.
    #[test]
    fn roundtrips_cookie_exemption_reason() {
        for reason in [
            Exemption::None,
            Exemption::UserSetting,
            Exemption::EnterprisePolicy,
            Exemption::StorageAccess,
            Exemption::Scheme,
            Exemption::SameSiteNoneCookiesInSandbox,
        ] {
            assert_eq!(
                exemption_reason_from_mojom(exemption_reason_to_mojom(reason)),
                reason
            );
        }
    }

    #[test]
    fn bitmask_of_a_set_is_the_sum_of_its_bits() {
        let reasons: ExclusionReasonBitset =
            [ExclusionReason::HttpOnly, ExclusionReason::SecureOnly]
                .into_iter()
                .collect();
        assert_eq!(exclusion_reasons_to_bitmask(&reasons), 0b110);
        let empty = ExclusionReasonBitset::new();
        assert_eq!(exclusion_reasons_to_bitmask(&empty), 0);
    }

    #[test]
    fn bitmask_with_an_unknown_bit_is_refused() {
        // Bit 63 is not a reason of ExclusionReason.
        assert!(exclusion_reasons_from_bitmask(1u64 << 63).is_none());
        assert!(warning_reasons_from_bitmask(1u64 << 63).is_none());
        let back = exclusion_reasons_from_bitmask(exclusion_reason_bit(ExclusionReason::HttpOnly));
        assert_eq!(back.map(|set| set.len()), Some(1));
    }
}
