// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/service_worker/service_worker_router_rule_mojom_traits.h`
//! and `third_party/blink/common/service_worker/service_worker_router_rule_mojom_traits.cc`.
//!
//! The generated `blink::mojom::ServiceWorkerRouter*` types are not in
//! `chromium-mojom`, so their shapes are written here as the mirror types
//! `*Data`, with the field names of the mojom file. The conversions to and
//! from `third_party_blink_s1::service_worker_router_rule` are the traits. The
//! Mojo wire encoding is not part of this crate, so a round trip here is a
//! conversion to the mirror type and back.
//!
//! The mojom fields that are not `optional` in the mojom file are not `Option`
//! here, so their `Read` cannot fail. The `Read` functions of the C++ always
//! succeed for a value that was converted from a C++ value.

use chromium_mojom::services::network::public::mojom::fetch_api::{
    RequestDestination, RequestMode,
};
use chromium_mojom::services::network::public::mojom::service_worker_router_info::ServiceWorkerRouterSourceType;
use third_party_blink_s1::safe_url_pattern::SafeUrlPattern;
use third_party_blink_s1::service_worker_router_rule::{
    RunningStatusEnum, ServiceWorkerRouterCacheSource, ServiceWorkerRouterCondition,
    ServiceWorkerRouterFetchEventSource, ServiceWorkerRouterNetworkSource,
    ServiceWorkerRouterNotCondition, ServiceWorkerRouterOrCondition,
    ServiceWorkerRouterRaceNetworkAndCacheSource,
    ServiceWorkerRouterRaceNetworkAndFetchEventSource, ServiceWorkerRouterRequestCondition,
    ServiceWorkerRouterRule, ServiceWorkerRouterRules, ServiceWorkerRouterRunningStatusCondition,
    ServiceWorkerRouterSource,
};

/// `blink::mojom::ServiceWorkerRouterRunningStatusEnum`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunningStatusEnumData {
    Running,
    NotRunning,
}

/// `blink::mojom::ServiceWorkerRouterRunningStatusCondition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunningStatusConditionData {
    pub status: RunningStatusEnumData,
}

/// `blink::mojom::ServiceWorkerRouterRequestCondition`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestConditionData {
    pub method: Option<String>,
    pub mode: Option<RequestMode>,
    pub destination: Option<RequestDestination>,
}

/// `blink::mojom::ServiceWorkerRouterOrCondition`.
#[derive(Clone, Debug, PartialEq)]
pub struct OrConditionData<P> {
    pub conditions: Vec<ConditionData<P>>,
}

/// `blink::mojom::ServiceWorkerRouterNotCondition`. The condition is not
/// optional in the mojom file.
#[derive(Clone, Debug, PartialEq)]
pub struct NotConditionData<P> {
    pub condition: Box<ConditionData<P>>,
}

/// `blink::mojom::ServiceWorkerRouterCondition`: the five members, each of
/// which may be unset.
#[derive(Clone, Debug, PartialEq)]
pub struct ConditionData<P> {
    pub url_pattern: Option<SafeUrlPattern<P>>,
    pub request: Option<RequestConditionData>,
    pub running_status: Option<RunningStatusConditionData>,
    pub or_condition: Option<OrConditionData<P>>,
    pub not_condition: Option<NotConditionData<P>>,
}

/// `blink::mojom::ServiceWorkerRouterCacheSource`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheSourceData {
    pub cache_name: Option<String>,
}

/// `blink::mojom::ServiceWorkerRouterRaceNetworkAndCacheSource`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RaceNetworkAndCacheSourceData {
    pub cache_source: CacheSourceData,
}

/// `blink::mojom::ServiceWorkerRouterSource`, a union. The network and fetch
/// event sources have no data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceData {
    NetworkSource,
    RaceNetworkAndFetchEventSource,
    FetchEventSource,
    CacheSource(CacheSourceData),
    RaceNetworkAndCacheSource(RaceNetworkAndCacheSourceData),
}

/// `blink::mojom::ServiceWorkerRouterRule`.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleData<P> {
    pub condition: ConditionData<P>,
    pub sources: Vec<SourceData>,
}

/// `blink::mojom::ServiceWorkerRouterRules`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RulesData<P> {
    pub rules: Vec<RuleData<P>>,
}

