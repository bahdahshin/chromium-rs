// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/service_worker/service_worker_router_rule.h`,
//! with the operators of `service_worker_router_rule.cc`.
//!
//! The URL patterns are `SafeUrlPattern<P>`, where `P` is the URL pattern part
//! type (see [`crate::safe_url_pattern`]).

use crate::safe_url_pattern::SafeUrlPattern;
use chromium_mojom::services::network::public::mojom::fetch_api::{
    RequestDestination, RequestMode,
};
use chromium_mojom::services::network::public::mojom::service_worker_router_info::ServiceWorkerRouterSourceType;

/// `kServiceWorkerRouterConditionMaxRecursionDepth`.
pub const SERVICE_WORKER_ROUTER_CONDITION_MAX_RECURSION_DEPTH: usize = 10;
/// `kServiceWorkerMaxRouterSize`.
pub const SERVICE_WORKER_MAX_ROUTER_SIZE: usize = 256;

/// `ServiceWorkerRouterRequestCondition`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceWorkerRouterRequestCondition {
    pub method: Option<String>,
    pub mode: Option<RequestMode>,
    pub destination: Option<RequestDestination>,
}

/// `ServiceWorkerRouterRunningStatusCondition::RunningStatusEnum`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunningStatusEnum {
    Running = 0,
    NotRunning = 1,
}

/// `ServiceWorkerRouterRunningStatusCondition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceWorkerRouterRunningStatusCondition {
    pub status: RunningStatusEnum,
}

/// `ServiceWorkerRouterOrCondition`: matches when one of the conditions does.
#[derive(Clone, Debug, PartialEq)]
pub struct ServiceWorkerRouterOrCondition<P> {
    pub conditions: Vec<ServiceWorkerRouterCondition<P>>,
}

/// `ServiceWorkerRouterNotCondition`: matches when its condition does not.
///
/// Equality is false unless both values have a condition, so two empty not
/// conditions are not equal, as in the C++ `operator==`.
///
/// `Clone::clone` is the C++ copy constructor. `clone_from` is the C++ copy
/// assignment: when the source has no condition, the target keeps its own
/// condition, as `ServiceWorkerRouterNotCondition::operator=` does.
#[derive(Debug)]
pub struct ServiceWorkerRouterNotCondition<P> {
    pub condition: Option<Box<ServiceWorkerRouterCondition<P>>>,
}

impl<P: Clone> Clone for ServiceWorkerRouterNotCondition<P> {
    fn clone(&self) -> Self {
        Self {
            condition: self.condition.clone(),
        }
    }

    fn clone_from(&mut self, other: &Self) {
        if let Some(condition) = &other.condition {
            self.condition = Some(condition.clone());
        }
    }
}

impl<P> Default for ServiceWorkerRouterNotCondition<P> {
    fn default() -> Self {
        Self { condition: None }
    }
}

impl<P: PartialEq> PartialEq for ServiceWorkerRouterNotCondition<P> {
    fn eq(&self, other: &Self) -> bool {
        match (&self.condition, &other.condition) {
            (Some(left), Some(right)) => left == right,
            _ => false,
        }
    }
}

/// `ServiceWorkerRouterCondition`: a router condition, with at most one of its
/// members set in a valid condition.
#[derive(Debug, PartialEq)]
pub struct ServiceWorkerRouterCondition<P> {
    url_pattern: Option<SafeUrlPattern<P>>,
    request: Option<ServiceWorkerRouterRequestCondition>,
    running_status: Option<ServiceWorkerRouterRunningStatusCondition>,
    or_condition: Option<ServiceWorkerRouterOrCondition<P>>,
    not_condition: Option<ServiceWorkerRouterNotCondition<P>>,
}

impl<P: Clone> Clone for ServiceWorkerRouterCondition<P> {
    /// The C++ copy constructor, which copies each member.
    fn clone(&self) -> Self {
        Self {
            url_pattern: self.url_pattern.clone(),
            request: self.request.clone(),
            running_status: self.running_status,
            or_condition: self.or_condition.clone(),
            not_condition: self.not_condition.clone(),
        }
    }

