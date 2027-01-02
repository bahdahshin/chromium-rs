// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/storage_key/storage_key.h`, with
//! `third_party/blink/common/storage_key/storage_key.cc`.
//!
//! The C++ class reads three pieces of global state: URL parsing (`GURL`), the
//! public suffix list (`registry_controlled_domain`) and the feature flag
//! `kThirdPartyStoragePartitioning`. Here they are passed in through
//! [`StorageKeyEnv`]. The C++ `CHECK`s and `DCHECK`s are `assert!`s and
//! `debug_assert!`s, and `NOTREACHED()` is `unreachable!`.
//!
//! Serialized keys are byte strings, so [`StorageKey::deserialize`] and
//! [`StorageKey::serialize`] use `&[u8]` and `Vec<u8>`.
//!
//! Differences from the C++:
//! - C++ `operator<=>` and `operator==` compare origin, top-level site, nonce
//!   and ancestor chain bit. The `*_if_third_party_enabled` fields are not
//!   compared, as in C++.
//! - `Origin::GetNonceForSerialization` is private in `url-s3`; the public
//!   `get_nonce_for_testing` returns the same token and is used instead.
//! - `SchemefulSite::registrable_domain_or_host` is private in `net-base-s1`;
//!   its value is the host of `internal_value()`, and that is used instead.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use chromium_base::feature::FeatureList;
use chromium_base::strings::string_to_int;
use chromium_base::token::UnguessableToken;
use chromium_mojom::third_party::blink::public::mojom::storage_key::ancestor_chain_bit::AncestorChainBit;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
use net_base_s3::features::THIRD_PARTY_STORAGE_PARTITIONING;
use net_base_s4::isolation_info::{IsolationInfo, RequestType};
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;

/// The state that the C++ code reads from globals.
///
/// `deps` parses URLs, `graph` is the public suffix list, and `features` holds
/// the feature flags. `IsThirdPartyStoragePartitioningEnabled()` is
/// `features` with [`THIRD_PARTY_STORAGE_PARTITIONING`].
pub struct StorageKeyEnv<'a, D: UrlFunctions> {
    /// URL parsing.
    pub deps: &'a D,
    /// The public suffix list.
    pub graph: &'a dyn SuffixSet,
    /// The feature flags.
    pub features: &'a FeatureList,
}

/// `EncodedAttribute`. The numbers are persisted and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EncodedAttribute {
    TopLevelSite = 0,
    NonceHigh = 1,
    NonceLow = 2,
    AncestorChainBit = 3,
    TopLevelSiteOpaqueNonceHigh = 4,
    TopLevelSiteOpaqueNonceLow = 5,
    TopLevelSiteOpaquePrecursor = 6,
}

impl EncodedAttribute {
    /// `kMaxValue`.
    const MAX_VALUE: u8 = EncodedAttribute::TopLevelSiteOpaquePrecursor as u8;

    fn from_number(number: u8) -> Option<Self> {
        match number {
            0 => Some(Self::TopLevelSite),
            1 => Some(Self::NonceHigh),
            2 => Some(Self::NonceLow),
            3 => Some(Self::AncestorChainBit),
            4 => Some(Self::TopLevelSiteOpaqueNonceHigh),
            5 => Some(Self::TopLevelSiteOpaqueNonceLow),
            6 => Some(Self::TopLevelSiteOpaquePrecursor),
            _ => None,
        }
    }
}

/// `SerializeAttributeSeparator`: "^" followed by the digit of the attribute.
fn serialize_attribute_separator(attribute: EncodedAttribute) -> [u8; 2] {
    [b'^', attribute as u8 + b'0']
}

/// `DeserializeAttributeSeparator`. `separator` is the two bytes at the caret.
/// The digit is read with wrapping subtraction, as the C++ `uint8_t` does.
fn deserialize_attribute_separator(separator: &[u8]) -> Option<EncodedAttribute> {
    let digit = *separator.get(1)?;
    let number = digit.wrapping_sub(b'0');
    if number > EncodedAttribute::MAX_VALUE {
        return None;
    }
    EncodedAttribute::from_number(number)
}

/// `ValidSeparatorWithData`: there are at least two bytes after the caret, and
/// the second of them is not a caret.
fn valid_separator_with_data(input: &[u8], caret: usize) -> bool {
    input.get(caret + 2).is_some_and(|&byte| byte != b'^')
}

