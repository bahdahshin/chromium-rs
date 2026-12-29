// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of services/network/public/cpp/cookie_manager_mojom_traits.{h,cc}.
//!
//! Each C++ `EnumTraits` becomes a pair of functions, `*_to_mojom` and
//! `*_from_mojom`. Each `StructTraits` becomes a `*_to_mojom` and a
//! `*_from_mojom` pair. The `Read` functions return `None` where C++ returns
//! false, and the caller rejects the message.
//!
//! The C++ `CanonicalCookie::FromStorage` and `SchemefulSite::FromWire` need a
//! URL environment, which the C++ gets from the process. Here the `Read`
//! functions that need one take a [`CookieEnv`] from the caller.

use chromium_base::token::UnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as wire_token;
use chromium_mojom::services::network::public::mojom::cookie_manager as wire;
use chromium_mojom::services::network::public::mojom::cookie_partition_key as wire_pk;
use chromium_mojom::services::network::public::mojom::schemeful_site as wire_site;
use chromium_mojom::url::mojom::origin::Origin as wire_origin;
use net_base_s1::schemeful_site::SchemefulSite;
use net_cookies_s1::canonical_cookie::{
    CanonicalCookie, CanonicalCookieFromStorageCallSite, CookieAndLineWithAccessResult,
    CookieWithAccessResult,
};
use net_cookies_s1::cookie_util::CookieEnv;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::{
    CookieAccessSemantics, CookieEffectiveSameSite, CookiePriority, CookieSameSite,
    CookieScopeSemantics, CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_options::{
    ContextDowngradeType, ContextMetadata, ContextRedirectTypeBug1221316, ContextType,
    CookieOptions, HttpMethod, SameSiteCookieContext,
};
use net_cookies_s2::cookie_partition_key::{AncestorChainBit, CookiePartitionKey};
use net_disk_cache_s2::cookie_partition_key_collection::CookiePartitionKeyCollection;
use net_disk_cache_s3::cookies::cookie_change_dispatcher::{CookieChangeCause, CookieChangeInfo};
use third_party_api::icu::Idna;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::{Nonce, Origin};

use crate::cookie_manager_shared_mojom_traits::{
    cookie_inclusion_status_from_mojom, cookie_inclusion_status_to_mojom,
};

// ---------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------

pub fn cookie_source_type_to_mojom(input: CookieSourceType) -> wire::CookieSourceType {
    match input {
        CookieSourceType::HTTP => wire::CookieSourceType::kHTTP,
        CookieSourceType::Script => wire::CookieSourceType::kScript,
        CookieSourceType::Other => wire::CookieSourceType::kOther,
    }
}

pub fn cookie_source_type_from_mojom(input: wire::CookieSourceType) -> CookieSourceType {
    match input {
        wire::CookieSourceType::kHTTP => CookieSourceType::HTTP,
        wire::CookieSourceType::kScript => CookieSourceType::Script,
        wire::CookieSourceType::kOther => CookieSourceType::Other,
    }
}

pub fn cookie_priority_to_mojom(input: CookiePriority) -> wire::CookiePriority {
    match input {
        CookiePriority::Low => wire::CookiePriority::LOW,
        CookiePriority::Medium => wire::CookiePriority::MEDIUM,
        CookiePriority::High => wire::CookiePriority::HIGH,
    }
}

pub fn cookie_priority_from_mojom(input: wire::CookiePriority) -> CookiePriority {
    match input {
        wire::CookiePriority::LOW => CookiePriority::Low,
        wire::CookiePriority::MEDIUM => CookiePriority::Medium,
        wire::CookiePriority::HIGH => CookiePriority::High,
    }
}

/// `EnumTraits<network::mojom::CookieSameSite, net::CookieSameSite>::ToMojom`.
pub fn cookie_same_site_to_mojom(input: CookieSameSite) -> wire::CookieSameSite {
    match input {
        CookieSameSite::Unspecified => wire::CookieSameSite::UNSPECIFIED,
        CookieSameSite::NoRestriction => wire::CookieSameSite::NO_RESTRICTION,
        CookieSameSite::LaxMode => wire::CookieSameSite::LAX_MODE,
        CookieSameSite::StrictMode => wire::CookieSameSite::STRICT_MODE,
    }
}

pub fn cookie_same_site_from_mojom(input: wire::CookieSameSite) -> CookieSameSite {
    match input {
        wire::CookieSameSite::UNSPECIFIED => CookieSameSite::Unspecified,
        wire::CookieSameSite::NO_RESTRICTION => CookieSameSite::NoRestriction,
        wire::CookieSameSite::LAX_MODE => CookieSameSite::LaxMode,
        wire::CookieSameSite::STRICT_MODE => CookieSameSite::StrictMode,
    }
}

pub fn cookie_effective_same_site_to_mojom(
    input: CookieEffectiveSameSite,
) -> wire::CookieEffectiveSameSite {
    match input {
        CookieEffectiveSameSite::NoRestriction => wire::CookieEffectiveSameSite::kNoRestriction,
        CookieEffectiveSameSite::LaxMode => wire::CookieEffectiveSameSite::kLaxMode,
        CookieEffectiveSameSite::StrictMode => wire::CookieEffectiveSameSite::kStrictMode,
        CookieEffectiveSameSite::LaxModeAllowUnsafe => {
            wire::CookieEffectiveSameSite::kLaxModeAllowUnsafe
        }
        CookieEffectiveSameSite::Undefined => wire::CookieEffectiveSameSite::kUndefined,
    }
}

pub fn cookie_effective_same_site_from_mojom(
    input: wire::CookieEffectiveSameSite,
) -> CookieEffectiveSameSite {
    match input {
        wire::CookieEffectiveSameSite::kNoRestriction => CookieEffectiveSameSite::NoRestriction,
        wire::CookieEffectiveSameSite::kLaxMode => CookieEffectiveSameSite::LaxMode,
        wire::CookieEffectiveSameSite::kStrictMode => CookieEffectiveSameSite::StrictMode,
        wire::CookieEffectiveSameSite::kLaxModeAllowUnsafe => {
            CookieEffectiveSameSite::LaxModeAllowUnsafe
        }
        wire::CookieEffectiveSameSite::kUndefined => CookieEffectiveSameSite::Undefined,
    }
}

pub fn cookie_source_scheme_to_mojom(input: CookieSourceScheme) -> wire::CookieSourceScheme {
    match input {
        CookieSourceScheme::Unset => wire::CookieSourceScheme::kUnset,
        CookieSourceScheme::NonSecure => wire::CookieSourceScheme::kNonSecure,
        CookieSourceScheme::Secure => wire::CookieSourceScheme::kSecure,
    }
}

pub fn cookie_source_scheme_from_mojom(input: wire::CookieSourceScheme) -> CookieSourceScheme {
    match input {
        wire::CookieSourceScheme::kUnset => CookieSourceScheme::Unset,
        wire::CookieSourceScheme::kNonSecure => CookieSourceScheme::NonSecure,
        wire::CookieSourceScheme::kSecure => CookieSourceScheme::Secure,
    }
}

pub fn cookie_access_semantics_to_mojom(
    input: CookieAccessSemantics,
) -> wire::CookieAccessSemantics {
    match input {
        CookieAccessSemantics::Unknown => wire::CookieAccessSemantics::UNKNOWN,
        CookieAccessSemantics::Nonlegacy => wire::CookieAccessSemantics::NONLEGACY,
        CookieAccessSemantics::Legacy => wire::CookieAccessSemantics::LEGACY,
    }
}

pub fn cookie_access_semantics_from_mojom(
    input: wire::CookieAccessSemantics,
) -> CookieAccessSemantics {
    match input {
        wire::CookieAccessSemantics::UNKNOWN => CookieAccessSemantics::Unknown,
        wire::CookieAccessSemantics::NONLEGACY => CookieAccessSemantics::Nonlegacy,
        wire::CookieAccessSemantics::LEGACY => CookieAccessSemantics::Legacy,
    }
}

pub fn cookie_scope_semantics_to_mojom(input: CookieScopeSemantics) -> wire::CookieScopeSemantics {
    match input {
        CookieScopeSemantics::Unknown => wire::CookieScopeSemantics::UNKNOWN,
        CookieScopeSemantics::Nonlegacy => wire::CookieScopeSemantics::NONLEGACY,
        CookieScopeSemantics::Legacy => wire::CookieScopeSemantics::LEGACY,
    }
}

pub fn cookie_scope_semantics_from_mojom(
    input: wire::CookieScopeSemantics,
) -> CookieScopeSemantics {
    match input {
        wire::CookieScopeSemantics::UNKNOWN => CookieScopeSemantics::Unknown,
        wire::CookieScopeSemantics::NONLEGACY => CookieScopeSemantics::Nonlegacy,
        wire::CookieScopeSemantics::LEGACY => CookieScopeSemantics::Legacy,
    }
}

pub fn context_type_to_mojom(input: ContextType) -> wire::ContextType {
    match input {
        ContextType::SameSiteStrict => wire::ContextType::SAME_SITE_STRICT,
        ContextType::SameSiteLax => wire::ContextType::SAME_SITE_LAX,
        ContextType::SameSiteLaxMethodUnsafe => wire::ContextType::SAME_SITE_LAX_METHOD_UNSAFE,
        ContextType::CrossSite => wire::ContextType::CROSS_SITE,
    }
}

pub fn context_type_from_mojom(input: wire::ContextType) -> ContextType {
    match input {
        wire::ContextType::SAME_SITE_STRICT => ContextType::SameSiteStrict,
        wire::ContextType::SAME_SITE_LAX => ContextType::SameSiteLax,
        wire::ContextType::SAME_SITE_LAX_METHOD_UNSAFE => ContextType::SameSiteLaxMethodUnsafe,
        wire::ContextType::CROSS_SITE => ContextType::CrossSite,
    }
}

pub fn context_downgrade_type_to_mojom(
    input: ContextDowngradeType,
) -> wire::CookieSameSiteContextMetadataDowngradeType {
    match input {
        ContextDowngradeType::NoDowngrade => {
            wire::CookieSameSiteContextMetadataDowngradeType::kNoDowngrade
        }
        ContextDowngradeType::StrictToLax => {
            wire::CookieSameSiteContextMetadataDowngradeType::kStrictToLax
        }
        ContextDowngradeType::StrictToCross => {
            wire::CookieSameSiteContextMetadataDowngradeType::kStrictToCross
        }
        ContextDowngradeType::LaxToCross => {
            wire::CookieSameSiteContextMetadataDowngradeType::kLaxToCross
        }
    }
}

pub fn context_downgrade_type_from_mojom(
    input: wire::CookieSameSiteContextMetadataDowngradeType,
) -> ContextDowngradeType {
    match input {
        wire::CookieSameSiteContextMetadataDowngradeType::kNoDowngrade => {
            ContextDowngradeType::NoDowngrade
        }
        wire::CookieSameSiteContextMetadataDowngradeType::kStrictToLax => {
            ContextDowngradeType::StrictToLax
        }
        wire::CookieSameSiteContextMetadataDowngradeType::kStrictToCross => {
            ContextDowngradeType::StrictToCross
        }
        wire::CookieSameSiteContextMetadataDowngradeType::kLaxToCross => {
            ContextDowngradeType::LaxToCross
        }
    }
}

pub fn context_redirect_type_bug_1221316_to_mojom(
    input: ContextRedirectTypeBug1221316,
) -> wire::ContextRedirectTypeBug1221316 {
    match input {
        ContextRedirectTypeBug1221316::Unset => wire::ContextRedirectTypeBug1221316::kUnset,
        ContextRedirectTypeBug1221316::NoRedirect => {
            wire::ContextRedirectTypeBug1221316::kNoRedirect
        }
        ContextRedirectTypeBug1221316::CrossSiteRedirect => {
            wire::ContextRedirectTypeBug1221316::kCrossSiteRedirect
        }
        ContextRedirectTypeBug1221316::PartialSameSiteRedirect => {
            wire::ContextRedirectTypeBug1221316::kPartialSameSiteRedirect
        }
        ContextRedirectTypeBug1221316::AllSameSiteRedirect => {
            wire::ContextRedirectTypeBug1221316::kAllSameSiteRedirect
        }
    }
}

pub fn context_redirect_type_bug_1221316_from_mojom(
    input: wire::ContextRedirectTypeBug1221316,
) -> ContextRedirectTypeBug1221316 {
    match input {
        wire::ContextRedirectTypeBug1221316::kUnset => ContextRedirectTypeBug1221316::Unset,
        wire::ContextRedirectTypeBug1221316::kNoRedirect => {
            ContextRedirectTypeBug1221316::NoRedirect
        }
        wire::ContextRedirectTypeBug1221316::kCrossSiteRedirect => {
            ContextRedirectTypeBug1221316::CrossSiteRedirect
        }
        wire::ContextRedirectTypeBug1221316::kPartialSameSiteRedirect => {
            ContextRedirectTypeBug1221316::PartialSameSiteRedirect
        }
        wire::ContextRedirectTypeBug1221316::kAllSameSiteRedirect => {
            ContextRedirectTypeBug1221316::AllSameSiteRedirect
        }
    }
}

pub fn http_method_to_mojom(input: HttpMethod) -> wire::HttpMethod {
    match input {
        HttpMethod::Unset => wire::HttpMethod::kUnset,
        HttpMethod::Unknown => wire::HttpMethod::kUnknown,
        HttpMethod::Get => wire::HttpMethod::kGet,
        HttpMethod::Head => wire::HttpMethod::kHead,
        HttpMethod::Post => wire::HttpMethod::kPost,
        HttpMethod::Put => wire::HttpMethod::KPut,
        HttpMethod::Delete => wire::HttpMethod::kDelete,
        HttpMethod::Connect => wire::HttpMethod::kConnect,
        HttpMethod::Options => wire::HttpMethod::kOptions,
        HttpMethod::Trace => wire::HttpMethod::kTrace,
        HttpMethod::Patch => wire::HttpMethod::kPatch,
    }
}

pub fn http_method_from_mojom(input: wire::HttpMethod) -> HttpMethod {
    match input {
        wire::HttpMethod::kUnset => HttpMethod::Unset,
        wire::HttpMethod::kUnknown => HttpMethod::Unknown,
        wire::HttpMethod::kGet => HttpMethod::Get,
        wire::HttpMethod::kHead => HttpMethod::Head,
        wire::HttpMethod::kPost => HttpMethod::Post,
        wire::HttpMethod::KPut => HttpMethod::Put,
        wire::HttpMethod::kDelete => HttpMethod::Delete,
        wire::HttpMethod::kConnect => HttpMethod::Connect,
        wire::HttpMethod::kOptions => HttpMethod::Options,
        wire::HttpMethod::kTrace => HttpMethod::Trace,
        wire::HttpMethod::kPatch => HttpMethod::Patch,
    }
}

pub fn cookie_change_cause_to_mojom(input: CookieChangeCause) -> wire::CookieChangeCause {
    match input {
        CookieChangeCause::Inserted => wire::CookieChangeCause::INSERTED,
        CookieChangeCause::Explicit => wire::CookieChangeCause::EXPLICIT,
        CookieChangeCause::UnknownDeletion => wire::CookieChangeCause::UNKNOWN_DELETION,
        CookieChangeCause::Overwrite => wire::CookieChangeCause::OVERWRITE,
        CookieChangeCause::Expired => wire::CookieChangeCause::EXPIRED,
        CookieChangeCause::Evicted => wire::CookieChangeCause::EVICTED,
        CookieChangeCause::ExpiredOverwrite => wire::CookieChangeCause::EXPIRED_OVERWRITE,
        CookieChangeCause::InsertedNoChangeOverwrite => {
            wire::CookieChangeCause::INSERTED_NO_CHANGE_OVERWRITE
        }
        CookieChangeCause::InsertedNoValueChangeOverwrite => {
            wire::CookieChangeCause::INSERTED_NO_VALUE_CHANGE_OVERWRITE
        }
    }
}

pub fn cookie_change_cause_from_mojom(input: wire::CookieChangeCause) -> CookieChangeCause {
    match input {
        wire::CookieChangeCause::INSERTED => CookieChangeCause::Inserted,
        wire::CookieChangeCause::EXPLICIT => CookieChangeCause::Explicit,
        wire::CookieChangeCause::UNKNOWN_DELETION => CookieChangeCause::UnknownDeletion,
        wire::CookieChangeCause::OVERWRITE => CookieChangeCause::Overwrite,
        wire::CookieChangeCause::EXPIRED => CookieChangeCause::Expired,
        wire::CookieChangeCause::EVICTED => CookieChangeCause::Evicted,
        wire::CookieChangeCause::EXPIRED_OVERWRITE => CookieChangeCause::ExpiredOverwrite,
        wire::CookieChangeCause::INSERTED_NO_CHANGE_OVERWRITE => {
            CookieChangeCause::InsertedNoChangeOverwrite
        }
        wire::CookieChangeCause::INSERTED_NO_VALUE_CHANGE_OVERWRITE => {
            CookieChangeCause::InsertedNoValueChangeOverwrite
        }
    }
}

/// `EnumTraits<network::mojom::AncestorChainBit, CookiePartitionKey::AncestorChainBit>`.
pub fn ancestor_chain_bit_to_mojom(input: AncestorChainBit) -> wire_pk::AncestorChainBit {
    match input {
        AncestorChainBit::SameSite => wire_pk::AncestorChainBit::kSameSite,
        AncestorChainBit::CrossSite => wire_pk::AncestorChainBit::kCrossSite,
    }
}

pub fn ancestor_chain_bit_from_mojom(input: wire_pk::AncestorChainBit) -> AncestorChainBit {
    match input {
        wire_pk::AncestorChainBit::kSameSite => AncestorChainBit::SameSite,
        wire_pk::AncestorChainBit::kCrossSite => AncestorChainBit::CrossSite,
    }
}

// ---------------------------------------------------------------------------
// Sites and partition keys
// ---------------------------------------------------------------------------

/// `IDNA` that converts no host. The C++ `Read` of an origin canonicalizes the
/// host; a host that is not ASCII cannot be canonical, so it is refused
/// without ICU, as it is with ICU.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The `SchemefulSite` mojom traits, as far as partition keys use them. As in
/// `StructTraits<url::mojom::OriginDataView, url::Origin>`, the origin is sent
/// as the scheme, host and port of its tuple, which for an opaque origin is the
/// precursor tuple, and its nonce is sent if the origin is opaque. `None` if a
/// part is not UTF-8.
pub fn schemeful_site_to_mojom(site: &SchemefulSite) -> Option<wire_site::SchemefulSite> {
    let origin = site.internal_value();
    let tuple = origin.get_tuple_or_precursor_tuple_if_opaque();
    let scheme = std::str::from_utf8(tuple.scheme()).ok()?.to_owned();
    let host = std::str::from_utf8(tuple.host()).ok()?.to_owned();
    // `get_nonce_for_testing` is the only public accessor of the nonce in
    // url-s3. It returns `GetNonceForSerialization`, which the C++ writes,
    // and it makes the token now if there is none, as the C++ does.
    let nonce_if_opaque = origin.get_nonce_for_testing().map(|token| {
        let token = token.token();
        wire_token {
            high: token.high,
            low: token.low,
        }
    });
    Some(wire_site::SchemefulSite {
        site_as_origin: wire_origin {
            scheme,
            host,
            port: tuple.port(),
            nonce_if_opaque,
        },
    })
}

/// `StructTraits<url::mojom::OriginDataView, url::Origin>::Read`, then the
/// check of `SchemefulSite::FromWire`, which the caller makes. A wire origin
/// with a nonce is read as an opaque origin with that nonce, and a zero nonce,
/// or a precursor that is not canonical, refuses the origin, as in C++. `None`
/// if a part is not UTF-8.
fn wire_origin_to_native(origin: &wire_origin) -> Option<Origin> {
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
            let token = UnguessableToken::deserialize(token.high, token.low)?;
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

/// `StructTraits<CookiePartitionKeyDataView, CookiePartitionKey>::Read`: the
/// site must be valid for `FromWire`.
pub fn cookie_partition_key_from_mojom<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    input: &wire_pk::CookiePartitionKey,
) -> Option<CookiePartitionKey> {
    let ancestor_chain_bit = ancestor_chain_bit_from_mojom(input.ancestor_chain_bit);
    let origin = wire_origin_to_native(&input.site.site_as_origin)?;
    let site = SchemefulSite::from_wire(env.deps, env.suffixes, &origin)?;
    let nonce = match &input.nonce {
        None => None,
        Some(token) => Some(UnguessableToken::deserialize(token.high, token.low)?),
    };
    Some(CookiePartitionKey::from_wire(
        site,
        ancestor_chain_bit,
        nonce,
    ))
}

/// The getters of `StructTraits<CookiePartitionKeyDataView, CookiePartitionKey>`.
pub fn cookie_partition_key_to_mojom(
    key: &CookiePartitionKey,
) -> Option<wire_pk::CookiePartitionKey> {
    Some(wire_pk::CookiePartitionKey {
        site: schemeful_site_to_mojom(key.site())?,
        nonce: key.nonce().map(|token| {
            let token = token.token();
            wire_token {
                high: token.high,
                low: token.low,
            }
        }),
        ancestor_chain_bit: ancestor_chain_bit_to_mojom(
            CookiePartitionKey::bool_to_ancestor_chain_bit(key.is_third_party()),
        ),
    })
}

/// The getters of `StructTraits<CookiePartitionKeyCollectionDataView, ...>`.
/// The keys are sent only when the collection is neither "all" nor empty.
pub fn cookie_partition_key_collection_to_mojom(
    collection: &CookiePartitionKeyCollection,
) -> Option<wire_pk::CookiePartitionKeyCollection> {
    let keys = if collection.contains_all_keys() || collection.is_empty() {
        Vec::new()
    } else {
        collection
            .partition_keys()
            .iter()
            .map(cookie_partition_key_to_mojom)
            .collect::<Option<Vec<_>>>()?
    };
    Some(wire_pk::CookiePartitionKeyCollection {
        contains_all_partitions: collection.contains_all_keys(),
        keys,
    })
}

/// `StructTraits<CookiePartitionKeyCollectionDataView, ...>::Read`.
// The keys hold a nonce, whose cache is in a `Cell`. The order of the set is
// the order of the key's site and nonce, which do not change, so the set is
// sound. C++ uses a `std::set` here as well.
#[allow(clippy::mutable_key_type)]
pub fn cookie_partition_key_collection_from_mojom<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    input: &wire_pk::CookiePartitionKeyCollection,
) -> Option<CookiePartitionKeyCollection> {
    if input.contains_all_partitions {
        return Some(CookiePartitionKeyCollection::contains_all());
    }
    let keys = input
        .keys
        .iter()
        .map(|key| cookie_partition_key_from_mojom(env, key))
        .collect::<Option<std::collections::BTreeSet<_>>>()?;
    Some(CookiePartitionKeyCollection::from_keys(keys))
}

