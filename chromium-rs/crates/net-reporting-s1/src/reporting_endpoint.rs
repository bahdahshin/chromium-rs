// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/reporting/reporting_endpoint.h` and `.cc`.

use std::fmt;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::UnguessableToken;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::reporting_target_type::ReportingTargetType;

/// Identifies an endpoint group.
///
/// The fields are in the same order as in C++, so the derived ordering is the
/// ordering of `std::tie(reporting_source, network_anonymization_key, origin,
/// group_name, target_type)` that `operator<` uses.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReportingEndpointGroupKey {
    /// Source token for the document or worker which configured this endpoint,
    /// if this was configured with the Reporting-Endpoints header. `None` for
    /// groups set with the Report-To header and for enterprise groups.
    pub reporting_source: Option<UnguessableToken>,
    /// The NetworkAnonymizationKey the group is scoped to.
    pub network_anonymization_key: NetworkAnonymizationKey,
    /// Origin that configured this endpoint group. `None` for enterprise
    /// endpoint groups.
    pub origin: Option<Origin>,
    /// Name of the endpoint group (defaults to "default" during header parsing).
    pub group_name: String,
    /// Distinguishes web developer and enterprise entities.
    pub target_type: ReportingTargetType,
}

impl Default for ReportingEndpointGroupKey {
    /// The default ReportingEndpointGroupKey.
    fn default() -> Self {
        Self {
            reporting_source: None,
            network_anonymization_key: NetworkAnonymizationKey::default(),
            origin: None,
            group_name: String::new(),
            target_type: ReportingTargetType::Developer,
        }
    }
}

impl ReportingEndpointGroupKey {
    /// Constructs a ReportingEndpointGroupKey with a null `reporting_source`.
    ///
    /// The C++ DCHECKs are `debug_assert!`s: a developer key has an origin and
    /// an enterprise key has none.
    pub fn new(
        network_anonymization_key: NetworkAnonymizationKey,
        origin: Option<Origin>,
        group_name: &str,
        target_type: ReportingTargetType,
    ) -> Self {
        Self::new_with_source(
            network_anonymization_key,
            None,
            origin,
            group_name,
            target_type,
        )
    }

    /// Constructs a ReportingEndpointGroupKey with the given parameters.
    ///
    /// A C++ `reporting_source` must not be empty. An `UnguessableToken` in
    /// Rust is never empty, so that check is not needed here.
    pub fn new_with_source(
        network_anonymization_key: NetworkAnonymizationKey,
        reporting_source: Option<UnguessableToken>,
        origin: Option<Origin>,
        group_name: &str,
        target_type: ReportingTargetType,
    ) -> Self {
        debug_assert!(origin.is_some() == (target_type == ReportingTargetType::Developer));
        Self {
            reporting_source,
            network_anonymization_key,
            origin,
            group_name: group_name.to_string(),
            target_type,
        }
    }

    /// Constructs a ReportingEndpointGroupKey with the given `reporting_source`
    /// and all other members from `other`.
    pub fn from_other_with_source(
        other: &Self,
        reporting_source: Option<UnguessableToken>,
    ) -> Self {
        Self::new_with_source(
            other.network_anonymization_key.clone(),
            reporting_source,
            other.origin.clone(),
            &other.group_name,
            other.target_type,
        )
    }

    /// True if this endpoint "group" is actually being used to represent a
    /// single V1 document endpoint.
    pub fn is_document_endpoint(&self) -> bool {
        self.reporting_source.is_some()
    }

    /// True if this endpoint "group" is set by the enterprise policy.
    pub fn is_enterprise_endpoint(&self) -> bool {
        self.target_type == ReportingTargetType::Enterprise
    }
}

/// `ReportingEndpointGroupKey::ToString`.
impl fmt::Display for ReportingEndpointGroupKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let source = match self.reporting_source {
            Some(token) => token.to_string(),
            None => "null".to_string(),
        };
        let origin = match &self.origin {
            Some(origin) => String::from_utf8_lossy(&origin.serialize()).into_owned(),
            None => "null".to_string(),
        };
        let target_type = match self.target_type {
            ReportingTargetType::Developer => "developer",
            ReportingTargetType::Enterprise => "enterprise",
        };
        write!(
            f,
            "Source: {source}; NAK: {}; Origin: {origin}; Group name: {}; Target type: {target_type}",
            self.network_anonymization_key.to_debug_string(),
            self.group_name,
        )
    }
}

/// The configuration by an origin to use an endpoint for report delivery.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportingEndpoint {
    /// Identifies the endpoint group to which this endpoint belongs.
    pub group_key: ReportingEndpointGroupKey,
    /// URL, priority, and weight of the endpoint.
    pub info: EndpointInfo,
    /// Information about the number of deliveries that we have attempted for
    /// this endpoint. Not persisted across restarts.
    pub stats: Statistics,
}