/// `find_first_of('^', from)`.
fn find_caret(input: &[u8], from: usize) -> Option<usize> {
    input
        .get(from..)?
        .iter()
        .position(|&byte| byte == b'^')
        .map(|offset| from + offset)
}

/// An origin from `text`, if `text` is exactly the serialization of the origin
/// it parses to, and the origin is not opaque.
fn reversible_origin<D: UrlFunctions>(deps: &D, text: &[u8]) -> Option<Origin> {
    let origin = Origin::create(deps, &GURL::from_bytes(deps, text));
    if origin.opaque() {
        return None;
    }
    let spec_matches = origin.get_url(deps).spec() == text;
    spec_matches.then_some(origin)
}

/// `base::StringToUint64` followed by the check that the digits are exactly the
/// canonical decimal form, so that extra zeros are rejected.
fn parse_canonical_u64(digits: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(digits).ok()?;
    let number: u64 = string_to_int(text)?;
    (number.to_string().as_bytes() == digits).then_some(number)
}

/// `blink::StorageKey`: a key for storage. See the C++ header for the meaning
/// of each field.
#[derive(Clone, Debug)]
pub struct StorageKey {
    origin: Origin,
    top_level_site: SchemefulSite,
    top_level_site_if_third_party_enabled: SchemefulSite,
    nonce: Option<UnguessableToken>,
    ancestor_chain_bit: AncestorChainBit,
    ancestor_chain_bit_if_third_party_enabled: AncestorChainBit,
}

impl Default for StorageKey {
    /// `StorageKey()`: a unique, opaque origin and an opaque top-level site,
    /// with the cross-site ancestor chain bit.
    fn default() -> Self {
        let top_level_site = SchemefulSite::default();
        Self {
            origin: Origin::new(),
            top_level_site_if_third_party_enabled: top_level_site.clone(),
            top_level_site,
            nonce: None,
            ancestor_chain_bit: AncestorChainBit::kCrossSite,
            ancestor_chain_bit_if_third_party_enabled: AncestorChainBit::kCrossSite,
        }
    }
}

impl PartialEq for StorageKey {
    /// `operator==`: origin, top-level site, nonce and ancestor chain bit.
    fn eq(&self, other: &Self) -> bool {
        self.origin == other.origin
            && self.top_level_site == other.top_level_site
            && self.nonce == other.nonce
            && self.ancestor_chain_bit == other.ancestor_chain_bit
    }
}

impl Eq for StorageKey {}

impl Hash for StorageKey {
    /// Hashes the fields that `operator==` compares, so that equal keys hash
    /// the same even when their `_if_third_party_enabled` fields differ.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.origin.hash(state);
        self.top_level_site.hash(state);
        self.nonce.hash(state);
        self.ancestor_chain_bit.hash(state);
    }
}

impl PartialOrd for StorageKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for StorageKey {
    /// `operator<=>`: the same four fields as `operator==`, in that order.
    fn cmp(&self, other: &Self) -> Ordering {
        (
            &self.origin,
            &self.top_level_site,
            &self.nonce,
            self.ancestor_chain_bit,
        )
            .cmp(&(
                &other.origin,
                &other.top_level_site,
                &other.nonce,
                other.ancestor_chain_bit,
            ))
    }
}

impl fmt::Display for StorageKey {
    /// `operator<<`: the debug string. It is for logs only, so invalid UTF-8
    /// is replaced when it is shown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", String::from_utf8_lossy(&self.get_debug_string()))
    }
}

impl StorageKey {
    /// `IsThirdPartyStoragePartitioningEnabled()`.
    pub fn is_third_party_storage_partitioning_enabled(features: &FeatureList) -> bool {
        features.is_enabled(&THIRD_PARTY_STORAGE_PARTITIONING)
    }

    /// The private constructor of the C++ class.
    ///
    /// The `DCHECK(IsValid())` is a `debug_assert!`.
    fn new_internal<D: UrlFunctions>(
        env: &StorageKeyEnv<'_, D>,
        origin: Origin,
        top_level_site: SchemefulSite,
        nonce: Option<UnguessableToken>,
        ancestor_chain_bit: AncestorChainBit,
        third_party_partitioning_allowed: bool,
    ) -> Self {
        let top_level_site_used = if third_party_partitioning_allowed {
            top_level_site.clone()
        } else {
            SchemefulSite::from_origin(env.deps, env.graph, &origin)
        };
        let bit = if third_party_partitioning_allowed {
            ancestor_chain_bit
        } else if nonce.is_some() || origin.opaque() {
            AncestorChainBit::kCrossSite
        } else {
            AncestorChainBit::kSameSite
        };
        let key = Self {
            origin,
            top_level_site: top_level_site_used,
            top_level_site_if_third_party_enabled: top_level_site,
            nonce,
            ancestor_chain_bit: bit,
            ancestor_chain_bit_if_third_party_enabled: ancestor_chain_bit,
        };
        debug_assert!(key.is_valid(env));
        key
    }