// ---------------------------------------------------------------------------
// Cookie options
// ---------------------------------------------------------------------------

/// `StructTraits<CookieSameSiteContextMetadataDataView, ContextMetadata>::Read`.
/// Both fields are enums that the mojom type has in full, so this cannot fail.
pub fn context_metadata_from_mojom(input: &wire::CookieSameSiteContextMetadata) -> ContextMetadata {
    ContextMetadata {
        cross_site_redirect_downgrade: context_downgrade_type_from_mojom(
            input.cross_site_redirect_downgrade,
        ),
        redirect_type_bug_1221316: context_redirect_type_bug_1221316_from_mojom(
            input.redirect_type_bug_1221316,
        ),
        ..Default::default()
    }
}

/// The getters of `StructTraits<CookieSameSiteContextMetadataDataView, ContextMetadata>`.
pub fn context_metadata_to_mojom(input: &ContextMetadata) -> wire::CookieSameSiteContextMetadata {
    wire::CookieSameSiteContextMetadata {
        cross_site_redirect_downgrade: context_downgrade_type_to_mojom(
            input.cross_site_redirect_downgrade,
        ),
        redirect_type_bug_1221316: context_redirect_type_bug_1221316_to_mojom(
            input.redirect_type_bug_1221316,
        ),
    }
}