impl Default for ReportingEndpoint {
    /// Constructs an invalid ReportingEndpoint.
    fn default() -> Self {
        Self {
            group_key: ReportingEndpointGroupKey::default(),
            info: EndpointInfo::default(),
            stats: Statistics::default(),
        }
    }
}

impl ReportingEndpoint {
    /// `ReportingEndpoint(const ReportingEndpointGroupKey& group, const
    /// EndpointInfo& info)`.
    pub fn new(group: ReportingEndpointGroupKey, info: EndpointInfo) -> Self {
        debug_assert!(0 <= info.weight);
        debug_assert!(0 <= info.priority);
        Self {
            group_key: group,
            info,
            stats: Statistics::default(),
        }
    }

    /// Whether the endpoint URL is valid. This is also the explicit `bool`
    /// conversion of the C++ class.
    pub fn is_valid(&self) -> bool {
        self.info.url.is_valid()
    }
}

/// Endpoint information from a Report-To or Reporting-Endpoints header.
#[derive(Clone, Debug, PartialEq)]
pub struct EndpointInfo {
    /// The endpoint to which reports may be delivered. Origins may configure
    /// many.
    pub url: GURL,
    /// Priority when multiple endpoints are configured for an origin; endpoints
    /// with numerically lower priorities are used first.
    pub priority: i32,
    /// Weight when multiple endpoints are configured for an origin with the same
    /// priority; among those with the same priority, each endpoint has a chance
    /// of being chosen that is proportional to its weight.
    pub weight: i32,
}

impl EndpointInfo {
    /// `kDefaultPriority`.
    pub const DEFAULT_PRIORITY: i32 = 1;
    /// `kDefaultWeight`.
    pub const DEFAULT_WEIGHT: i32 = 1;
}

impl Default for EndpointInfo {
    fn default() -> Self {
        Self {
            url: GURL::default(),
            priority: Self::DEFAULT_PRIORITY,
            weight: Self::DEFAULT_WEIGHT,
        }
    }
}

/// Delivery counters of one endpoint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    /// The number of attempted uploads that we have made for this endpoint.
    pub attempted_uploads: i32,
    /// The number of uploads that have succeeded for this endpoint.
    pub successful_uploads: i32,
    /// The number of individual reports that we have attempted to upload for
    /// this endpoint. Failed uploads count a report once for each attempt.
    pub attempted_reports: i32,
    /// The number of individual reports that we have successfully uploaded for
    /// this endpoint.
    pub successful_reports: i32,
}

/// Marks whether a given endpoint group is configured to include its origin's
/// subdomains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginSubdomains {
    /// `EXCLUDE`, also the default.
    Exclude,
    /// `INCLUDE`.
    Include,
}

impl Default for OriginSubdomains {
    /// `DEFAULT = EXCLUDE`.
    fn default() -> Self {
        Self::Exclude
    }
}

/// An endpoint group set by an origin via the Report-To header.
#[derive(Clone, Debug, Default)]
pub struct ReportingEndpointGroup {
    /// Origin and group name.
    pub group_key: ReportingEndpointGroupKey,
    /// Whether this group applies to subdomains of its origin.
    pub include_subdomains: OriginSubdomains,
    /// Time for which the endpoint group remains valid after it is set.
    pub ttl: TimeDelta,
    /// Endpoints in this group.
    pub endpoints: Vec<EndpointInfo>,
}

/// Representation of an endpoint group used for in-memory and persistent
/// storage.
#[derive(Clone, Debug, PartialEq)]
pub struct CachedReportingEndpointGroup {
    /// Origin and group name.
    pub group_key: ReportingEndpointGroupKey,
    /// Whether this group applies to subdomains of `group_key.origin`.
    pub include_subdomains: OriginSubdomains,
    /// When this group's max_age expires.
    pub expires: Time,
    /// Last time that this group was accessed for a delivery or updated via a
    /// new header.
    pub last_used: Time,
}

impl CachedReportingEndpointGroup {
    /// `CachedReportingEndpointGroup(group_key, include_subdomains, expires,
    /// last_used)`.
    pub fn new(
        group_key: ReportingEndpointGroupKey,
        include_subdomains: OriginSubdomains,
        expires: Time,
        last_used: Time,
    ) -> Self {
        Self {
            group_key,
            include_subdomains,
            expires,
            last_used,
        }
    }