    /// `CreateFirstParty`: a first-party key. Use [`Self::create`] where the
    /// context can be third-party.
    pub fn create_first_party<D: UrlFunctions>(
        env: &StorageKeyEnv<'_, D>,
        origin: &Origin,
    ) -> Self {
        let bit = if origin.opaque() {
            AncestorChainBit::kCrossSite
        } else {
            AncestorChainBit::kSameSite
        };
        Self::new_internal(
            env,
            origin.clone(),
            SchemefulSite::from_origin(env.deps, env.graph, origin),
            None,
            bit,
            false,
        )
    }

    /// `CreateWithNonce`: a key for an ephemeral context with a nonce.
    pub fn create_with_nonce<D: UrlFunctions>(
        env: &StorageKeyEnv<'_, D>,
        origin: &Origin,
        nonce: &UnguessableToken,
    ) -> Self {
        Self::new_internal(
            env,
            origin.clone(),
            SchemefulSite::from_origin(env.deps, env.graph, origin),
            Some(*nonce),
            AncestorChainBit::kCrossSite,
            false,
        )
    }

    /// `Create`. The C++ default for `third_party_partitioning_allowed` is
    /// [`Self::is_third_party_storage_partitioning_enabled`]; callers pass it.
    pub fn create<D: UrlFunctions>(
        env: &StorageKeyEnv<'_, D>,
        origin: &Origin,
        top_level_site: &SchemefulSite,
        ancestor_chain_bit: AncestorChainBit,
        third_party_partitioning_allowed: bool,
    ) -> Self {
        Self::new_internal(
            env,
            origin.clone(),
            top_level_site.clone(),
            None,
            ancestor_chain_bit,
            third_party_partitioning_allowed,
        )
    }

    /// `CreateFromOriginAndIsolationInfo`.
    ///
    /// # Panics
    ///
    /// Panics where the C++ `CHECK`s fail: the top frame origin of the isolation
    /// info must be set, and a key of the shared worker partition must have a
    /// null site for cookies. Panics where the C++ `NOTREACHED()`s: the FedCM
    /// and DNS over HTTPS partitions.
    pub fn create_from_origin_and_isolation_info<D: UrlFunctions>(
        env: &StorageKeyEnv<'_, D>,
        origin: &Origin,
        isolation_info: &IsolationInfo,
    ) -> Self {
        match isolation_info.get_network_isolation_partition() {
            NetworkIsolationPartition::General => {}
            NetworkIsolationPartition::SharedWorkerSameSiteCookiesNone => {
                assert!(isolation_info.site_for_cookies().is_null());
            }
            NetworkIsolationPartition::FedCmUncredentialedRequests
            | NetworkIsolationPartition::DnsOverHttps => {
                unreachable!("NOTREACHED: this partition has no storage key")
            }
        }
        if let Some(nonce) = isolation_info.nonce() {
            return Self::create_with_nonce(env, origin, nonce);
        }
        let Some(top_frame_origin) = isolation_info.top_frame_origin() else {
            panic!("CHECK failed: the top frame origin of the isolation info is set");
        };
        let top_level_site = SchemefulSite::from_origin(env.deps, env.graph, top_frame_origin);
        let mut bit = AncestorChainBit::kCrossSite;
        if !origin.opaque()
            && !top_level_site.opaque()
            && top_level_site.is_same_site_with(env.deps, env.graph, origin)
            && !isolation_info.site_for_cookies().is_null()
        {
            bit = AncestorChainBit::kSameSite;
        }
        Self::create(
            env,
            origin,
            &top_level_site,
            bit,
            Self::is_third_party_storage_partitioning_enabled(env.features),
        )
    }

    /// `CreateFromStringForTesting`: a first-party key for the origin `text`.
    pub fn create_from_string_for_testing<D: UrlFunctions>(
        env: &StorageKeyEnv<'_, D>,
        text: &str,
    ) -> Self {
        let origin = Origin::create(env.deps, &GURL::from_bytes(env.deps, text.as_bytes()));
        Self::create_first_party(env, &origin)
    }

