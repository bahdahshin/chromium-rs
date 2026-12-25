// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/broken_alternative_services.h` and
//! `net/http/broken_alternative_services.cc`.
//!
//! Differences that come from the C++ runtime:
//! - The C++ class calls its `Delegate` and starts a `base::OneShotTimer`. Here
//!   the timer is not in this crate. [`BrokenAlternativeServices`] reports the
//!   time at which its expiration timer is due, with
//!   [`BrokenAlternativeServices::expiration_timer_due`], and the owner calls
//!   [`BrokenAlternativeServices::on_expiration_timer_fired`] at that time with
//!   the delegate. The delegate is not stored, so the owner can be the delegate.
//! - The clock is a parameter: every call that reads `NowTicks()` takes `now`.
//! - The feature flags are read from the [`FeatureList`] that each call takes,
//!   as the other net crates do.
//! - `base::LRUCache` is the private [`crate::lru_cache::LruCache`].
//! - The C++ broken list is a `std::list` with iterators. Here it is a `Vec`
//!   sorted by expiration, and the map stores the expiration of each entry.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::feature::FeatureList;
use chromium_base::time::{TimeDelta, TimeTicks};
use net_base_s3::features::{
    CLEAR_BROKEN_ALTERNATIVE_SERVICES_ON_DEFAULT_NETWORK_CHANGE,
    INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE,
    INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM, MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE,
    MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM,
};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
#[cfg(test)]
use net_ssl_s1::next_proto::NextProto;

use crate::alternative_service::AlternativeService;
use crate::lru_cache::LruCache;

/// `kDefaultBrokenAlternativeProtocolDelay`.
const DEFAULT_BROKEN_ALTERNATIVE_PROTOCOL_DELAY: TimeDelta = TimeDelta::from_secs(300);
/// `kDefaultMaxBrokenAlternativeProtocolDelay`.
const DEFAULT_MAX_BROKEN_ALTERNATIVE_PROTOCOL_DELAY: TimeDelta = TimeDelta::from_days(2);
/// `kBrokenDelayMaxShift`: the largest shift of the delay, to avoid overflow.
const BROKEN_DELAY_MAX_SHIFT: i32 = 18;
/// `kMinBrokenAlternativeProtocolDelay`.
const MIN_BROKEN_ALTERNATIVE_PROTOCOL_DELAY: TimeDelta = TimeDelta::from_secs(1);

/// `ComputeBrokenAlternativeServiceExpirationDelay`.
fn compute_broken_alternative_service_expiration_delay(
    features: &FeatureList,
    mut broken_count: i32,
    mut initial_delay: TimeDelta,
    max_delay: TimeDelta,
    exponential_backoff_on_initial_delay: bool,
) -> TimeDelta {
    // The C++ DCHECKs `broken_count >= 0`. A negative count is taken as zero.
    if broken_count < 0 {
        broken_count = 0;
    }
    if initial_delay < MIN_BROKEN_ALTERNATIVE_PROTOCOL_DELAY {
        initial_delay = MIN_BROKEN_ALTERNATIVE_PROTOCOL_DELAY;
    }
    if initial_delay > DEFAULT_BROKEN_ALTERNATIVE_PROTOCOL_DELAY {
        initial_delay = DEFAULT_BROKEN_ALTERNATIVE_PROTOCOL_DELAY;
    }
    if broken_count == 0 {
        return initial_delay;
    }
    // Limit broken_count to avoid overflow.
    if broken_count > BROKEN_DELAY_MAX_SHIFT {
        broken_count = BROKEN_DELAY_MAX_SHIFT;
    }
    // If the initial delay flag is on, the first branch is always taken: the
    // other branch goes away when the experiment succeeds.
    let delay = if exponential_backoff_on_initial_delay
        || features.is_enabled(&INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE)
    {
        initial_delay.mul(1i64 << broken_count)
    } else {
        DEFAULT_BROKEN_ALTERNATIVE_PROTOCOL_DELAY.mul(1i64 << (broken_count - 1))
    };
    delay.min(max_delay)
}