/// `StructTraits<CookieSameSiteContextDataView, SameSiteCookieContext>::Read`.
/// False when the schemeful context is more trusting than the context.
pub fn same_site_cookie_context_from_mojom(
    input: &wire::CookieSameSiteContext,
) -> Option<SameSiteCookieContext> {
    let context = context_type_from_mojom(input.context);
    let schemeful_context = context_type_from_mojom(input.schemeful_context);
    if schemeful_context > context {
        return None;
    }
    Some(SameSiteCookieContext::new(
        context,
        schemeful_context,
        context_metadata_from_mojom(&input.metadata),
        context_metadata_from_mojom(&input.schemeful_metadata),
    ))
}

/// The getters of `StructTraits<CookieSameSiteContextDataView, SameSiteCookieContext>`.
pub fn same_site_cookie_context_to_mojom(
    input: &SameSiteCookieContext,
) -> wire::CookieSameSiteContext {
    wire::CookieSameSiteContext {
        context: context_type_to_mojom(input.context),
        schemeful_context: context_type_to_mojom(input.schemeful_context),
        metadata: context_metadata_to_mojom(&input.metadata),
        schemeful_metadata: context_metadata_to_mojom(&input.schemeful_metadata),
    }
}

/// `StructTraits<CookieOptionsDataView, CookieOptions>::Read`.
pub fn cookie_options_from_mojom(input: &wire::CookieOptions) -> Option<CookieOptions> {
    let same_site_cookie_context =
        same_site_cookie_context_from_mojom(&input.same_site_cookie_context)?;
    Some(CookieOptions {
        exclude_httponly: input.exclude_httponly,
        same_site_cookie_context,
        update_access_time: input.update_access_time,
        return_excluded_cookies: input.return_excluded_cookies,
    })
}