    /// `WithOrigin`: a copy updated as though `origin` had been used to build
    /// the key.
    pub fn with_origin<D: UrlFunctions>(
        &self,
        env: &StorageKeyEnv<'_, D>,
        origin: &Origin,
    ) -> Self {
        let mut top_level_site = self.top_level_site.clone();
        let mut top_level_site_if_enabled = self.top_level_site_if_third_party_enabled.clone();
        let mut bit = self.ancestor_chain_bit;
        let mut bit_if_enabled = self.ancestor_chain_bit_if_third_party_enabled;
        if self.nonce.is_some() {
            top_level_site = SchemefulSite::from_origin(env.deps, env.graph, origin);
            top_level_site_if_enabled = top_level_site.clone();
        } else if !self.top_level_site.opaque() {
            if bit == AncestorChainBit::kSameSite
                && !top_level_site.is_same_site_with(env.deps, env.graph, origin)
            {
                bit = AncestorChainBit::kCrossSite;
            }
            if bit_if_enabled == AncestorChainBit::kSameSite
                && !top_level_site_if_enabled.is_same_site_with(env.deps, env.graph, origin)
            {
                bit_if_enabled = AncestorChainBit::kCrossSite;
            }
        }
        let out = Self {
            origin: origin.clone(),
            top_level_site,
            top_level_site_if_third_party_enabled: top_level_site_if_enabled,
            nonce: self.nonce,
            ancestor_chain_bit: bit,
            ancestor_chain_bit_if_third_party_enabled: bit_if_enabled,
        };
        debug_assert!(out.is_valid(env));
        out
    }

    /// `CopyWithForceEnabledThirdPartyStoragePartitioning`.
    pub fn copy_with_force_enabled_third_party_storage_partitioning<D: UrlFunctions>(
        &self,
        env: &StorageKeyEnv<'_, D>,
    ) -> Self {
        let key = Self {
            top_level_site: self.top_level_site_if_third_party_enabled.clone(),
            ancestor_chain_bit: self.ancestor_chain_bit_if_third_party_enabled,
            ..self.clone()
        };
        debug_assert!(key.is_valid(env));
        key
    }

    /// `FromWire`: the key built from the fields, if they form a valid key.
    /// The C++ `bool` and output parameter are an `Option`.
    #[allow(clippy::too_many_arguments)]
    pub fn from_wire<D: UrlFunctions>(
        env: &StorageKeyEnv<'_, D>,
        origin: Origin,
        top_level_site: SchemefulSite,
        top_level_site_if_third_party_enabled: SchemefulSite,
        nonce: Option<UnguessableToken>,
        ancestor_chain_bit: AncestorChainBit,
        ancestor_chain_bit_if_third_party_enabled: AncestorChainBit,
    ) -> Option<Self> {
        let maybe_out = Self {
            origin,
            top_level_site,
            top_level_site_if_third_party_enabled,
            nonce,
            ancestor_chain_bit,
            ancestor_chain_bit_if_third_party_enabled,
        };
        maybe_out.is_valid(env).then_some(maybe_out)
    }