/// `EnumTraits<ServiceWorkerRouterRunningStatusEnum, RunningStatusEnum>::ToMojom`.
pub fn running_status_enum_to_mojom(input: RunningStatusEnum) -> RunningStatusEnumData {
    match input {
        RunningStatusEnum::Running => RunningStatusEnumData::Running,
        RunningStatusEnum::NotRunning => RunningStatusEnumData::NotRunning,
    }
}

/// `EnumTraits<ServiceWorkerRouterRunningStatusEnum, RunningStatusEnum>::FromMojom`.
pub fn running_status_enum_from_mojom(input: RunningStatusEnumData) -> RunningStatusEnum {
    match input {
        RunningStatusEnumData::Running => RunningStatusEnum::Running,
        RunningStatusEnumData::NotRunning => RunningStatusEnum::NotRunning,
    }
}

/// `StructTraits<ServiceWorkerRouterRunningStatusConditionDataView, ...>::status`.
pub fn running_status_condition_to_mojom(
    value: &ServiceWorkerRouterRunningStatusCondition,
) -> RunningStatusConditionData {
    RunningStatusConditionData {
        status: running_status_enum_to_mojom(value.status),
    }
}

/// `StructTraits<ServiceWorkerRouterRunningStatusConditionDataView, ...>::Read`.
pub fn running_status_condition_from_mojom(
    value: &RunningStatusConditionData,
) -> ServiceWorkerRouterRunningStatusCondition {
    ServiceWorkerRouterRunningStatusCondition {
        status: running_status_enum_from_mojom(value.status),
    }
}

/// `StructTraits<ServiceWorkerRouterRequestConditionDataView, ...>`: `method`,
/// `mode` and `destination`.
pub fn request_condition_to_mojom(
    value: &ServiceWorkerRouterRequestCondition,
) -> RequestConditionData {
    RequestConditionData {
        method: value.method.clone(),
        mode: value.mode,
        destination: value.destination,
    }
}

/// `StructTraits<ServiceWorkerRouterRequestConditionDataView, ...>::Read`.
pub fn request_condition_from_mojom(
    value: &RequestConditionData,
) -> ServiceWorkerRouterRequestCondition {
    ServiceWorkerRouterRequestCondition {
        method: value.method.clone(),
        mode: value.mode,
        destination: value.destination,
    }
}

/// `StructTraits<ServiceWorkerRouterConditionDataView, ...>`: the five members.
pub fn condition_to_mojom<P: Clone>(value: &ServiceWorkerRouterCondition<P>) -> ConditionData<P> {
    let (url_pattern, request, running_status, or_condition, not_condition) = value.get();
    ConditionData {
        url_pattern: url_pattern.clone(),
        request: request.as_ref().map(request_condition_to_mojom),
        running_status: running_status
            .as_ref()
            .map(running_status_condition_to_mojom),
        or_condition: or_condition.as_ref().map(|or| OrConditionData {
            conditions: or.conditions.iter().map(condition_to_mojom).collect(),
        }),
        not_condition: not_condition.as_ref().map(|not| NotConditionData {
            condition: Box::new(not_condition_inner_to_mojom(not)),
        }),
    }
}

/// The condition of a `NOT` condition, the `condition()` getter of the C++
/// traits.
///
/// # Panics
///
/// Panics if the `NOT` has no condition, as the C++ `CHECK(data.condition)`
/// does.
fn not_condition_inner_to_mojom<P: Clone>(
    value: &ServiceWorkerRouterNotCondition<P>,
) -> ConditionData<P> {
    let condition = value.condition.as_deref();
    assert!(
        condition.is_some(),
        "CHECK(data.condition): a NOT condition must have a condition"
    );
    match condition {
        Some(condition) => condition_to_mojom(condition),
        None => ConditionData {
            url_pattern: None,
            request: None,
            running_status: None,
            or_condition: None,
            not_condition: None,
        },
    }
}

/// `StructTraits<ServiceWorkerRouterConditionDataView, ...>::Read`.
pub fn condition_from_mojom<P: Clone>(value: &ConditionData<P>) -> ServiceWorkerRouterCondition<P> {
    ServiceWorkerRouterCondition::new(
        value.url_pattern.clone(),
        value.request.as_ref().map(request_condition_from_mojom),
        value
            .running_status
            .as_ref()
            .map(running_status_condition_from_mojom),
        value
            .or_condition
            .as_ref()
            .map(|or| ServiceWorkerRouterOrCondition {
                conditions: or.conditions.iter().map(condition_from_mojom).collect(),
            }),
        value
            .not_condition
            .as_ref()
            .map(|not| ServiceWorkerRouterNotCondition {
                condition: Some(Box::new(condition_from_mojom(&not.condition))),
            }),
    )
}