    /// `CachedReportingEndpointGroup(endpoint_group, now)`: `now` is the time at
    /// which the header was processed.
    ///
    /// Do not cache V1 document endpoints. This is only for V0 endpoint groups.
    pub fn from_endpoint_group(endpoint_group: &ReportingEndpointGroup, now: Time) -> Self {
        debug_assert!(!endpoint_group.group_key.is_document_endpoint());
        Self::new(
            endpoint_group.group_key.clone(),
            endpoint_group.include_subdomains,
            now + endpoint_group.ttl,
            now,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;
    use std::cell::Cell;
    use url_parse_s1::gurl;

    fn origin(spec: &str) -> Origin {
        Origin::create(&url_parse_s1::Url::default(), &gurl(spec))
    }

    fn token(seed: u64) -> UnguessableToken {
        UnguessableToken::create(&TestRandom(Cell::new(seed)))
    }

    #[test]
    fn group_key_default_is_developer_without_origin() {
        let key = ReportingEndpointGroupKey::default();
        assert_eq!(key.reporting_source, None);
        assert_eq!(key.origin, None);
        assert_eq!(key.group_name, "");
        assert_eq!(key.target_type, ReportingTargetType::Developer);
        assert!(!key.is_document_endpoint());
        assert!(!key.is_enterprise_endpoint());
    }

    #[test]
    fn group_key_null_source_sorts_before_a_source() {
        let nak = NetworkAnonymizationKey::default();
        let plain = ReportingEndpointGroupKey::new(
            nak.clone(),
            Some(origin("https://example.com/")),
            "default",
            ReportingTargetType::Developer,
        );
        let sourced = ReportingEndpointGroupKey::new_with_source(
            nak,
            Some(token(1)),
            Some(origin("https://example.com/")),
            "default",
            ReportingTargetType::Developer,
        );
        assert!(plain < sourced);
        assert!(sourced > plain);
        assert!(sourced.is_document_endpoint());
        assert!(!plain.is_document_endpoint());
    }

    #[test]
    fn group_key_to_string_matches_cpp_format() {
        let key = ReportingEndpointGroupKey::new(
            NetworkAnonymizationKey::default(),
            Some(origin("https://example.com/")),
            "default",
            ReportingTargetType::Developer,
        );
        let expected = format!(
            "Source: null; NAK: {}; Origin: https://example.com; Group name: default; Target type: developer",
            NetworkAnonymizationKey::default().to_debug_string()
        );
        assert_eq!(key.to_string(), expected);
    }

    #[test]
    fn enterprise_key_has_no_origin_and_says_enterprise() {
        let key = ReportingEndpointGroupKey::new(
            NetworkAnonymizationKey::default(),
            None,
            "enterprise",
            ReportingTargetType::Enterprise,
        );
        assert!(key.is_enterprise_endpoint());
        assert!(key
            .to_string()
            .ends_with("Group name: enterprise; Target type: enterprise"));
    }

    #[test]
    fn from_other_with_source_keeps_other_members() {
        let other = ReportingEndpointGroupKey::new(
            NetworkAnonymizationKey::default(),
            Some(origin("https://example.com/")),
            "group",
            ReportingTargetType::Developer,
        );
        let sourced = ReportingEndpointGroupKey::from_other_with_source(&other, Some(token(7)));
        assert_eq!(sourced.reporting_source, Some(token(7)));
        assert_eq!(sourced.origin, other.origin);
        assert_eq!(sourced.group_name, "group");
        let unsourced = ReportingEndpointGroupKey::from_other_with_source(&sourced, None);
        assert_eq!(unsourced, other);
    }

    #[test]
    fn default_endpoint_is_invalid_with_default_priority_and_weight() {
        let endpoint = ReportingEndpoint::default();
        assert!(!endpoint.is_valid());
        assert_eq!(endpoint.info.priority, 1);
        assert_eq!(endpoint.info.weight, 1);
        assert_eq!(endpoint.stats, Statistics::default());
    }

    #[test]
    fn endpoint_with_url_is_valid() {
        let info = EndpointInfo {
            url: gurl("https://report.example.com/upload"),
            ..EndpointInfo::default()
        };
        let endpoint = ReportingEndpoint::new(ReportingEndpointGroupKey::default(), info);
        assert!(endpoint.is_valid());
    }

    #[test]
    fn default_origin_subdomains_is_exclude() {
        assert_eq!(OriginSubdomains::default(), OriginSubdomains::Exclude);
    }

    #[test]
    fn cached_group_expires_after_ttl_and_is_used_now() {
        let now = Time::from_time_t(1_000_000);
        let group = ReportingEndpointGroup {
            group_key: ReportingEndpointGroupKey::new(
                NetworkAnonymizationKey::default(),
                Some(origin("https://example.com/")),
                "default",
                ReportingTargetType::Developer,
            ),
            include_subdomains: OriginSubdomains::Include,
            ttl: TimeDelta::from_secs(60),
            endpoints: Vec::new(),
        };
        let cached = CachedReportingEndpointGroup::from_endpoint_group(&group, now);
        assert_eq!(cached.expires, now + TimeDelta::from_secs(60));
        assert_eq!(cached.last_used, now);
        assert_eq!(cached.include_subdomains, OriginSubdomains::Include);
        assert_eq!(cached.group_key, group.group_key);
    }
}