    /// `Deserialize`: the key of a serialized string, if it is well-formed.
    /// This function never asserts.
    pub fn deserialize<D: UrlFunctions>(env: &StorageKeyEnv<'_, D>, input: &[u8]) -> Option<Self> {
        // More than three carets is malformed.
        if input.iter().filter(|&&byte| byte == b'^').count() > 3 {
            return None;
        }
        let pos_first_caret = find_caret(input, 0);
        let pos_second_caret = pos_first_caret.and_then(|pos| find_caret(input, pos + 1));
        let pos_third_caret = pos_second_caret.and_then(|pos| find_caret(input, pos + 1));
        let enabled = Self::is_third_party_storage_partitioning_enabled(env.features);

        let Some(pos_first) = pos_first_caret else {
            // Only the origin is serialized.
            let origin = reversible_origin(env.deps, input)?;
            let top_level_site = SchemefulSite::from_origin(env.deps, env.graph, &origin);
            return Some(Self::new_internal(
                env,
                origin,
                top_level_site,
                None,
                AncestorChainBit::kSameSite,
                false,
            ));
        };
        if !valid_separator_with_data(input, pos_first) {
            return None;
        }
        let first_attribute =
            deserialize_attribute_separator(input.get(pos_first..pos_first + 2)?)?;
        match first_attribute {
            EncodedAttribute::TopLevelSite => {
                // Cross-origin keys cannot be read if partitioning is off.
                if !enabled || pos_second_caret.is_some() {
                    return None;
                }
                let origin = reversible_origin(env.deps, input.get(..pos_first)?)?;
                let top_text = input.get(pos_first + 2..)?;
                let top_level_site = SchemefulSite::from_url(
                    env.deps,
                    env.graph,
                    &GURL::from_bytes(env.deps, top_text),
                );
                if top_level_site.opaque() || top_level_site.serialize() != top_text {
                    return None;
                }
                if origin.opaque()
                    || top_level_site.opaque()
                    || top_level_site.is_same_site_with(env.deps, env.graph, &origin)
                {
                    return None;
                }
                Some(Self::new_internal(
                    env,
                    origin,
                    top_level_site,
                    None,
                    AncestorChainBit::kCrossSite,
                    enabled,
                ))
            }
            EncodedAttribute::AncestorChainBit => {
                // Same-origin cross-site keys cannot be read if partitioning is off.
                if !enabled || pos_second_caret.is_some() {
                    return None;
                }
                let origin = reversible_origin(env.deps, input.get(..pos_first)?)?;
                let raw_bit_text = input.get(pos_first + 2..)?;
                let raw_bit: i32 = string_to_int(std::str::from_utf8(raw_bit_text).ok()?)?;
                // Only 0 and 1 are valid, and no leading zeros or signs.
                if !(0..=1).contains(&raw_bit) || raw_bit_text.len() > 1 {
                    return None;
                }
                let bit = AncestorChainBit::from_i32(raw_bit)?;
                if bit != AncestorChainBit::kCrossSite {
                    return None;
                }
                let top_level_site = SchemefulSite::from_origin(env.deps, env.graph, &origin);
                Some(Self::new_internal(
                    env,
                    origin,
                    top_level_site,
                    None,
                    bit,
                    enabled,
                ))
            }
            EncodedAttribute::NonceHigh => {
                // A nonce has exactly two encoded attributes.
                if pos_third_caret.is_some() {
                    return None;
                }
                let pos_second = pos_second_caret?;
                if !valid_separator_with_data(input, pos_second) {
                    return None;
                }
                let second_attribute =
                    deserialize_attribute_separator(input.get(pos_second..pos_second + 2)?)?;
                if second_attribute != EncodedAttribute::NonceLow {
                    return None;
                }
                let origin = reversible_origin(env.deps, input.get(..pos_first)?)?;
                let nonce_high = parse_canonical_u64(input.get(pos_first + 2..pos_second)?)?;
                let nonce_low = parse_canonical_u64(input.get(pos_second + 2..)?)?;
                let nonce = UnguessableToken::deserialize(nonce_high, nonce_low)?;
                // The partitioning flag does not matter with a nonce.
                let top_level_site = SchemefulSite::from_origin(env.deps, env.graph, &origin);
                Some(Self::new_internal(
                    env,
                    origin,
                    top_level_site,
                    Some(nonce),
                    AncestorChainBit::kCrossSite,
                    false,
                ))
            }
            EncodedAttribute::TopLevelSiteOpaqueNonceHigh => {
                if !enabled {
                    return None;
                }
                let pos_second = pos_second_caret?;
                if !valid_separator_with_data(input, pos_second) {
                    return None;
                }
                let second_attribute =
                    deserialize_attribute_separator(input.get(pos_second..pos_second + 2)?)?;
                if second_attribute != EncodedAttribute::TopLevelSiteOpaqueNonceLow {
                    return None;
                }
                let origin = reversible_origin(env.deps, input.get(..pos_first)?)?;
                let nonce_high = parse_canonical_u64(input.get(pos_first + 2..pos_second)?)?;
                let pos_third = pos_third_caret?;
                if input.len().checked_sub(pos_third)? < 2 {
                    return None;
                }
                let nonce_low = parse_canonical_u64(input.get(pos_second + 2..pos_third)?)?;
                let site_nonce = UnguessableToken::deserialize(nonce_high, nonce_low)?;
                let third_attribute =
                    deserialize_attribute_separator(input.get(pos_third..pos_third + 2)?)?;
                if third_attribute != EncodedAttribute::TopLevelSiteOpaquePrecursor {
                    return None;
                }
                let precursor_text = input.get(pos_third + 2..)?;
                let precursor_url = GURL::from_bytes(env.deps, precursor_text);
                let tuple_precursor = SchemeHostPort::from_gurl(env.deps, &precursor_url);
                if (!precursor_url.is_empty() && !tuple_precursor.is_valid())
                    || tuple_precursor.serialize() != precursor_text
                {
                    return None;
                }
                let site_origin = Origin::create_with_nonce(site_nonce, tuple_precursor);
                let top_level_site = SchemefulSite::from_origin(env.deps, env.graph, &site_origin);
                Some(Self::new_internal(
                    env,
                    origin,
                    top_level_site,
                    None,
                    AncestorChainBit::kCrossSite,
                    enabled,
                ))
            }
            EncodedAttribute::NonceLow
            | EncodedAttribute::TopLevelSiteOpaqueNonceLow
            | EncodedAttribute::TopLevelSiteOpaquePrecursor => None,
        }
    }

