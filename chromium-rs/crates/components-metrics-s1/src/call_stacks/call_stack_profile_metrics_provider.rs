// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/call_stacks/call_stack_profile_metrics_provider.{h,cc}`.
//!
//! The C++ keeps the pending profiles, the CPU interceptor and, on ChromeOS, the
//! counts of received profiles in statics. Here they are in a [`ProfileStore`]
//! that the caller creates once and passes to every sender and to the provider.
//! Each store is independent, so tests do not share state.

use crate::metrics_provider::MetricsProvider;
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::components::metrics::public::mojom::call_stack_profile_collector::SampledProfile as MojomSampledProfile;
use chromium_mojom::mojo::public::mojom::base::proto_wrapper::ProtoWrapper;
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use chromium_proto::third_party::metrics_proto::execution_context::{Process, Thread};
use chromium_proto::third_party::metrics_proto::sampled_profile::{
    SampledProfile, SampledProfile_TriggerEvent,
};
use chromium_proto::wire::Message;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// `kSamplingProfilerReporting`. Enabled by default.
pub const SAMPLING_PROFILER_REPORTING: Feature = Feature {
    name: "SamplingProfilerReporting",
    enabled_by_default: true,
};

/// The name of `metrics.SampledProfile`, as `ProtoWrapper` stores it.
const SAMPLED_PROFILE_PROTO_NAME: &str = "metrics.SampledProfile";

/// Cap on the number of pending profiles, to avoid excessive overhead from
/// deserializing them when uploads are delayed.
pub const MAX_PENDING_PROFILES: usize = 1250;

/// Callback that receives CPU profiles instead of the pending profiles.
pub type InterceptorCallback = Arc<dyn Fn(SampledProfile) + Send + Sync>;

/// Count of profiles, by process type and thread type.
pub type ProcessThreadCount = BTreeMap<Process, BTreeMap<Thread, i32>>;

/// Wraps a profile as `mojo_base::ProtoWrapper(profile)` does.
pub fn wrap_sampled_profile(profile: &SampledProfile) -> ProtoWrapper {
    ProtoWrapper {
        proto_name: SAMPLED_PROFILE_PROTO_NAME.to_owned(),
        smuggled: profile.encode(),
    }
}

/// `ProtoWrapper::As<SampledProfile>()`: `None` if the wrapper holds another
/// type or the data does not parse.
pub fn unwrap_sampled_profile(wrapper: &ProtoWrapper) -> Option<SampledProfile> {
    if wrapper.proto_name != SAMPLED_PROFILE_PROTO_NAME {
        return None;
    }
    SampledProfile::decode(&wrapper.smuggled).ok()
}

/// The monotonic clock of `TimeTicks::Now()`.
fn ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    // Never null, as `TimeTicks::Now()` is not null in practice.
    let micros = i64::try_from(start.elapsed().as_micros())
        .unwrap_or(i64::MAX - 1)
        .saturating_add(1);
    TimeTicks::default() + TimeDelta::from_micros(micros)
}

/// `PendingProfiles`: the profiles that wait for the next upload.
#[derive(Default)]
struct PendingProfiles {
    /// Whether the profiles given to the `maybe_collect` functions are kept.
    /// Starts enabled, so that profiles that are collected before the provider
    /// exists are kept.
    collection_enabled: bool,
    last_collection_disable_time: TimeTicks,
    last_collection_enable_time: TimeTicks,
    serialized_profiles: Vec<MojomSampledProfile>,
}

impl PendingProfiles {
    fn new() -> Self {
        Self {
            collection_enabled: true,
            ..Self::default()
        }
    }

    /// `IsCollectionEnabledForProfile`.
    fn is_collection_enabled_for_profile(&self, profile_start_time: TimeTicks) -> bool {
        // Collection is disabled.
        if !self.collection_enabled {
            return false;
        }
        // Collection was disabled after the start of this profile.
        if !self.last_collection_disable_time.is_null()
            && self.last_collection_disable_time >= profile_start_time
        {
            return false;
        }
        // Collection was disabled before the start and enabled again after it.
        if !self.last_collection_disable_time.is_null()
            && !self.last_collection_enable_time.is_null()
            && self.last_collection_enable_time >= profile_start_time
        {
            return false;
        }
        true
    }
}

/// `CallStackProfileMetricsProvider`'s statics, and the counts of ChromeOS.
///
/// Profile senders call [`ProfileStore::receive_profile`] and
/// [`ProfileStore::receive_serialized_profile`] from any thread.
pub struct ProfileStore {
    /// `FeatureList::GetInstance()`. `None` when no list is registered, in which
    /// case the feature keeps its default state.
    features: Option<FeatureList>,
    pending: Mutex<PendingProfiles>,
    interceptor: Mutex<Option<InterceptorCallback>>,
    /// `ReceivedProfileCounter`: successfully stack-walked profiles that were
    /// retrieved for upload.
    retrieved_successful_counts: Mutex<ProcessThreadCount>,
}