    /// The C++ copy assignment, which is member-wise. Each `std::optional` is
    /// assigned as in C++: when both sides have a value, the value is assigned
    /// with its own `operator=`, which keeps the target's not condition when the
    /// source has none.
    fn clone_from(&mut self, other: &Self) {
        self.url_pattern.clone_from(&other.url_pattern);
        self.request.clone_from(&other.request);
        self.running_status.clone_from(&other.running_status);
        self.or_condition.clone_from(&other.or_condition);
        self.not_condition.clone_from(&other.not_condition);
    }
}

/// `ServiceWorkerRouterCondition::MemberRef`: a mutable reference to each member.
pub type MemberRef<'a, P> = (
    &'a mut Option<SafeUrlPattern<P>>,
    &'a mut Option<ServiceWorkerRouterRequestCondition>,
    &'a mut Option<ServiceWorkerRouterRunningStatusCondition>,
    &'a mut Option<ServiceWorkerRouterOrCondition<P>>,
    &'a mut Option<ServiceWorkerRouterNotCondition<P>>,
);

/// `ServiceWorkerRouterCondition::MemberConstRef`: a reference to each member.
pub type MemberConstRef<'a, P> = (
    &'a Option<SafeUrlPattern<P>>,
    &'a Option<ServiceWorkerRouterRequestCondition>,
    &'a Option<ServiceWorkerRouterRunningStatusCondition>,
    &'a Option<ServiceWorkerRouterOrCondition<P>>,
    &'a Option<ServiceWorkerRouterNotCondition<P>>,
);

impl<P> Default for ServiceWorkerRouterCondition<P> {
    fn default() -> Self {
        Self {
            url_pattern: None,
            request: None,
            running_status: None,
            or_condition: None,
            not_condition: None,
        }
    }
}

impl<P> ServiceWorkerRouterCondition<P> {
    /// `ServiceWorkerRouterCondition(url_pattern, request, running_status,
    /// or_condition, not_condition)`.
    pub fn new(
        url_pattern: Option<SafeUrlPattern<P>>,
        request: Option<ServiceWorkerRouterRequestCondition>,
        running_status: Option<ServiceWorkerRouterRunningStatusCondition>,
        or_condition: Option<ServiceWorkerRouterOrCondition<P>>,
        not_condition: Option<ServiceWorkerRouterNotCondition<P>>,
    ) -> Self {
        Self {
            url_pattern,
            request,
            running_status,
            or_condition,
            not_condition,
        }
    }

    /// `get()`: a reference to each member.
    pub fn get(&self) -> MemberConstRef<'_, P> {
        (
            &self.url_pattern,
            &self.request,
            &self.running_status,
            &self.or_condition,
            &self.not_condition,
        )
    }

    /// `get()` for a mutable condition.
    pub fn get_mut(&mut self) -> MemberRef<'_, P> {
        (
            &mut self.url_pattern,
            &mut self.request,
            &mut self.running_status,
            &mut self.or_condition,
            &mut self.not_condition,
        )
    }

    /// `IsEmpty()`: no member is set.
    pub fn is_empty(&self) -> bool {
        self.url_pattern.is_none()
            && self.request.is_none()
            && self.running_status.is_none()
            && self.or_condition.is_none()
            && self.not_condition.is_none()
    }

    /// `IsOrConditionExclusive()`: the or condition is set only when no other
    /// member is.
    pub fn is_or_condition_exclusive(&self) -> bool {
        self.or_condition.is_some()
            != (self.url_pattern.is_some()
                || self.request.is_some()
                || self.running_status.is_some()
                || self.not_condition.is_some())
    }

    /// `IsNotConditionExclusive()`: the not condition is set only when no other
    /// member is.
    pub fn is_not_condition_exclusive(&self) -> bool {
        self.not_condition.is_some()
            != (self.url_pattern.is_some()
                || self.request.is_some()
                || self.running_status.is_some()
                || self.or_condition.is_some())
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        !self.is_empty() && self.is_or_condition_exclusive() && self.is_not_condition_exclusive()
    }

    /// `WithUrlPattern()`.
    pub fn with_url_pattern(url_pattern: SafeUrlPattern<P>) -> Self {
        Self::new(Some(url_pattern), None, None, None, None)
    }

    /// `WithRequest()`.
    pub fn with_request(request: ServiceWorkerRouterRequestCondition) -> Self {
        Self::new(None, Some(request), None, None, None)
    }

    /// `WithRunningStatus()`.
    pub fn with_running_status(running_status: ServiceWorkerRouterRunningStatusCondition) -> Self {
        Self::new(None, None, Some(running_status), None, None)
    }

    /// `WithOrCondition()`.
    pub fn with_or_condition(or_condition: ServiceWorkerRouterOrCondition<P>) -> Self {
        Self::new(None, None, None, Some(or_condition), None)
    }

    /// `WithNotCondition()`.
    pub fn with_not_condition(not_condition: ServiceWorkerRouterNotCondition<P>) -> Self {
        Self::new(None, None, None, None, Some(not_condition))
    }
}