    /// `DeserializeForLocalStorage`: a variant of [`Self::deserialize`] for
    /// localStorage only.
    pub fn deserialize_for_local_storage<D: UrlFunctions>(
        env: &StorageKeyEnv<'_, D>,
        input: &[u8],
    ) -> Option<Self> {
        let maybe_origin = Origin::create(env.deps, &GURL::from_bytes(env.deps, input));
        if !maybe_origin.opaque() {
            if maybe_origin.serialize() == input {
                let top_level_site = SchemefulSite::from_origin(env.deps, env.graph, &maybe_origin);
                return Some(Self::new_internal(
                    env,
                    maybe_origin,
                    top_level_site,
                    None,
                    AncestorChainBit::kSameSite,
                    false,
                ));
            } else if maybe_origin.get_url(env.deps).spec() == input {
                return None;
            }
        }
        Self::deserialize(env, input)
    }

    /// `Serialize`.
    ///
    /// # Panics
    ///
    /// Panics if the origin is opaque (the C++ `DCHECK`).
    pub fn serialize<D: UrlFunctions>(&self, env: &StorageKeyEnv<'_, D>) -> Vec<u8> {
        debug_assert!(!self.origin.opaque());
        let origin_spec = self.origin.get_url(env.deps).spec().to_vec();
        if let Some(nonce) = self.nonce {
            let mut out = origin_spec;
            out.extend_from_slice(&serialize_attribute_separator(EncodedAttribute::NonceHigh));
            out.extend_from_slice(nonce.token().high.to_string().as_bytes());
            out.extend_from_slice(&serialize_attribute_separator(EncodedAttribute::NonceLow));
            out.extend_from_slice(nonce.token().low.to_string().as_bytes());
            return out;
        }
        if Self::is_third_party_storage_partitioning_enabled(env.features)
            && self.ancestor_chain_bit == AncestorChainBit::kCrossSite
        {
            let mut out = origin_spec;
            if self.top_level_site.opaque() {
                // The nonce of an opaque site is set for every opaque origin.
                let site_nonce = self
                    .top_level_site
                    .internal_value()
                    .get_nonce_for_testing()
                    .unwrap_or_else(|| panic!("CHECK failed: an opaque origin has a nonce"));
                out.extend_from_slice(&serialize_attribute_separator(
                    EncodedAttribute::TopLevelSiteOpaqueNonceHigh,
                ));
                out.extend_from_slice(site_nonce.token().high.to_string().as_bytes());
                out.extend_from_slice(&serialize_attribute_separator(
                    EncodedAttribute::TopLevelSiteOpaqueNonceLow,
                ));
                out.extend_from_slice(site_nonce.token().low.to_string().as_bytes());
                out.extend_from_slice(&serialize_attribute_separator(
                    EncodedAttribute::TopLevelSiteOpaquePrecursor,
                ));
                out.extend_from_slice(
                    &self
                        .top_level_site
                        .internal_value()
                        .get_tuple_or_precursor_tuple_if_opaque()
                        .serialize(),
                );
            } else if self
                .top_level_site
                .is_same_site_with(env.deps, env.graph, &self.origin)
            {
                out.extend_from_slice(&serialize_attribute_separator(
                    EncodedAttribute::AncestorChainBit,
                ));
                out.extend_from_slice((self.ancestor_chain_bit as i32).to_string().as_bytes());
            } else {
                out.extend_from_slice(&serialize_attribute_separator(
                    EncodedAttribute::TopLevelSite,
                ));
                out.extend_from_slice(&self.top_level_site.serialize());
            }
            return out;
        }
        origin_spec
    }

