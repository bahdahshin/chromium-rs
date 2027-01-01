// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/service_worker/service_worker_router_rule_mojom_traits.cc`.
//!
//! The C++ `Read` functions read a generated `DataView` of the mojom message.
//! The generated types are not in `chromium-mojom`, so the mirror types of
//! `third_party_blink_s4::service_worker_router_rule_mojom_traits` stand in for
//! them. Each `read` function fills `out` from its mirror value and returns
//! `true`, as the C++ does. The C++ returns `false` only for a null required
//! member or an unknown union tag. The mirror types have no null required
//! member, and their union is complete, so no read can fail here.
//!
//! The Mojo wire encoding is not part of this port.

use chromium_mojom::services::network::public::mojom::service_worker_router_info::ServiceWorkerRouterSourceType;
use third_party_blink_s1::service_worker_router_rule::{
    ServiceWorkerRouterCacheSource, ServiceWorkerRouterCondition, ServiceWorkerRouterNotCondition,
    ServiceWorkerRouterOrCondition, ServiceWorkerRouterRaceNetworkAndCacheSource,
    ServiceWorkerRouterRequestCondition, ServiceWorkerRouterRule, ServiceWorkerRouterRules,
    ServiceWorkerRouterRunningStatusCondition, ServiceWorkerRouterSource,
};
use third_party_blink_s4::service_worker_router_rule_mojom_traits::{
    condition_from_mojom, request_condition_from_mojom, running_status_condition_from_mojom,
    source_from_mojom, CacheSourceData, ConditionData, NotConditionData, OrConditionData,
    RaceNetworkAndCacheSourceData, RequestConditionData, RuleData, RulesData,
    RunningStatusConditionData, SourceData,
};

/// `ServiceWorkerRouterSourceDataView::Tag`: the member of the union that a
/// source uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceTag {
    NetworkSource,
    RaceNetworkAndFetchEventSource,
    FetchEventSource,
    CacheSource,
    RaceNetworkAndCacheSource,
}

/// `UnionTraits<ServiceWorkerRouterSourceDataView, ServiceWorkerRouterSource>::GetTag`.
pub fn source_get_tag(data: &ServiceWorkerRouterSource) -> SourceTag {
    match data.type_ {
        ServiceWorkerRouterSourceType::kNetwork => SourceTag::NetworkSource,
        ServiceWorkerRouterSourceType::kRaceNetworkAndFetchEvent => {
            SourceTag::RaceNetworkAndFetchEventSource
        }
        ServiceWorkerRouterSourceType::kFetchEvent => SourceTag::FetchEventSource,
        ServiceWorkerRouterSourceType::kCache => SourceTag::CacheSource,
        ServiceWorkerRouterSourceType::kRaceNetworkAndCache => SourceTag::RaceNetworkAndCacheSource,
    }
}

/// `StructTraits<ServiceWorkerRouterRunningStatusConditionDataView, ...>::Read`.
pub fn running_status_condition_read(
    data: &RunningStatusConditionData,
    out: &mut ServiceWorkerRouterRunningStatusCondition,
) -> bool {
    *out = running_status_condition_from_mojom(data);
    true
}

/// `StructTraits<ServiceWorkerRouterOrConditionDataView, ...>::Read`.
pub fn or_condition_read<P: Clone>(
    data: &OrConditionData<P>,
    out: &mut ServiceWorkerRouterOrCondition<P>,
) -> bool {
    out.conditions = data.conditions.iter().map(condition_from_mojom).collect();
    true
}

/// `StructTraits<ServiceWorkerRouterNotConditionDataView, ...>::Read`.
pub fn not_condition_read<P: Clone>(
    data: &NotConditionData<P>,
    out: &mut ServiceWorkerRouterNotCondition<P>,
) -> bool {
    out.condition = Some(Box::new(condition_from_mojom(&data.condition)));
    true
}

/// `StructTraits<ServiceWorkerRouterRequestConditionDataView, ...>::Read`.
pub fn request_condition_read(
    data: &RequestConditionData,
    out: &mut ServiceWorkerRouterRequestCondition,
) -> bool {
    *out = request_condition_from_mojom(data);
    true
}