impl ProfileStore {
    /// Creates a store. `features` is the feature list that the process uses,
    /// if any.
    pub fn new(features: Option<FeatureList>) -> Arc<Self> {
        Arc::new(Self {
            features,
            pending: Mutex::new(PendingProfiles::new()),
            interceptor: Mutex::new(None),
            retrieved_successful_counts: Mutex::new(ProcessThreadCount::new()),
        })
    }

    /// `SamplingProfilerReportingEnabled()`.
    fn sampling_profiler_reporting_enabled(&self) -> bool {
        match &self.features {
            None => SAMPLING_PROFILER_REPORTING.enabled_by_default,
            Some(features) => features.is_enabled(&SAMPLING_PROFILER_REPORTING),
        }
    }

    fn interceptor(&self) -> Option<InterceptorCallback> {
        self.interceptor.lock().ok().and_then(|guard| guard.clone())
    }

    /// `CallStackProfileMetricsProvider::ReceiveProfile`. Keeps `profile` for
    /// the next upload, unless it is ignored.
    pub fn receive_profile(&self, profile_start_time: TimeTicks, profile: SampledProfile) {
        let trigger = profile.trigger_event();
        if let Some(interceptor) = self.interceptor() {
            if trigger == SampledProfile_TriggerEvent::PROCESS_STARTUP
                || trigger == SampledProfile_TriggerEvent::PERIODIC_COLLECTION
            {
                interceptor(profile);
                return;
            }
        }
        if !is_heap_or_ref_set_profile(trigger) && !self.sampling_profiler_reporting_enabled() {
            return;
        }
        self.maybe_collect_profile(profile_start_time, profile);
    }

    /// `CallStackProfileMetricsProvider::ReceiveSerializedProfile`. The
    /// arguments come from an untrusted process. The C++ DCHECKs on them are
    /// not repeated here.
    pub fn receive_serialized_profile(
        &self,
        profile_start_time: TimeTicks,
        is_heap_profile: bool,
        serialized_profile: MojomSampledProfile,
    ) {
        if let Some(interceptor) = self.interceptor() {
            if let Some(profile) = unwrap_sampled_profile(&serialized_profile.contents) {
                interceptor(profile);
            }
            return;
        }
        // A spoofed `is_heap_profile` or `profile_start_time` can only send this
        // profile to UMA while CPU profile reporting is disabled.
        if !is_heap_profile && !self.sampling_profiler_reporting_enabled() {
            return;
        }
        self.maybe_collect_serialized_profile(profile_start_time, serialized_profile);
    }

    /// `SetCpuInterceptorCallbackForTesting`. `None` removes the interceptor.
    pub fn set_cpu_interceptor_callback_for_testing(&self, callback: Option<InterceptorCallback>) {
        if let Ok(mut guard) = self.interceptor.lock() {
            *guard = callback;
        }
    }

    /// `CallStackProfileMetricsProvider::GetSuccessfullyCollectedCounts`: the
    /// counts of profiles that were retrieved, plus those still pending.
    pub fn successfully_collected_counts(&self) -> ProcessThreadCount {
        let mut successful_counts = match self.retrieved_successful_counts.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        for profile in self.get_unretrieved_profiles() {
            if was_minimally_successful(&profile) {
                *successful_counts
                    .entry(profile.process())
                    .or_default()
                    .entry(profile.thread())
                    .or_insert(0) += 1;
            }
        }
        successful_counts
    }