    /// `SerializeForLocalStorage`: a variant of [`Self::serialize`] for
    /// localStorage only.
    ///
    /// # Panics
    ///
    /// Panics if the origin is opaque (the C++ `DCHECK`).
    pub fn serialize_for_local_storage<D: UrlFunctions>(
        &self,
        env: &StorageKeyEnv<'_, D>,
    ) -> Vec<u8> {
        debug_assert!(!self.origin.opaque());
        if self.is_third_party_context() {
            return self.serialize(env);
        }
        self.origin.serialize()
    }

    /// The origin.
    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// The top-level site.
    pub fn top_level_site(&self) -> &SchemefulSite {
        &self.top_level_site
    }

    /// `ForbidsUnpartitionedStorageAccess`: true if the key has a nonce.
    pub fn forbids_unpartitioned_storage_access(&self) -> bool {
        self.nonce.is_some()
    }

    /// The nonce, if the key has one.
    pub fn nonce(&self) -> Option<&UnguessableToken> {
        self.nonce.as_ref()
    }

    /// The ancestor chain bit.
    pub fn ancestor_chain_bit(&self) -> AncestorChainBit {
        self.ancestor_chain_bit
    }

    /// `GetDebugString`. For logs only.
    pub fn get_debug_string(&self) -> Vec<u8> {
        let mut out = b"{ origin: ".to_vec();
        out.extend_from_slice(&self.origin.get_debug_string(true));
        out.extend_from_slice(b", top-level site: ");
        out.extend_from_slice(&self.top_level_site.serialize());
        out.extend_from_slice(b", nonce: ");
        match self.nonce {
            Some(nonce) => out.extend_from_slice(nonce.to_string().as_bytes()),
            None => out.extend_from_slice(b"<null>"),
        }
        out.extend_from_slice(b", ancestor chain bit: ");
        out.extend_from_slice(if self.ancestor_chain_bit == AncestorChainBit::kSameSite {
            b"Same-Site"
        } else {
            b"Cross-Site"
        });
        out.extend_from_slice(b" }");
        out
    }

    /// `ExactMatchForTesting`: every field matches, including the fields that
    /// are used only when partitioning is enabled.
    pub fn exact_match_for_testing(&self, other: &Self) -> bool {
        self == other
            && self.ancestor_chain_bit_if_third_party_enabled
                == other.ancestor_chain_bit_if_third_party_enabled
            && self.top_level_site_if_third_party_enabled
                == other.top_level_site_if_third_party_enabled
    }

    /// `IsFirstPartyContext`.
    pub fn is_first_party_context(&self) -> bool {
        self.ancestor_chain_bit == AncestorChainBit::kSameSite
    }

    /// `IsThirdPartyContext`.
    pub fn is_third_party_context(&self) -> bool {
        !self.is_first_party_context()
    }

    /// `GetMemoryDumpString`: at most `max_length` bytes. Every byte that is
    /// not an ASCII letter or digit becomes `_`.
    pub fn get_memory_dump_string(&self, max_length: usize) -> Vec<u8> {
        let mut out = self.origin.serialize();
        out.truncate(max_length);
        if max_length > out.len() {
            let site = self.top_level_site.serialize();
            let room = max_length - out.len();
            out.extend_from_slice(&site[..room.min(site.len())]);
        }
        if let Some(nonce) = self.nonce {
            if max_length > out.len() {
                let text = nonce.to_string();
                let room = max_length - out.len();
                out.extend_from_slice(&text.as_bytes()[..room.min(text.len())]);
            }
        }
        if max_length > out.len() {
            let full: &[u8] = if self.ancestor_chain_bit == AncestorChainBit::kSameSite {
                b"Same-Site"
            } else {
                b"Cross-Site"
            };
            let room = max_length - out.len();
            out.extend_from_slice(&full[..room.min(full.len())]);
        }
        for byte in &mut out {
            if !byte.is_ascii_alphanumeric() {
                *byte = b'_';
            }
        }
        out
    }

    /// `ToNetSiteForCookies`: the site for cookies of the frame or worker.
    pub fn to_net_site_for_cookies<D: UrlFunctions>(
        &self,
        env: &StorageKeyEnv<'_, D>,
    ) -> SiteForCookies {
        if self.is_third_party_context() {
            return SiteForCookies::default();
        }
        SiteForCookies::new(env.deps, self.top_level_site.clone())
    }