/// The getters of `StructTraits<CookieOptionsDataView, CookieOptions>`.
pub fn cookie_options_to_mojom(input: &CookieOptions) -> wire::CookieOptions {
    wire::CookieOptions {
        exclude_httponly: input.exclude_httponly,
        same_site_cookie_context: same_site_cookie_context_to_mojom(
            &input.same_site_cookie_context,
        ),
        update_access_time: input.update_access_time,
        return_excluded_cookies: input.return_excluded_cookies,
    }
}

// ---------------------------------------------------------------------------
// Cookies
// ---------------------------------------------------------------------------

/// The getters of `StructTraits<CanonicalCookieDataView, CanonicalCookie>`.
/// `None` if the partition key has a site that the mojom type cannot carry.
pub fn canonical_cookie_to_mojom(cookie: &CanonicalCookie) -> Option<wire::CanonicalCookie> {
    let partition_key = match cookie.partition_key() {
        None => None,
        Some(key) => Some(cookie_partition_key_to_mojom(key)?),
    };
    Some(wire::CanonicalCookie {
        name: cookie.name().to_owned(),
        value: cookie.value().to_owned(),
        domain: cookie.domain().to_owned(),
        path: cookie.path().to_owned(),
        creation: cookie.creation_date(),
        expiry: cookie.expiry_date(),
        last_access: cookie.last_access_date(),
        last_update: cookie.last_update_date(),
        secure: cookie.secure_attribute(),
        httponly: cookie.is_http_only(),
        site_restrictions: cookie_same_site_to_mojom(cookie.same_site()),
        priority: cookie_priority_to_mojom(cookie.priority()),
        source_scheme: cookie_source_scheme_to_mojom(cookie.source_scheme()),
        partition_key,
        source_port: cookie.source_port(),
        source_type: cookie_source_type_to_mojom(cookie.source_type()),
    })
}