/// `ServiceWorkerRouterNetworkSource`: the request goes to the network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServiceWorkerRouterNetworkSource;

/// `ServiceWorkerRouterRaceNetworkAndFetchEventSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServiceWorkerRouterRaceNetworkAndFetchEventSource;

/// `ServiceWorkerRouterFetchEventSource`: the fetch event handles the request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServiceWorkerRouterFetchEventSource;

/// `ServiceWorkerRouterCacheSource`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceWorkerRouterCacheSource {
    pub cache_name: Option<String>,
}

/// `ServiceWorkerRouterRaceNetworkAndCacheSource`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceWorkerRouterRaceNetworkAndCacheSource {
    pub cache_source: ServiceWorkerRouterCacheSource,
}

/// `ServiceWorkerRouterSource`: where a matching request is answered from. The
/// member for `type` is the one that counts in equality.
#[derive(Clone, Debug, Default)]
pub struct ServiceWorkerRouterSource {
    pub type_: ServiceWorkerRouterSourceType,
    pub network_source: Option<ServiceWorkerRouterNetworkSource>,
    pub race_network_and_fetch_event_source:
        Option<ServiceWorkerRouterRaceNetworkAndFetchEventSource>,
    pub fetch_event_source: Option<ServiceWorkerRouterFetchEventSource>,
    pub cache_source: Option<ServiceWorkerRouterCacheSource>,
    pub race_network_and_cache_source: Option<ServiceWorkerRouterRaceNetworkAndCacheSource>,
}

impl PartialEq for ServiceWorkerRouterSource {
    /// `ServiceWorkerRouterSource::operator==`: the types must match, and then
    /// only the member of that type is compared.
    fn eq(&self, other: &Self) -> bool {
        if self.type_ != other.type_ {
            return false;
        }
        match self.type_ {
            ServiceWorkerRouterSourceType::kNetwork => self.network_source == other.network_source,
            ServiceWorkerRouterSourceType::kRaceNetworkAndFetchEvent => {
                self.race_network_and_fetch_event_source
                    == other.race_network_and_fetch_event_source
            }
            ServiceWorkerRouterSourceType::kFetchEvent => {
                self.fetch_event_source == other.fetch_event_source
            }
            ServiceWorkerRouterSourceType::kCache => self.cache_source == other.cache_source,
            ServiceWorkerRouterSourceType::kRaceNetworkAndCache => {
                self.race_network_and_cache_source == other.race_network_and_cache_source
            }
        }
    }
}

/// `ServiceWorkerRouterRule`.
#[derive(Clone, Debug, PartialEq)]
pub struct ServiceWorkerRouterRule<P> {
    pub condition: ServiceWorkerRouterCondition<P>,
    pub sources: Vec<ServiceWorkerRouterSource>,
}

/// `ServiceWorkerRouterRules`.
#[derive(Clone, Debug, PartialEq)]
pub struct ServiceWorkerRouterRules<P> {
    pub rules: Vec<ServiceWorkerRouterRule<P>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    type Condition = ServiceWorkerRouterCondition<u8>;