/// `net::BrokenAlternativeService`: an alternative service that is broken, and
/// the network anonymization key that it is broken in.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BrokenAlternativeService {
    pub alternative_service: AlternativeService,
    /// The context in which the alternative service is known to be broken.
    /// Used to avoid cross-NetworkAnonymizationKey communication.
    pub network_anonymization_key: NetworkAnonymizationKey,
}

impl BrokenAlternativeService {
    /// If `use_network_anonymization_key` is false, `network_anonymization_key`
    /// is ignored, and an empty key is used instead.
    pub fn new(
        alternative_service: AlternativeService,
        network_anonymization_key: NetworkAnonymizationKey,
        use_network_anonymization_key: bool,
    ) -> Self {
        Self {
            alternative_service,
            network_anonymization_key: if use_network_anonymization_key {
                network_anonymization_key
            } else {
                NetworkAnonymizationKey::default()
            },
        }
    }
}

/// `BrokenAlternativeServiceList`: pairs of a broken service and its expiration,
/// sorted by expiration.
pub type BrokenAlternativeServiceList = Vec<(BrokenAlternativeService, TimeTicks)>;

/// `RecentlyBrokenAlternativeServices`: maps a broken service to how many
/// times it was marked broken, with a fixed maximum size.
#[derive(Debug, Clone)]
pub struct RecentlyBrokenAlternativeServices(LruCache<BrokenAlternativeService, i32>);

impl RecentlyBrokenAlternativeServices {
    /// The C++ constructor. The `int` is converted to `size_t` as in C++.
    pub fn new(max_recently_broken_alternative_service_entries: i32) -> Self {
        Self(LruCache::new(Some(
            max_recently_broken_alternative_service_entries as usize,
        )))
    }
}