/// `StructTraits<CanonicalCookieDataView, CanonicalCookie>::Read`, through
/// `CanonicalCookie::FromStorage`. `None` if that refuses the cookie.
pub fn canonical_cookie_from_mojom<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    input: wire::CanonicalCookie,
) -> Option<CanonicalCookie> {
    let partition_key = match &input.partition_key {
        None => None,
        Some(key) => Some(cookie_partition_key_from_mojom(env, key)?),
    };
    CanonicalCookie::from_storage(
        env,
        input.name,
        input.value,
        input.domain,
        input.path,
        input.creation,
        input.expiry,
        input.last_access,
        input.last_update,
        input.secure,
        input.httponly,
        cookie_same_site_from_mojom(input.site_restrictions),
        cookie_priority_from_mojom(input.priority),
        partition_key,
        cookie_source_scheme_from_mojom(input.source_scheme),
        input.source_port,
        cookie_source_type_from_mojom(input.source_type),
        CanonicalCookieFromStorageCallSite::CookieManagerMojomTraits,
    )
}

/// The getters of `StructTraits<CookieAndLineWithAccessResultDataView, ...>`.
pub fn cookie_and_line_with_access_result_to_mojom(
    input: &CookieAndLineWithAccessResult,
) -> Option<wire::CookieAndLineWithAccessResult> {
    let cookie = match &input.cookie {
        None => None,
        Some(cookie) => Some(canonical_cookie_to_mojom(cookie)?),
    };
    Some(wire::CookieAndLineWithAccessResult {
        cookie,
        cookie_string: input.cookie_string.clone(),
        access_result: cookie_access_result_to_mojom(&input.access_result),
    })
}