/// `UnionTraits<ServiceWorkerRouterSourceDataView, ServiceWorkerRouterSource>::GetTag`
/// and the accessors of the members.
///
/// A member that the source does not have is written as the empty member of its
/// type, so that converting never fails.
pub fn source_to_mojom(value: &ServiceWorkerRouterSource) -> SourceData {
    match value.type_ {
        ServiceWorkerRouterSourceType::kNetwork => SourceData::NetworkSource,
        ServiceWorkerRouterSourceType::kRaceNetworkAndFetchEvent => {
            SourceData::RaceNetworkAndFetchEventSource
        }
        ServiceWorkerRouterSourceType::kFetchEvent => SourceData::FetchEventSource,
        ServiceWorkerRouterSourceType::kCache => SourceData::CacheSource(CacheSourceData {
            cache_name: value
                .cache_source
                .as_ref()
                .and_then(|source| source.cache_name.clone()),
        }),
        ServiceWorkerRouterSourceType::kRaceNetworkAndCache => {
            SourceData::RaceNetworkAndCacheSource(RaceNetworkAndCacheSourceData {
                cache_source: CacheSourceData {
                    cache_name: value
                        .race_network_and_cache_source
                        .as_ref()
                        .and_then(|source| source.cache_source.cache_name.clone()),
                },
            })
        }
    }
}

/// `UnionTraits<ServiceWorkerRouterSourceDataView, ServiceWorkerRouterSource>::Read`.
/// The source has only the member of its type.
pub fn source_from_mojom(value: &SourceData) -> ServiceWorkerRouterSource {
    let mut source = ServiceWorkerRouterSource::default();
    match value {
        SourceData::NetworkSource => {
            source.type_ = ServiceWorkerRouterSourceType::kNetwork;
            source.network_source = Some(ServiceWorkerRouterNetworkSource);
        }
        SourceData::RaceNetworkAndFetchEventSource => {
            source.type_ = ServiceWorkerRouterSourceType::kRaceNetworkAndFetchEvent;
            source.race_network_and_fetch_event_source =
                Some(ServiceWorkerRouterRaceNetworkAndFetchEventSource);
        }
        SourceData::FetchEventSource => {
            source.type_ = ServiceWorkerRouterSourceType::kFetchEvent;
            source.fetch_event_source = Some(ServiceWorkerRouterFetchEventSource);
        }
        SourceData::CacheSource(cache) => {
            source.type_ = ServiceWorkerRouterSourceType::kCache;
            source.cache_source = Some(ServiceWorkerRouterCacheSource {
                cache_name: cache.cache_name.clone(),
            });
        }
        SourceData::RaceNetworkAndCacheSource(race) => {
            source.type_ = ServiceWorkerRouterSourceType::kRaceNetworkAndCache;
            source.race_network_and_cache_source =
                Some(ServiceWorkerRouterRaceNetworkAndCacheSource {
                    cache_source: ServiceWorkerRouterCacheSource {
                        cache_name: race.cache_source.cache_name.clone(),
                    },
                });
        }
    }
    source
}

/// `StructTraits<ServiceWorkerRouterRuleDataView, ServiceWorkerRouterRule>`.
pub fn rule_to_mojom<P: Clone>(value: &ServiceWorkerRouterRule<P>) -> RuleData<P> {
    RuleData {
        condition: condition_to_mojom(&value.condition),
        sources: value.sources.iter().map(source_to_mojom).collect(),
    }
}

/// `StructTraits<ServiceWorkerRouterRuleDataView, ServiceWorkerRouterRule>::Read`.
pub fn rule_from_mojom<P: Clone>(value: &RuleData<P>) -> ServiceWorkerRouterRule<P> {
    ServiceWorkerRouterRule {
        condition: condition_from_mojom(&value.condition),
        sources: value.sources.iter().map(source_from_mojom).collect(),
    }
}

/// `StructTraits<ServiceWorkerRouterRulesDataView, ServiceWorkerRouterRules>`.
pub fn rules_to_mojom<P: Clone>(value: &ServiceWorkerRouterRules<P>) -> RulesData<P> {
    RulesData {
        rules: value.rules.iter().map(rule_to_mojom).collect(),
    }
}