impl std::ops::Deref for RecentlyBrokenAlternativeServices {
    type Target = LruCache<BrokenAlternativeService, i32>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for RecentlyBrokenAlternativeServices {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// `BrokenAlternativeServices::AlternativeServiceHash`. The C++ uses
/// `std::hash<std::string>`, which is not specified, so the hash here is
/// another one with the same inputs.
#[derive(Clone, Copy, Debug, Default)]
pub struct AlternativeServiceHash;

impl AlternativeServiceHash {
    /// `operator()`.
    pub fn hash(&self, entry: &AlternativeService) -> usize {
        let host_hash = entry.host.bytes().fold(0usize, |h, b| {
            h.wrapping_mul(31).wrapping_add(usize::from(b))
        });
        (entry.protocol as usize) ^ host_hash ^ usize::from(entry.port)
    }
}

/// `BrokenAlternativeServices::Delegate`: told when the brokenness of an
/// alternative service expires.
pub trait Delegate {
    /// `OnExpireBrokenAlternativeService`: the brokenness of
    /// `expired_alternative_service` in `network_anonymization_key` expired.
    fn on_expire_broken_alternative_service(
        &mut self,
        expired_alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    );
}

/// `net::BrokenAlternativeServices`.
#[derive(Debug)]
pub struct BrokenAlternativeServices {
    /// List of broken services with their expiration, sorted by expiration.
    broken_alternative_service_list: BrokenAlternativeServiceList,
    /// The expiration of each service in `broken_alternative_service_list`.
    broken_alternative_service_map: BTreeMap<BrokenAlternativeService, TimeTicks>,
    /// Services broken on the current default network. Cleared when it changes.
    broken_alternative_services_on_default_network: BTreeSet<BrokenAlternativeService>,
    /// Services mapped to how many times they were marked broken.
    recently_broken_alternative_services: RecentlyBrokenAlternativeServices,
    /// When the expiration timer fires, if it is running.
    expiration_timer_due: Option<TimeTicks>,
    /// Delay for the 1st time an alternative service is marked broken.
    initial_delay: TimeDelta,
    /// Maximum delay for a broken alternative service.
    max_delay: TimeDelta,
    /// If true, the delay is `initial_delay * (1 << broken_count)`. Otherwise
    /// it is `initial_delay`, then 5 minutes, 10 minutes, and so on.
    exponential_backoff_on_initial_delay: bool,
}

impl BrokenAlternativeServices {
    /// The C++ constructor. The delegate is not stored (see the module notes).
    /// The feature flags are read here, as the C++ does.
    pub fn new(
        features: &FeatureList,
        max_recently_broken_alternative_service_entries: i32,
    ) -> Self {
        let initial_delay = if features.is_enabled(&INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE) {
            INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM.get(features)
        } else {
            DEFAULT_BROKEN_ALTERNATIVE_PROTOCOL_DELAY
        };
        let max_delay = if features.is_enabled(&MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE) {
            MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM.get(features)
        } else {
            DEFAULT_MAX_BROKEN_ALTERNATIVE_PROTOCOL_DELAY
        };
        Self {
            broken_alternative_service_list: Vec::new(),
            broken_alternative_service_map: BTreeMap::new(),
            broken_alternative_services_on_default_network: BTreeSet::new(),
            recently_broken_alternative_services: RecentlyBrokenAlternativeServices::new(
                max_recently_broken_alternative_service_entries,
            ),
            expiration_timer_due: None,
            initial_delay,
            max_delay,
            exponential_backoff_on_initial_delay: true,
        }
    }

    /// `Clear()`: marks every service as not broken and not recently broken.
    pub fn clear(&mut self) {
        self.expiration_timer_due = None;
        self.broken_alternative_service_list.clear();
        self.broken_alternative_service_map.clear();
        self.recently_broken_alternative_services.clear();
        self.broken_alternative_services_on_default_network.clear();
    }

    /// `MarkBrokenUntilDefaultNetworkChanges`: broken until the expiration
    /// delay passes, or the default network changes.
    pub fn mark_broken_until_default_network_changes(
        &mut self,
        features: &FeatureList,
        now: TimeTicks,
        broken_alternative_service: &BrokenAlternativeService,
    ) {
        // The brokenness expires on a default network change, or on the timer.
        self.broken_alternative_services_on_default_network
            .insert(broken_alternative_service.clone());
        self.mark_broken_impl(features, now, broken_alternative_service);
    }

    /// `MarkBroken`: broken until the expiration delay passes. The default
    /// network changes do not change this.
    pub fn mark_broken(
        &mut self,
        features: &FeatureList,
        now: TimeTicks,
        broken_alternative_service: &BrokenAlternativeService,
    ) {
        // The brokenness expires on the timer only, not on a network change.
        self.broken_alternative_services_on_default_network
            .remove(broken_alternative_service);
        self.mark_broken_impl(features, now, broken_alternative_service);
    }

    /// `MarkBrokenImpl`.
    fn mark_broken_impl(
        &mut self,
        features: &FeatureList,
        now: TimeTicks,
        broken_alternative_service: &BrokenAlternativeService,
    ) {
        let broken_count = match self
            .recently_broken_alternative_services
            .get(broken_alternative_service)
        {
            None => {
                self.recently_broken_alternative_services
                    .put(broken_alternative_service.clone(), 1);
                0
            }
            Some(count) => {
                let old = *count;
                *count = old.wrapping_add(1);
                old
            }
        };
        let expiration = now
            + compute_broken_alternative_service_expiration_delay(
                features,
                broken_count,
                self.initial_delay,
                self.max_delay,
                self.exponential_backoff_on_initial_delay,
            );
        // Return if the service is already in the expiration list.
        let Some(position) =
            self.add_to_broken_list_and_map(broken_alternative_service, expiration)
        else {
            return;
        };
        // If this is now the first entry, it expires next: schedule its timer.
        if position == 0 {
            self.schedule_broken_alternate_protocol_mappings_expiration(now);
        }
    }

    /// `MarkRecentlyBroken`: recently broken until `confirm` is called.
    pub fn mark_recently_broken(&mut self, broken_alternative_service: &BrokenAlternativeService) {
        if self
            .recently_broken_alternative_services
            .get(broken_alternative_service)
            .is_none()
        {
            self.recently_broken_alternative_services
                .put(broken_alternative_service.clone(), 1);
        }
    }

    /// `IsBroken(broken_alternative_service)`: true if the service is broken.
    pub fn is_broken(&self, broken_alternative_service: &BrokenAlternativeService) -> bool {
        self.broken_alternative_service_map
            .contains_key(broken_alternative_service)
    }

    /// The second `IsBroken` overload: the expiration of the brokenness, or
    /// `None` if the service is not broken. The C++ writes it to an out
    /// parameter.
    pub fn brokenness_expiration(
        &self,
        broken_alternative_service: &BrokenAlternativeService,
    ) -> Option<TimeTicks> {
        self.broken_alternative_service_map
            .get(broken_alternative_service)
            .copied()
    }

    /// `WasRecentlyBroken`: true if the service was marked broken or recently
    /// broken, and `confirm` was not called since (even if its brokenness has
    /// expired). The lookup changes the recency order, as in C++.
    pub fn was_recently_broken(
        &mut self,
        broken_alternative_service: &BrokenAlternativeService,
    ) -> bool {
        let recently = self
            .recently_broken_alternative_services
            .get(broken_alternative_service)
            .is_some();
        recently
            || self
                .broken_alternative_service_map
                .contains_key(broken_alternative_service)
    }

    /// `Confirm`: the service is working.
    pub fn confirm(&mut self, broken_alternative_service: &BrokenAlternativeService) {
        if self
            .broken_alternative_service_map
            .remove(broken_alternative_service)
            .is_some()
        {
            if let Some(index) = self
                .broken_alternative_service_list
                .iter()
                .position(|(service, _)| service == broken_alternative_service)
            {
                self.broken_alternative_service_list.remove(index);
            }
        }
        self.recently_broken_alternative_services
            .erase(broken_alternative_service);
        self.broken_alternative_services_on_default_network
            .remove(broken_alternative_service);
    }

    /// `OnDefaultNetworkChanged`: services broken until the default network
    /// changes are working again. With the
    /// `ClearBrokenAlternativeServicesOnDefaultNetworkChange` feature, every
    /// broken and recently broken service is cleared.
    // The set is ordered by value; `NetworkAnonymizationKey` is never mutated
    // while it is a key, so the `mutable_key_type` lint does not apply.
    #[allow(clippy::mutable_key_type)]
    pub fn on_default_network_changed(&mut self, features: &FeatureList) {
        if features.is_enabled(&CLEAR_BROKEN_ALTERNATIVE_SERVICES_ON_DEFAULT_NETWORK_CHANGE) {
            self.clear();
            return;
        }
        let services = std::mem::take(&mut self.broken_alternative_services_on_default_network);
        for broken_alternative_service in &services {
            self.confirm(broken_alternative_service);
        }
    }

    /// `SetBrokenAndRecentlyBrokenAlternativeServices`. The new broken services
    /// go to the front of the list, and the new recently broken services go to
    /// the front of the recency order. If a service is already stored, the new
    /// expiration or broken count replaces the old one.
    pub fn set_broken_and_recently_broken_alternative_services(
        &mut self,
        now: TimeTicks,
        broken_alternative_service_list: BrokenAlternativeServiceList,
        recently_broken_alternative_services: RecentlyBrokenAlternativeServices,
    ) {
        let next_expiration_before = self
            .broken_alternative_service_list
            .first()
            .map_or(TimeTicks::MAX, |(_, expiration)| *expiration);

        // The C++ swaps the caches, then re-adds the old entries from least to
        // most recent, where they are not already present.
        let mut previous = recently_broken_alternative_services;
        self.recently_broken_alternative_services
            .swap(&mut previous);
        let previous_entries: Vec<(BrokenAlternativeService, i32)> = previous
            .iter_back_to_front()
            .map(|(service, count)| (service.clone(), *count))
            .collect();
        for (service, broken_count) in previous_entries {
            if self
                .recently_broken_alternative_services
                .get(&service)
                .is_none()
            {
                self.recently_broken_alternative_services
                    .put(service, broken_count);
            }
        }

        // Splice the new entries in front of the list.
        let num_broken_alt_svcs_added = broken_alternative_service_list.len();
        let mut combined = broken_alternative_service_list;
        combined.append(&mut self.broken_alternative_service_list);
        self.broken_alternative_service_list = combined;

        // Each new entry gets a map entry. If the service is already in the
        // map, its old list entry is removed, and the map points to the new
        // entry. `cur` is the position of the next new entry in the list.
        // `new_end` is the end of the new entries.
        let mut cur = 0usize;
        let mut new_end = num_broken_alt_svcs_added;
        for _ in 0..num_broken_alt_svcs_added {
            let Some((service, expiration)) =
                self.broken_alternative_service_list.get(cur).cloned()
            else {
                break;
            };
            if self.broken_alternative_service_map.contains_key(&service) {
                // The map entry points to a new entry that was handled already,
                // or to an old one. The new entries from `cur` on are not in
                // the map yet, so a duplicate among them does not count.
                if let Some(existing) = self
                    .broken_alternative_service_list
                    .iter()
                    .enumerate()
                    .position(|(j, (s, _))| (j < cur || j >= new_end) && *s == service)
                {
                    self.broken_alternative_service_list.remove(existing);
                    if existing < cur {
                        cur -= 1;
                        new_end -= 1;
                    }
                }
            }
            self.broken_alternative_service_map
                .insert(service.clone(), expiration);
            if self
                .recently_broken_alternative_services
                .peek(&service)
                .is_none()
            {
                self.recently_broken_alternative_services.put(service, 1);
            }
            cur += 1;
        }

        // Sort by expiration. The sort is stable, as `std::list::sort` is.
        self.broken_alternative_service_list
            .sort_by_key(|lhs| lhs.1);

        let next_expiration_after = self
            .broken_alternative_service_list
            .first()
            .map_or(TimeTicks::MAX, |(_, expiration)| *expiration);
        if next_expiration_after != next_expiration_before {
            self.schedule_broken_alternate_protocol_mappings_expiration(now);
        }
    }

    /// `SetDelayParams`: sets the delay parameters, if they are given. Does
    /// nothing while the `InitialDelayForBrokenAlternativeService` feature is on.
    pub fn set_delay_params(
        &mut self,
        features: &FeatureList,
        initial_delay: Option<TimeDelta>,
        exponential_backoff_on_initial_delay: Option<bool>,
    ) {
        // Overriding is not allowed while the experiment is on.
        if features.is_enabled(&INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE) {
            return;
        }
        if let Some(initial_delay) = initial_delay {
            self.initial_delay = initial_delay;
        }
        if let Some(exponential) = exponential_backoff_on_initial_delay {
            self.exponential_backoff_on_initial_delay = exponential;
        }
    }

    /// `broken_alternative_service_list()`.
    pub fn broken_alternative_service_list(&self) -> &BrokenAlternativeServiceList {
        &self.broken_alternative_service_list
    }

    /// `recently_broken_alternative_services()`.
    pub fn recently_broken_alternative_services(&self) -> &RecentlyBrokenAlternativeServices {
        &self.recently_broken_alternative_services
    }

    /// The time when the expiration timer fires, if it is running. The owner
    /// calls [`Self::on_expiration_timer_fired`] at that time.
    pub fn expiration_timer_due(&self) -> Option<TimeTicks> {
        self.expiration_timer_due
    }

    /// The expiration timer fired: `ExpireBrokenAlternateProtocolMappings`.
    /// Every service whose expiration is not after `now` is removed, and the
    /// delegate is told. The timer is scheduled again for the next one.
    pub fn on_expiration_timer_fired(&mut self, now: TimeTicks, delegate: &mut dyn Delegate) {
        // The one-shot timer is no longer running once it has fired.
        self.expiration_timer_due = None;
        while let Some((service, expiration)) = self.broken_alternative_service_list.first() {
            if now < *expiration {
                break;
            }
            let service = service.clone();
            delegate.on_expire_broken_alternative_service(
                &service.alternative_service,
                &service.network_anonymization_key,
            );
            self.broken_alternative_service_map.remove(&service);
            self.broken_alternative_service_list.remove(0);
        }
        if !self.broken_alternative_service_list.is_empty() {
            self.schedule_broken_alternate_protocol_mappings_expiration(now);
        }
    }

    /// Test hook of `HttpServerPropertiesPeer::AddBrokenAlternativeServiceWithExpirationTime`:
    /// adds the service to the broken list and map with `expiration`, and marks it
    /// recently broken (or counts one more break).
    pub(crate) fn add_broken_alternative_service_with_expiration_time_for_testing(
        &mut self,
        broken_alternative_service: &BrokenAlternativeService,
        expiration: TimeTicks,
    ) {
        let _ = self.add_to_broken_list_and_map(broken_alternative_service, expiration);
        match self
            .recently_broken_alternative_services
            .get(broken_alternative_service)
        {
            Some(count) => *count = count.wrapping_add(1),
            None => {
                self.recently_broken_alternative_services
                    .put(broken_alternative_service.clone(), 1);
            }
        }
    }

    /// `AddToBrokenListAndMap`. Inserts the service after the entries that
    /// expire no later than `expiration`. Returns the position, or `None` if
    /// the service is already in the map.
    fn add_to_broken_list_and_map(
        &mut self,
        broken_alternative_service: &BrokenAlternativeService,
        expiration: TimeTicks,
    ) -> Option<usize> {
        if self
            .broken_alternative_service_map
            .contains_key(broken_alternative_service)
        {
            return None;
        }
        // The list is sorted, so this is the first position after the entries
        // that expire no later than `expiration`.
        let position = self
            .broken_alternative_service_list
            .partition_point(|(_, existing)| *existing <= expiration);
        self.broken_alternative_service_list
            .insert(position, (broken_alternative_service.clone(), expiration));
        self.broken_alternative_service_map
            .insert(broken_alternative_service.clone(), expiration);
        Some(position)
    }

    /// `ScheduleBrokenAlternateProtocolMappingsExpiration`. The C++ DCHECKs
    /// that the list is not empty. Here an empty list schedules nothing.
    fn schedule_broken_alternate_protocol_mappings_expiration(&mut self, now: TimeTicks) {
        let Some((_, next_expiration)) = self.broken_alternative_service_list.first() else {
            return;
        };
        let next_expiration = *next_expiration;
        let delay = if next_expiration > now {
            next_expiration - now
        } else {
            TimeDelta::default()
        };
        // Starting the timer replaces a running one.
        self.expiration_timer_due = Some(now + delay);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defaults of the experiments are on: 10 seconds and 30 minutes. The
    /// tests that check the older 300 seconds and 2 days switch them off.
    fn without_delay_experiments() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, false);
        features.set_enabled(&MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, false);
        features
    }

    #[test]
    fn experiment_defaults_are_ten_seconds_and_thirty_minutes() {
        let features = FeatureList::default();
        let broken = BrokenAlternativeServices::new(&features, 10);
        assert_eq!(TimeDelta::from_secs(10), broken.initial_delay);
        assert_eq!(TimeDelta::from_minutes(30), broken.max_delay);
    }

    #[test]
    fn expiration_delay_doubles_and_is_capped() {
        let features = without_delay_experiments();
        let initial = TimeDelta::from_secs(300);
        let max = TimeDelta::from_days(2);
        let delay = |count| {
            compute_broken_alternative_service_expiration_delay(
                &features, count, initial, max, true,
            )
        };
        assert_eq!(TimeDelta::from_secs(300), delay(0));
        assert_eq!(TimeDelta::from_secs(600), delay(1));
        assert_eq!(TimeDelta::from_secs(1200), delay(2));
        assert_eq!(max, delay(100));
    }

    #[test]
    fn expiration_delay_without_exponential_backoff() {
        let features = without_delay_experiments();
        let initial = TimeDelta::from_secs(300);
        let max = TimeDelta::from_days(2);
        let delay = |count| {
            compute_broken_alternative_service_expiration_delay(
                &features, count, initial, max, false,
            )
        };
        assert_eq!(TimeDelta::from_secs(300), delay(0));
        assert_eq!(TimeDelta::from_secs(300), delay(1));
        assert_eq!(TimeDelta::from_secs(600), delay(2));
        assert_eq!(TimeDelta::from_secs(1200), delay(3));
    }

    #[test]
    fn initial_delay_is_clamped_to_one_second_and_five_minutes() {
        let features = without_delay_experiments();
        let max = TimeDelta::from_days(2);
        assert_eq!(
            TimeDelta::from_secs(1),
            compute_broken_alternative_service_expiration_delay(
                &features,
                0,
                TimeDelta::from_micros(1),
                max,
                true
            )
        );
        assert_eq!(
            TimeDelta::from_secs(300),
            compute_broken_alternative_service_expiration_delay(
                &features,
                0,
                TimeDelta::from_days(1),
                max,
                true
            )
        );
    }

    fn service(host: &str) -> BrokenAlternativeService {
        BrokenAlternativeService::new(
            AlternativeService::new(NextProto::ProtoQUIC, host, 443),
            NetworkAnonymizationKey::default(),
            true,
        )
    }

    fn ticks(secs: i64) -> TimeTicks {
        TimeTicks::default() + TimeDelta::from_secs(secs)
    }

    #[derive(Default)]
    struct Expired(Vec<String>);

    impl Delegate for Expired {
        fn on_expire_broken_alternative_service(
            &mut self,
            expired_alternative_service: &AlternativeService,
            _network_anonymization_key: &NetworkAnonymizationKey,
        ) {
            self.0.push(expired_alternative_service.host.clone());
        }
    }

    #[test]
    fn mark_broken_expires_and_is_recent_until_confirmed() {
        let features = without_delay_experiments();
        let mut broken = BrokenAlternativeServices::new(&features, 10);
        let a = service("a");
        broken.mark_broken(&features, ticks(0), &a);
        assert!(broken.is_broken(&a));
        assert_eq!(Some(ticks(300)), broken.brokenness_expiration(&a));
        assert_eq!(Some(ticks(300)), broken.expiration_timer_due());
        assert!(broken.was_recently_broken(&a));

        let mut expired = Expired::default();
        broken.on_expiration_timer_fired(ticks(299), &mut expired);
        assert!(broken.is_broken(&a));
        assert!(expired.0.is_empty());

        broken.on_expiration_timer_fired(ticks(300), &mut expired);
        assert!(!broken.is_broken(&a));
        assert_eq!(vec!["a".to_string()], expired.0);
        assert_eq!(None, broken.expiration_timer_due());
        // Expired services are still recently broken.
        assert!(broken.was_recently_broken(&a));

        broken.confirm(&a);
        assert!(!broken.was_recently_broken(&a));
    }

    #[test]
    fn a_second_break_keeps_the_first_expiration() {
        let features = without_delay_experiments();
        let mut broken = BrokenAlternativeServices::new(&features, 10);
        let a = service("a");
        broken.mark_broken(&features, ticks(0), &a);
        broken.mark_broken(&features, ticks(0), &a);
        // The second mark finds the service already in the list, so the entry
        // keeps its first expiration.
        assert_eq!(Some(ticks(300)), broken.brokenness_expiration(&a));
        broken.confirm(&a);
        broken.mark_broken(&features, ticks(0), &a);
        assert_eq!(Some(ticks(300)), broken.brokenness_expiration(&a));
    }

    #[test]
    fn list_is_sorted_by_expiration_and_timer_follows_the_first() {
        let features = without_delay_experiments();
        let mut broken = BrokenAlternativeServices::new(&features, 10);
        let a = service("a");
        let b = service("b");
        broken.mark_broken(&features, ticks(100), &a);
        broken.mark_broken(&features, ticks(0), &b);
        let hosts: Vec<_> = broken
            .broken_alternative_service_list()
            .iter()
            .map(|(s, _)| s.alternative_service.host.clone())
            .collect();
        assert_eq!(vec!["b".to_string(), "a".to_string()], hosts);
        assert_eq!(Some(ticks(300)), broken.expiration_timer_due());
    }

    #[test]
    fn default_network_change_clears_only_the_services_broken_until_then() {
        let features = without_delay_experiments();
        let mut broken = BrokenAlternativeServices::new(&features, 10);
        let a = service("a");
        let b = service("b");
        broken.mark_broken_until_default_network_changes(&features, ticks(0), &a);
        broken.mark_broken(&features, ticks(0), &b);
        broken.on_default_network_changed(&features);
        assert!(!broken.is_broken(&a));
        assert!(broken.is_broken(&b));
    }

    #[test]
    fn set_broken_puts_new_entries_first_and_sorts() {
        let features = without_delay_experiments();
        let mut broken = BrokenAlternativeServices::new(&features, 10);
        let a = service("a");
        broken.mark_broken(&features, ticks(0), &a);
        let c = service("c");
        let incoming = vec![(c.clone(), ticks(50))];
        broken.set_broken_and_recently_broken_alternative_services(
            ticks(0),
            incoming,
            RecentlyBrokenAlternativeServices::new(10),
        );
        assert!(broken.is_broken(&c));
        assert_eq!(Some(ticks(50)), broken.brokenness_expiration(&c));
        let hosts: Vec<_> = broken
            .broken_alternative_service_list()
            .iter()
            .map(|(s, _)| s.alternative_service.host.clone())
            .collect();
        assert_eq!(vec!["c".to_string(), "a".to_string()], hosts);
        assert!(broken.was_recently_broken(&c));
    }

    #[test]
    fn set_delay_params_is_ignored_while_the_experiment_is_on() {
        let on = FeatureList::default();
        let mut broken = BrokenAlternativeServices::new(&on, 10);
        broken.set_delay_params(&on, Some(TimeDelta::from_secs(7)), Some(false));
        let a = service("a");
        broken.mark_broken(&on, ticks(0), &a);
        // The experiment is on, so the 10 second default still applies.
        assert_eq!(Some(ticks(10)), broken.brokenness_expiration(&a));
    }

    #[test]
    fn set_delay_params_applies_without_the_experiment() {
        let features = without_delay_experiments();
        let mut broken = BrokenAlternativeServices::new(&features, 10);
        broken.set_delay_params(&features, Some(TimeDelta::from_secs(7)), Some(false));
        let a = service("a");
        broken.mark_broken(&features, ticks(0), &a);
        assert_eq!(Some(ticks(7)), broken.brokenness_expiration(&a));
        broken.confirm(&a);
        broken.mark_broken(&features, ticks(0), &a);
        assert_eq!(Some(ticks(7)), broken.brokenness_expiration(&a));
    }

    #[test]
    fn recently_broken_is_bounded_by_its_size() {
        let features = FeatureList::default();
        let mut broken = BrokenAlternativeServices::new(&features, 1);
        let a = service("a");
        let b = service("b");
        broken.mark_recently_broken(&a);
        broken.mark_recently_broken(&b);
        assert!(!broken
            .recently_broken_alternative_services()
            .contains_key(&a));
        assert!(broken
            .recently_broken_alternative_services()
            .contains_key(&b));
    }
}