/// `StructTraits<ServiceWorkerRouterConditionDataView, ...>::Read`. Each member
/// is read into the matching member of `out`, and a member that is not set
/// stays unset.
pub fn condition_read<P: Clone>(
    data: &ConditionData<P>,
    out: &mut ServiceWorkerRouterCondition<P>,
) -> bool {
    *out = condition_from_mojom(data);
    true
}

/// `StructTraits<ServiceWorkerRouterCacheSourceDataView, ...>::Read`.
pub fn cache_source_read(data: &CacheSourceData, out: &mut ServiceWorkerRouterCacheSource) -> bool {
    out.cache_name = data.cache_name.clone();
    true
}

/// `StructTraits<ServiceWorkerRouterRaceNetworkAndCacheSourceDataView, ...>::Read`.
pub fn race_network_and_cache_source_read(
    data: &RaceNetworkAndCacheSourceData,
    out: &mut ServiceWorkerRouterRaceNetworkAndCacheSource,
) -> bool {
    out.cache_source = ServiceWorkerRouterCacheSource {
        cache_name: data.cache_source.cache_name.clone(),
    };
    true
}

/// `UnionTraits<ServiceWorkerRouterSourceDataView, ServiceWorkerRouterSource>::Read`.
/// The union has one member for each source type, so every tag is read.
pub fn source_read(data: &SourceData, out: &mut ServiceWorkerRouterSource) -> bool {
    *out = source_from_mojom(data);
    true
}

/// `StructTraits<ServiceWorkerRouterRuleDataView, ServiceWorkerRouterRule>::Read`.
pub fn rule_read<P: Clone>(data: &RuleData<P>, out: &mut ServiceWorkerRouterRule<P>) -> bool {
    out.condition = condition_from_mojom(&data.condition);
    out.sources = data.sources.iter().map(source_from_mojom).collect();
    true
}