    fn request(method: &str) -> ServiceWorkerRouterRequestCondition {
        ServiceWorkerRouterRequestCondition {
            method: Some(method.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn empty_condition_is_not_valid() {
        let empty = Condition::default();
        assert!(empty.is_empty());
        assert!(!empty.is_valid());
    }

    #[test]
    fn single_member_conditions_are_valid() {
        assert!(Condition::with_request(request("GET")).is_valid());
        assert!(Condition::with_url_pattern(SafeUrlPattern::default()).is_valid());
        let running = ServiceWorkerRouterRunningStatusCondition {
            status: RunningStatusEnum::Running,
        };
        assert!(Condition::with_running_status(running).is_valid());
    }

    #[test]
    fn or_and_not_must_stand_alone() {
        let or = ServiceWorkerRouterOrCondition {
            conditions: vec![Condition::with_request(request("GET"))],
        };
        let or_condition = Condition::with_or_condition(or.clone());
        assert!(or_condition.is_valid());
        let mixed = Condition::new(None, Some(request("GET")), None, Some(or), None);
        assert!(!mixed.is_or_condition_exclusive());
        assert!(!mixed.is_valid());
    }

    #[test]
    fn not_condition_equality_needs_both_values() {
        let empty: ServiceWorkerRouterNotCondition<u8> = ServiceWorkerRouterNotCondition::default();
        assert!(empty != empty.clone());
        let filled = ServiceWorkerRouterNotCondition {
            condition: Some(Box::new(Condition::with_request(request("GET")))),
        };
        assert_eq!(filled, filled.clone());
        assert!(filled != empty);
    }

    #[test]
    fn not_condition_assignment_keeps_target_when_source_is_empty() {
        // `operator=` of the C++ class copies the condition only if the source
        // has one, so an empty source leaves the target as it is.
        let empty: ServiceWorkerRouterNotCondition<u8> = ServiceWorkerRouterNotCondition::default();
        let filled = ServiceWorkerRouterNotCondition {
            condition: Some(Box::new(Condition::with_request(request("GET")))),
        };

        let mut target = filled.clone();
        target.clone_from(&empty);
        assert_eq!(target, filled);

        let mut target = empty.clone();
        target.clone_from(&filled);
        assert_eq!(target, filled);

        // The copy constructor of the C++ class: copying an empty value gives
        // an empty value.
        assert!(empty.clone().condition.is_none());
    }

    #[test]
    fn condition_assignment_is_member_wise_like_the_cpp_copy_assignment() {
        // `ServiceWorkerRouterCondition` has the default copy assignment, which
        // assigns each `std::optional` member. The not condition of the target
        // is kept when the source has an empty not condition inside.
        let filled = ServiceWorkerRouterNotCondition {
            condition: Some(Box::new(Condition::with_request(request("GET")))),
        };
        let empty: ServiceWorkerRouterNotCondition<u8> = ServiceWorkerRouterNotCondition::default();
        let mut target = Condition::with_not_condition(filled.clone());
        let source = Condition::with_not_condition(empty);
        target.clone_from(&source);
        assert_eq!(target, Condition::with_not_condition(filled.clone()));

        // A source without a value for a member resets that member.
        let mut target = Condition::with_not_condition(filled);
        target.clone_from(&Condition::with_request(request("PUT")));
        assert!(target.get().3.is_none());
        assert!(target.get().4.is_none());
        assert_eq!(
            target.get().1.as_ref().and_then(|r| r.method.clone()),
            Some("PUT".to_string())
        );
    }

    #[test]
    fn get_returns_each_member_in_order() {
        let mut condition = Condition::with_request(request("PUT"));
        {
            let (url, req, running, or, not) = condition.get();
            assert!(url.is_none());
            assert_eq!(
                req.as_ref().and_then(|r| r.method.clone()),
                Some("PUT".to_string())
            );
            assert!(running.is_none() && or.is_none() && not.is_none());
        }
        let (_, req, _, _, _) = condition.get_mut();
        *req = None;
        assert!(condition.is_empty());
    }

    #[test]
    fn source_equality_only_compares_the_member_of_its_type() {
        let cache = |name: &str| ServiceWorkerRouterSource {
            type_: ServiceWorkerRouterSourceType::kCache,
            cache_source: Some(ServiceWorkerRouterCacheSource {
                cache_name: Some(name.to_string()),
            }),
            ..Default::default()
        };
        assert_eq!(cache("a"), cache("a"));
        assert_ne!(cache("a"), cache("b"));
        let network = ServiceWorkerRouterSource {
            type_: ServiceWorkerRouterSourceType::kNetwork,
            network_source: Some(ServiceWorkerRouterNetworkSource),
            ..Default::default()
        };
        assert_ne!(cache("a"), network);
    }

    #[test]
    fn constants_match_the_header() {
        assert_eq!(SERVICE_WORKER_ROUTER_CONDITION_MAX_RECURSION_DEPTH, 10);
        assert_eq!(SERVICE_WORKER_MAX_ROUTER_SIZE, 256);
        assert_eq!(RunningStatusEnum::NotRunning as i32, 1);
    }
}