/// `StructTraits<ServiceWorkerRouterRulesDataView, ServiceWorkerRouterRules>::Read`.
pub fn rules_from_mojom<P: Clone>(value: &RulesData<P>) -> ServiceWorkerRouterRules<P> {
    ServiceWorkerRouterRules {
        rules: value.rules.iter().map(rule_from_mojom).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The round trip of `rules`, as in `TestRoundTrip` of the C++ test.
    fn round_trip(rules: &ServiceWorkerRouterRules<String>) -> ServiceWorkerRouterRules<String> {
        rules_from_mojom(&rules_to_mojom(rules))
    }

    fn empty_request() -> ServiceWorkerRouterRequestCondition {
        ServiceWorkerRouterRequestCondition {
            method: None,
            mode: None,
            destination: None,
        }
    }

    fn cache_source(cache_name: Option<&str>) -> ServiceWorkerRouterCacheSource {
        ServiceWorkerRouterCacheSource {
            cache_name: cache_name.map(str::to_owned),
        }
    }

    /// `ServiceWorkerRouterRulesTest.EmptyRoundTrip`.
    /// `CHECK(data.condition)`: a NOT condition without its condition cannot
    /// be converted.
    #[test]
    #[should_panic(expected = "a NOT condition must have a condition")]
    fn not_condition_without_condition_panics() {
        let not_condition = ServiceWorkerRouterNotCondition::<String> { condition: None };
        let condition =
            ServiceWorkerRouterCondition::new(None, None, None, None, Some(not_condition));
        let _ = condition_to_mojom(&condition);
    }

    #[test]
    fn empty_round_trip() {
        let rules: ServiceWorkerRouterRules<String> =
            ServiceWorkerRouterRules { rules: Vec::new() };
        assert_eq!(round_trip(&rules), rules);
    }

    /// `ServiceWorkerRouterRulesTest.SimpleRoundTrip`. The C++ test parses
    /// `/test/*` with liburlpattern, which is not in the source tree. Its part
    /// list is written here as the two parts the parser gives: the fixed text
    /// and the wildcard. The round trip compares the same list either way.
    #[test]
    fn simple_round_trip() {
        let url_pattern = SafeUrlPattern {
            pathname: vec!["/test/".to_string(), "*".to_string()],
            ..Default::default()
        };
        let request = ServiceWorkerRouterRequestCondition {
            method: Some("GET".to_string()),
            mode: Some(RequestMode::kNavigate),
            destination: Some(RequestDestination::kDocument),
        };
        let running_status = ServiceWorkerRouterRunningStatusCondition {
            status: RunningStatusEnum::Running,
        };
        let or_condition = ServiceWorkerRouterOrCondition {
            conditions: vec![ServiceWorkerRouterCondition::with_request(empty_request()); 3],
        };
        let not_condition = ServiceWorkerRouterNotCondition {
            condition: Some(Box::new(ServiceWorkerRouterCondition::with_request(
                empty_request(),
            ))),
        };
        let condition = ServiceWorkerRouterCondition::new(
            Some(url_pattern),
            Some(request),
            Some(running_status),
            Some(or_condition),
            Some(not_condition),
        );

        let sources = vec![
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kNetwork,
                network_source: Some(ServiceWorkerRouterNetworkSource),
                ..Default::default()
            },
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kRaceNetworkAndFetchEvent,
                race_network_and_fetch_event_source: Some(
                    ServiceWorkerRouterRaceNetworkAndFetchEventSource,
                ),
                ..Default::default()
            },
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kFetchEvent,
                fetch_event_source: Some(ServiceWorkerRouterFetchEventSource),
                ..Default::default()
            },
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kCache,
                cache_source: Some(cache_source(None)),
                ..Default::default()
            },
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kCache,
                cache_source: Some(cache_source(Some("example cache name"))),
                ..Default::default()
            },
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kRaceNetworkAndCache,
                race_network_and_cache_source: Some(ServiceWorkerRouterRaceNetworkAndCacheSource {
                    cache_source: cache_source(None),
                }),
                ..Default::default()
            },
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kRaceNetworkAndCache,
                race_network_and_cache_source: Some(ServiceWorkerRouterRaceNetworkAndCacheSource {
                    cache_source: cache_source(Some("example cache name")),
                }),
                ..Default::default()
            },
        ];

        let rules = ServiceWorkerRouterRules {
            rules: vec![ServiceWorkerRouterRule { condition, sources }],
        };
        assert_eq!(round_trip(&rules), rules);
    }
}