    /// `ToPartialNetIsolationInfo`. The top frame origin of a first-party key is
    /// the origin, as before storage partitioning.
    pub fn to_partial_net_isolation_info<D: UrlFunctions>(
        &self,
        env: &StorageKeyEnv<'_, D>,
    ) -> IsolationInfo {
        let top_frame_origin = if self.is_first_party_context() {
            self.origin.clone()
        } else {
            Origin::create(env.deps, &self.top_level_site.get_url(env.deps))
        };
        IsolationInfo::create(
            env.deps,
            env.graph,
            RequestType::Other,
            top_frame_origin,
            self.origin.clone(),
            self.to_net_site_for_cookies(env),
            self.nonce,
            NetworkIsolationPartition::General,
            None,
        )
    }

    /// `ShouldSkipKeyDueToPartitioning`: true if the registration key string is
    /// partitioned, but partitioning is off.
    pub fn should_skip_key_due_to_partitioning(
        features: &FeatureList,
        reg_key_string: &[u8],
    ) -> bool {
        if Self::is_third_party_storage_partitioning_enabled(features) {
            return false;
        }
        let Some(pos_first_caret) = find_caret(reg_key_string, 0) else {
            return false;
        };
        if !valid_separator_with_data(reg_key_string, pos_first_caret) {
            return false;
        }
        let Some(separator) = reg_key_string.get(pos_first_caret..pos_first_caret + 2) else {
            return false;
        };
        matches!(
            deserialize_attribute_separator(separator),
            Some(EncodedAttribute::TopLevelSite)
                | Some(EncodedAttribute::AncestorChainBit)
                | Some(EncodedAttribute::TopLevelSiteOpaqueNonceHigh)
        )
    }

    /// `ToCookiePartitionKey`: the cookie partition key of the key. `None` if
    /// cookie partitioning is off.
    pub fn to_cookie_partition_key(&self) -> Option<CookiePartitionKey> {
        let bit = CookiePartitionKey::bool_to_ancestor_chain_bit(self.is_third_party_context());
        CookiePartitionKey::from_storage_key_components(
            self.top_level_site.clone(),
            bit,
            self.nonce,
        )
    }

    /// `MatchesOriginForTrustedStorageDeletion`: for first-party keys the origin
    /// must match, for third-party keys the top-level site must.
    pub fn matches_origin_for_trusted_storage_deletion<D: UrlFunctions>(
        &self,
        env: &StorageKeyEnv<'_, D>,
        origin: &Origin,
    ) -> bool {
        if self.is_first_party_context() {
            self.origin == *origin
        } else {
            self.top_level_site
                .is_same_site_with(env.deps, env.graph, origin)
        }
    }

    /// `MatchesRegistrableDomainForTrustedStorageDeletion`.
    pub fn matches_registrable_domain_for_trusted_storage_deletion(&self, domain: &[u8]) -> bool {
        self.top_level_site.internal_value().host() == domain
    }

    /// `IsValid`: the fields are consistent with each other.
    fn is_valid<D: UrlFunctions>(&self, env: &StorageKeyEnv<'_, D>) -> bool {
        let same_site =
            |site: &SchemefulSite| site.is_same_site_with(env.deps, env.graph, &self.origin);
        if self.origin.opaque() {
            if self.ancestor_chain_bit != AncestorChainBit::kCrossSite {
                return false;
            }
            if self.ancestor_chain_bit_if_third_party_enabled != AncestorChainBit::kCrossSite {
                return false;
            }
        }
        if !self.origin.opaque()
            && (!same_site(&self.top_level_site)
                || self.ancestor_chain_bit != AncestorChainBit::kSameSite)
        {
            if self.top_level_site != self.top_level_site_if_third_party_enabled {
                return false;
            }
            if self.ancestor_chain_bit != self.ancestor_chain_bit_if_third_party_enabled {
                return false;
            }
        }
        if !same_site(&self.top_level_site)
            && self.ancestor_chain_bit != AncestorChainBit::kCrossSite
        {
            return false;
        }
        if !same_site(&self.top_level_site_if_third_party_enabled)
            && self.ancestor_chain_bit_if_third_party_enabled != AncestorChainBit::kCrossSite
        {
            return false;
        }
        if let Some(nonce) = self.nonce {
            if nonce.token().is_zero() {
                return false;
            }
            if !same_site(&self.top_level_site)
                || !same_site(&self.top_level_site_if_third_party_enabled)
            {
                return false;
            }
            if self.ancestor_chain_bit != AncestorChainBit::kCrossSite
                || self.ancestor_chain_bit_if_third_party_enabled != AncestorChainBit::kCrossSite
            {
                return false;
            }
        }
        true
    }
}