    /// `CallStackProfileMetricsProvider::ResetStaticStateForTesting`.
    pub fn reset_static_state_for_testing(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            *pending = PendingProfiles::new();
        }
        if let Ok(mut counts) = self.retrieved_successful_counts.lock() {
            counts.clear();
        }
    }

    /// `PendingProfiles::SetCollectionEnabled`.
    fn set_collection_enabled(&self, enabled: bool) {
        let Ok(mut pending) = self.pending.lock() else {
            return;
        };
        pending.collection_enabled = enabled;
        if enabled {
            pending.last_collection_enable_time = ticks_now();
        } else {
            pending.serialized_profiles.clear();
            pending.last_collection_disable_time = ticks_now();
        }
    }

    /// `PendingProfiles::RetrieveProfiles`: takes all pending profiles, and
    /// skips those that do not parse.
    fn retrieve_profiles(&self) -> Vec<SampledProfile> {
        let serialized_profiles = match self.pending.lock() {
            Ok(mut pending) => std::mem::take(&mut pending.serialized_profiles),
            Err(_) => Vec::new(),
        };
        serialized_profiles
            .iter()
            .filter_map(|serialized| unwrap_sampled_profile(&serialized.contents))
            .collect()
    }

    /// `PendingProfiles::GetUnretrievedProfiles`: the pending profiles, which
    /// stay pending.
    fn get_unretrieved_profiles(&self) -> Vec<SampledProfile> {
        match self.pending.lock() {
            Ok(pending) => pending
                .serialized_profiles
                .iter()
                .filter_map(|serialized| unwrap_sampled_profile(&serialized.contents))
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    /// `PendingProfiles::MaybeCollectProfile`: serializes the profile, then
    /// keeps it if collection is enabled for it.
    fn maybe_collect_profile(&self, profile_start_time: TimeTicks, profile: SampledProfile) {
        let enabled = match self.pending.lock() {
            Ok(pending) => pending.is_collection_enabled_for_profile(profile_start_time),
            Err(_) => false,
        };
        if !enabled {
            return;
        }
        let serialized_profile = MojomSampledProfile {
            contents: wrap_sampled_profile(&profile),
        };
        self.maybe_collect_serialized_profile(profile_start_time, serialized_profile);
    }

    /// `PendingProfiles::MaybeCollectSerializedProfile`.
    fn maybe_collect_serialized_profile(
        &self,
        profile_start_time: TimeTicks,
        serialized_profile: MojomSampledProfile,
    ) {
        let Ok(mut pending) = self.pending.lock() else {
            return;
        };
        if pending.serialized_profiles.len() >= MAX_PENDING_PROFILES {
            return;
        }
        if pending.is_collection_enabled_for_profile(profile_start_time) {
            pending.serialized_profiles.push(serialized_profile);
        }
    }

    /// `ReceivedProfileCounter::OnRetrieveProfiles`.
    fn on_retrieve_profiles(&self, profiles: &[SampledProfile]) {
        let Ok(mut counts) = self.retrieved_successful_counts.lock() else {
            return;
        };
        for profile in profiles {
            if was_minimally_successful(profile) {
                *counts
                    .entry(profile.process())
                    .or_default()
                    .entry(profile.thread())
                    .or_insert(0) += 1;
            }
        }
    }
}

/// `IsHeapOrRefSetProfile`.
fn is_heap_or_ref_set_profile(trigger: SampledProfile_TriggerEvent) -> bool {
    trigger == SampledProfile_TriggerEvent::PERIODIC_HEAP_COLLECTION
        || trigger == SampledProfile_TriggerEvent::PERIODIC_HEAP_CHURN_COLLECTION
        || trigger == SampledProfile_TriggerEvent::PERIODIC_REFSET_COLLECTION
}

/// `WasMinimallySuccessful`: the profile has a process and a thread, and one
/// stack with at least two frames. The current instruction pointer counts as
/// one frame, so two means that the stack was walked.
fn was_minimally_successful(profile: &SampledProfile) -> bool {
    if profile.process.is_none() || profile.thread.is_none() {
        return false;
    }
    profile
        .call_stack_profile()
        .stack
        .iter()
        .any(|stack| stack.frame.len() >= 2)
}

/// `CallStackProfileMetricsProvider`: sends the pending profiles with the
/// session's metrics.
pub struct CallStackProfileMetricsProvider {
    store: Arc<ProfileStore>,
    emitted: bool,
}

impl CallStackProfileMetricsProvider {
    /// Creates a provider that reports the profiles of `store`.
    pub fn new(store: Arc<ProfileStore>) -> Self {
        Self {
            store,
            emitted: false,
        }
    }

    /// The store that this provider reports from.
    pub fn store(&self) -> &Arc<ProfileStore> {
        &self.store
    }
}

impl MetricsProvider for CallStackProfileMetricsProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    fn on_recording_enabled(&mut self) {
        self.store.set_collection_enabled(true);
    }

    fn on_recording_disabled(&mut self) {
        self.store.set_collection_enabled(false);
    }

    fn provide_current_session_data(&mut self, uma_proto: &mut ChromeUserMetricsExtension) {
        let profiles = self.store.retrieve_profiles();
        debug_assert!(
            self.store.sampling_profiler_reporting_enabled()
                || profiles
                    .iter()
                    .all(|p| is_heap_or_ref_set_profile(p.trigger_event()))
        );
        self.store.on_retrieve_profiles(&profiles);
        for profile in profiles {
            uma_proto.sampled_profile.push(profile);
        }
    }
}

#[cfg(test)]
mod tests;