/// `StructTraits<CookieAndLineWithAccessResultDataView, ...>::Read`.
pub fn cookie_and_line_with_access_result_from_mojom<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    input: wire::CookieAndLineWithAccessResult,
) -> Option<CookieAndLineWithAccessResult> {
    let cookie = match input.cookie {
        None => None,
        Some(cookie) => Some(canonical_cookie_from_mojom(env, cookie)?),
    };
    Some(CookieAndLineWithAccessResult {
        cookie,
        cookie_string: input.cookie_string,
        access_result: cookie_access_result_from_mojom(&input.access_result)?,
    })
}

/// The getters of `StructTraits<CookieAccessResultDataView, CookieAccessResult>`.
pub fn cookie_access_result_to_mojom(input: &CookieAccessResult) -> wire::CookieAccessResult {
    wire::CookieAccessResult {
        effective_same_site: cookie_effective_same_site_to_mojom(input.effective_same_site),
        access_semantics: cookie_access_semantics_to_mojom(input.access_semantics),
        scope_semantics: cookie_scope_semantics_to_mojom(input.scope_semantics),
        status: cookie_inclusion_status_to_mojom(&input.status),
        is_allowed_to_access_secure_cookies: input.is_allowed_to_access_secure_cookies,
    }
}

/// `StructTraits<CookieAccessResultDataView, CookieAccessResult>::Read`.
/// `None` if the inclusion status is not valid.
pub fn cookie_access_result_from_mojom(
    input: &wire::CookieAccessResult,
) -> Option<CookieAccessResult> {
    Some(CookieAccessResult {
        effective_same_site: cookie_effective_same_site_from_mojom(input.effective_same_site),
        status: cookie_inclusion_status_from_mojom(&input.status)?,
        access_semantics: cookie_access_semantics_from_mojom(input.access_semantics),
        scope_semantics: cookie_scope_semantics_from_mojom(input.scope_semantics),
        is_allowed_to_access_secure_cookies: input.is_allowed_to_access_secure_cookies,
    })
}