/// `StructTraits<ServiceWorkerRouterRulesDataView, ServiceWorkerRouterRules>::Read`.
pub fn rules_read<P: Clone>(data: &RulesData<P>, out: &mut ServiceWorkerRouterRules<P>) -> bool {
    let mut rules = Vec::with_capacity(data.rules.len());
    for rule in &data.rules {
        rules.push(ServiceWorkerRouterRule {
            condition: condition_from_mojom(&rule.condition),
            sources: rule.sources.iter().map(source_from_mojom).collect(),
        });
    }
    out.rules = rules;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use third_party_blink_s1::safe_url_pattern::SafeUrlPattern;
    use third_party_blink_s1::service_worker_router_rule::{
        RunningStatusEnum, ServiceWorkerRouterFetchEventSource, ServiceWorkerRouterNetworkSource,
        ServiceWorkerRouterRaceNetworkAndFetchEventSource,
    };
    use third_party_blink_s4::service_worker_router_rule_mojom_traits::{
        rules_to_mojom, source_to_mojom,
    };

    /// `TestRoundTrip`: the mirror of `rules` is read back into a new value.
    fn round_trip(rules: &ServiceWorkerRouterRules<String>) -> ServiceWorkerRouterRules<String> {
        let mut result = ServiceWorkerRouterRules { rules: Vec::new() };
        assert!(rules_read(&rules_to_mojom(rules), &mut result));
        result
    }

    /// `ServiceWorkerRouterRulesTest.EmptyRoundTrip`.
    #[test]
    fn empty_round_trip() {
        let rules = ServiceWorkerRouterRules::<String> { rules: Vec::new() };
        assert_eq!(round_trip(&rules), rules);
    }

    /// `ServiceWorkerRouterRulesTest.SimpleRoundTrip`. The C++ test parses
    /// `/test/*` with liburlpattern, which is not in the source tree. Its part
    /// list is written here by hand, as the two parts `/test/` and `*`. This is
    /// not the output of that parser.
    #[test]
    fn simple_round_trip() {
        let url_pattern = SafeUrlPattern {
            pathname: vec!["/test/".to_string(), "*".to_string()],
            ..Default::default()
        };
        let request = ServiceWorkerRouterRequestCondition {
            method: Some("GET".to_string()),
            mode: Some(chromium_mojom::services::network::public::mojom::fetch_api::RequestMode::kNavigate),
            destination: Some(
                chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination::kDocument,
            ),
        };
        let or_condition = ServiceWorkerRouterOrCondition {
            conditions: vec![
                ServiceWorkerRouterCondition::with_request(
                    ServiceWorkerRouterRequestCondition {
                        method: None,
                        mode: None,
                        destination: None,
                    }
                );
                3
            ],
        };
        let not_condition = ServiceWorkerRouterNotCondition {
            condition: Some(Box::new(ServiceWorkerRouterCondition::with_request(
                ServiceWorkerRouterRequestCondition {
                    method: None,
                    mode: None,
                    destination: None,
                },
            ))),
        };
        let condition = ServiceWorkerRouterCondition::new(
            Some(url_pattern),
            Some(request),
            Some(ServiceWorkerRouterRunningStatusCondition {
                status: RunningStatusEnum::Running,
            }),
            Some(or_condition),
            Some(not_condition),
        );
        let source = |type_, network: bool| ServiceWorkerRouterSource {
            type_,
            network_source: network.then_some(ServiceWorkerRouterNetworkSource),
            ..Default::default()
        };
        let sources = vec![
            source(ServiceWorkerRouterSourceType::kNetwork, true),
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
                cache_source: Some(ServiceWorkerRouterCacheSource { cache_name: None }),
                ..Default::default()
            },
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kCache,
                cache_source: Some(ServiceWorkerRouterCacheSource {
                    cache_name: Some("example cache name".to_string()),
                }),
                ..Default::default()
            },
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kRaceNetworkAndCache,
                race_network_and_cache_source: Some(ServiceWorkerRouterRaceNetworkAndCacheSource {
                    cache_source: ServiceWorkerRouterCacheSource { cache_name: None },
                }),
                ..Default::default()
            },
            ServiceWorkerRouterSource {
                type_: ServiceWorkerRouterSourceType::kRaceNetworkAndCache,
                race_network_and_cache_source: Some(ServiceWorkerRouterRaceNetworkAndCacheSource {
                    cache_source: ServiceWorkerRouterCacheSource {
                        cache_name: Some("example cache name".to_string()),
                    },
                }),
                ..Default::default()
            },
        ];
        let rules = ServiceWorkerRouterRules {
            rules: vec![ServiceWorkerRouterRule { condition, sources }],
        };
        assert_eq!(round_trip(&rules), rules);
    }

    /// Each source keeps its tag through the mirror, and the tag matches the type.
    #[test]
    fn source_tags_follow_the_type() {
        for (type_, tag) in [
            (
                ServiceWorkerRouterSourceType::kNetwork,
                SourceTag::NetworkSource,
            ),
            (
                ServiceWorkerRouterSourceType::kRaceNetworkAndFetchEvent,
                SourceTag::RaceNetworkAndFetchEventSource,
            ),
            (
                ServiceWorkerRouterSourceType::kFetchEvent,
                SourceTag::FetchEventSource,
            ),
            (
                ServiceWorkerRouterSourceType::kCache,
                SourceTag::CacheSource,
            ),
            (
                ServiceWorkerRouterSourceType::kRaceNetworkAndCache,
                SourceTag::RaceNetworkAndCacheSource,
            ),
        ] {
            let source = ServiceWorkerRouterSource {
                type_,
                ..Default::default()
            };
            assert_eq!(tag, source_get_tag(&source));
            let mut read = ServiceWorkerRouterSource::default();
            assert!(source_read(&source_to_mojom(&source), &mut read));
            assert_eq!(type_, read.type_);
            assert_eq!(tag, source_get_tag(&read));
        }
    }

    #[test]
    fn cache_source_read_copies_the_name() {
        let mut out = ServiceWorkerRouterCacheSource { cache_name: None };
        let data = CacheSourceData {
            cache_name: Some("example cache name".to_string()),
        };
        assert!(cache_source_read(&data, &mut out));
        assert_eq!(out.cache_name.as_deref(), Some("example cache name"));
    }
}