/// The getters of `StructTraits<CookieWithAccessResultDataView, ...>`.
pub fn cookie_with_access_result_to_mojom(
    input: &CookieWithAccessResult,
) -> Option<wire::CookieWithAccessResult> {
    Some(wire::CookieWithAccessResult {
        cookie: canonical_cookie_to_mojom(&input.cookie)?,
        access_result: cookie_access_result_to_mojom(&input.access_result),
    })
}

/// `StructTraits<CookieWithAccessResultDataView, ...>::Read`.
pub fn cookie_with_access_result_from_mojom<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    input: wire::CookieWithAccessResult,
) -> Option<CookieWithAccessResult> {
    Some(CookieWithAccessResult {
        cookie: canonical_cookie_from_mojom(env, input.cookie)?,
        access_result: cookie_access_result_from_mojom(&input.access_result)?,
    })
}

/// The getters of `StructTraits<CookieChangeInfoDataView, CookieChangeInfo>`.
pub fn cookie_change_info_to_mojom(input: &CookieChangeInfo) -> Option<wire::CookieChangeInfo> {
    Some(wire::CookieChangeInfo {
        cookie: canonical_cookie_to_mojom(&input.cookie)?,
        access_result: cookie_access_result_to_mojom(&input.access_result),
        cause: cookie_change_cause_to_mojom(input.cause),
    })
}

/// `StructTraits<CookieChangeInfoDataView, CookieChangeInfo>::Read`.
pub fn cookie_change_info_from_mojom<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    input: wire::CookieChangeInfo,
) -> Option<CookieChangeInfo> {
    let cookie = canonical_cookie_from_mojom(env, input.cookie)?;
    let access_result = cookie_access_result_from_mojom(&input.access_result)?;
    let cause = cookie_change_cause_from_mojom(input.cause);
    Some(CookieChangeInfo::new(cookie, access_result, cause))
}
