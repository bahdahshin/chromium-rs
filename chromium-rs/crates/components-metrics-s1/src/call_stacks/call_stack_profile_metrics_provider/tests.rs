// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `call_stack_profile_metrics_provider_unittest.cc`.

use super::*;
use chromium_proto::third_party::metrics_proto::call_stack_profile::{
    CallStackProfile, CallStackProfile_Location, CallStackProfile_Stack,
};
use chromium_proto::third_party::metrics_proto::chrome_user_metrics_extension::ChromeUserMetricsExtension;
use std::sync::Mutex;

fn enabled_features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&SAMPLING_PROFILER_REPORTING, true);
    features
}

fn disabled_features() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&SAMPLING_PROFILER_REPORTING, false);
    features
}

/// The fixture: a store with the feature enabled, and a provider on it.
fn fixture() -> (Arc<ProfileStore>, CallStackProfileMetricsProvider) {
    let store = ProfileStore::new(Some(enabled_features()));
    let provider = CallStackProfileMetricsProvider::new(store.clone());
    (store, provider)
}

fn profile_with_trigger(trigger: SampledProfile_TriggerEvent) -> SampledProfile {
    SampledProfile {
        trigger_event: Some(trigger),
        ..SampledProfile::default()
    }
}

fn serialize(profile: &SampledProfile) -> MojomSampledProfile {
    MojomSampledProfile {
        contents: wrap_sampled_profile(profile),
    }
}

fn session_profiles(uma: &ChromeUserMetricsExtension) -> Vec<SampledProfile_TriggerEvent> {
    uma.sampled_profile
        .iter()
        .map(|profile| profile.trigger_event())
        .collect()
}

#[test]
fn provide_current_session_data_unserialized() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    let profile = profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_COLLECTION);
    store.receive_profile(ticks_now(), profile);
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(1, uma.sampled_profile.len());
    assert_eq!(
        SampledProfile_TriggerEvent::PERIODIC_COLLECTION,
        uma.sampled_profile[0].trigger_event()
    );
}

#[test]
fn provide_current_session_data_serialized() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    let profile = profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_COLLECTION);
    store.receive_serialized_profile(ticks_now(), false, serialize(&profile));
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(1, uma.sampled_profile.len());
    assert_eq!(
        SampledProfile_TriggerEvent::PERIODIC_COLLECTION,
        uma.sampled_profile[0].trigger_event()
    );
}

#[test]
fn provide_current_session_data_unserialized_and_serialized() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();

    store.receive_profile(
        ticks_now(),
        profile_with_trigger(SampledProfile_TriggerEvent::PROCESS_STARTUP),
    );
    store.receive_serialized_profile(
        ticks_now(),
        false,
        serialize(&profile_with_trigger(
            SampledProfile_TriggerEvent::PERIODIC_COLLECTION,
        )),
    );

    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(
        vec![
            SampledProfile_TriggerEvent::PROCESS_STARTUP,
            SampledProfile_TriggerEvent::PERIODIC_COLLECTION,
        ],
        session_profiles(&uma)
    );
}

#[test]
fn provide_current_session_data_exceed_total_cap() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();

    // One more than the cap. The last profile is dropped.
    for _ in 0..MAX_PENDING_PROFILES + 1 {
        store.receive_profile(
            ticks_now(),
            profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_COLLECTION),
        );
    }

    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(MAX_PENDING_PROFILES, uma.sampled_profile.len());
    assert!(session_profiles(&uma)
        .iter()
        .all(|trigger| *trigger == SampledProfile_TriggerEvent::PERIODIC_COLLECTION));
}

#[test]
fn profile_provided_when_collected_before_instantiation() {
    let store = ProfileStore::new(Some(enabled_features()));
    store.receive_profile(ticks_now(), SampledProfile::default());
    let mut provider = CallStackProfileMetricsProvider::new(store.clone());
    provider.on_recording_enabled();
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(1, uma.sampled_profile.len());
}

#[test]
fn profile_not_provided_while_disabled() {
    let (store, mut provider) = fixture();
    provider.on_recording_disabled();
    store.receive_profile(ticks_now(), SampledProfile::default());
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(0, uma.sampled_profile.len());
}

#[test]
fn profile_not_provided_after_change_to_disabled() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    let profile_start_time = ticks_now();
    provider.on_recording_disabled();
    store.receive_profile(profile_start_time, SampledProfile::default());
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(0, uma.sampled_profile.len());
}

#[test]
fn profile_not_provided_after_change_to_disabled_then_enabled() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    let profile_start_time = ticks_now();
    provider.on_recording_disabled();
    provider.on_recording_enabled();
    store.receive_profile(profile_start_time, SampledProfile::default());
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(0, uma.sampled_profile.len());
}

#[test]
fn profile_not_provided_after_change_from_disabled() {
    let (store, mut provider) = fixture();
    provider.on_recording_disabled();
    let profile_start_time = ticks_now();
    provider.on_recording_enabled();
    store.receive_profile(profile_start_time, SampledProfile::default());
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(0, uma.sampled_profile.len());
}

#[test]
fn heap_profile_not_provided_when_disabled() {
    let (store, mut provider) = fixture();
    provider.on_recording_disabled();
    let profile_start_time = ticks_now();
    let profile = profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_HEAP_COLLECTION);
    store.receive_profile(profile_start_time, profile.clone());
    store.receive_serialized_profile(profile_start_time, true, serialize(&profile));
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(0, uma.sampled_profile.len());
}

#[test]
fn heap_profile_provided_when_enabled() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    let profile_start_time = ticks_now();
    let profile = profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_HEAP_COLLECTION);
    store.receive_profile(profile_start_time, profile.clone());
    store.receive_serialized_profile(profile_start_time, true, serialize(&profile));
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(2, uma.sampled_profile.len());
}

#[test]
fn cpu_profile_not_provided_without_finch() {
    let store = ProfileStore::new(Some(disabled_features()));
    let mut provider = CallStackProfileMetricsProvider::new(store.clone());
    let profile_start_time = ticks_now();

    // Unserialized profiles.
    let profile = profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_COLLECTION);
    store.receive_profile(profile_start_time, profile.clone());
    let heap_profile = profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_HEAP_COLLECTION);
    store.receive_profile(profile_start_time, heap_profile.clone());

    // Serialized profiles.
    store.receive_serialized_profile(profile_start_time, false, serialize(&profile));
    store.receive_serialized_profile(profile_start_time, true, serialize(&heap_profile));

    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(
        vec![
            SampledProfile_TriggerEvent::PERIODIC_HEAP_COLLECTION,
            SampledProfile_TriggerEvent::PERIODIC_HEAP_COLLECTION,
        ],
        session_profiles(&uma)
    );
}

#[test]
fn heap_churn_profile_provided_without_finch() {
    let store = ProfileStore::new(Some(disabled_features()));
    let mut provider = CallStackProfileMetricsProvider::new(store.clone());
    provider.on_recording_enabled();
    let profile_start_time = ticks_now();
    let churn_profile =
        profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_HEAP_CHURN_COLLECTION);

    // Unserialized profile.
    store.receive_profile(profile_start_time, churn_profile.clone());
    // Serialized profile.
    store.receive_serialized_profile(profile_start_time, true, serialize(&churn_profile));

    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(
        vec![
            SampledProfile_TriggerEvent::PERIODIC_HEAP_CHURN_COLLECTION,
            SampledProfile_TriggerEvent::PERIODIC_HEAP_CHURN_COLLECTION,
        ],
        session_profiles(&uma)
    );
}

#[test]
fn interceptor_takes_cpu_profiles() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    store.set_cpu_interceptor_callback_for_testing(Some(Arc::new(
        move |profile: SampledProfile| {
            if let Ok(mut seen) = sink.lock() {
                seen.push(profile.trigger_event());
            }
        },
    )));
    store.receive_profile(
        ticks_now(),
        profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_COLLECTION),
    );
    store.set_cpu_interceptor_callback_for_testing(None);
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(0, uma.sampled_profile.len());
    assert_eq!(
        vec![SampledProfile_TriggerEvent::PERIODIC_COLLECTION],
        seen.lock().map(|seen| seen.clone()).unwrap_or_default()
    );
}

/// A profile that passes `WasMinimallySuccessful`.
fn minimally_successful_profile(process: Process, thread: Thread) -> SampledProfile {
    let mut profile = profile_with_trigger(SampledProfile_TriggerEvent::PERIODIC_COLLECTION);
    profile.process = Some(process);
    profile.thread = Some(thread);
    let mut call_stack = CallStackProfile::default();
    let mut stack = CallStackProfile_Stack::default();
    stack.frame.push(CallStackProfile_Location {
        address: Some(123),
        module_id_index: Some(1),
        ..CallStackProfile_Location::default()
    });
    stack.frame.push(CallStackProfile_Location {
        address: Some(456),
        module_id_index: Some(0),
        ..CallStackProfile_Location::default()
    });
    call_stack.stack.push(stack);
    profile.call_stack_profile = Some(call_stack);
    profile
}

fn receive_profile(store: &ProfileStore, process: Process, thread: Thread) {
    store.receive_profile(ticks_now(), minimally_successful_profile(process, thread));
}

fn receive_serialized_profile(store: &ProfileStore, process: Process, thread: Thread) {
    store.receive_serialized_profile(
        ticks_now(),
        false,
        serialize(&minimally_successful_profile(process, thread)),
    );
}

fn counts(entries: &[(Process, &[(Thread, i32)])]) -> ProcessThreadCount {
    entries
        .iter()
        .map(|(process, threads)| {
            (
                *process,
                threads.iter().copied().collect::<BTreeMap<Thread, i32>>(),
            )
        })
        .collect()
}

#[test]
fn successfully_collected_on_received_not_sent() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    receive_profile(&store, Process::GPU_PROCESS, Thread::IO_THREAD);
    receive_serialized_profile(&store, Process::GPU_PROCESS, Thread::MAIN_THREAD);
    assert_eq!(
        counts(&[(
            Process::GPU_PROCESS,
            &[(Thread::IO_THREAD, 1), (Thread::MAIN_THREAD, 1)]
        )]),
        store.successfully_collected_counts()
    );
}

#[test]
fn successfully_collected_on_sent() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    receive_profile(&store, Process::GPU_PROCESS, Thread::IO_THREAD);
    receive_serialized_profile(&store, Process::BROWSER_PROCESS, Thread::IO_THREAD);
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(2, uma.sampled_profile.len());
    assert_eq!(
        counts(&[
            (Process::GPU_PROCESS, &[(Thread::IO_THREAD, 1)]),
            (Process::BROWSER_PROCESS, &[(Thread::IO_THREAD, 1)]),
        ]),
        store.successfully_collected_counts()
    );
}

#[test]
fn successfully_collected_mixed_sent_unsent() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    receive_profile(&store, Process::GPU_PROCESS, Thread::IO_THREAD);
    receive_serialized_profile(&store, Process::BROWSER_PROCESS, Thread::IO_THREAD);

    // Send the first two.
    let mut uma = ChromeUserMetricsExtension::default();
    provider.provide_current_session_data(&mut uma);
    assert_eq!(2, uma.sampled_profile.len());

    receive_profile(&store, Process::GPU_PROCESS, Thread::IO_THREAD);
    receive_serialized_profile(&store, Process::BROWSER_PROCESS, Thread::MAIN_THREAD);
    assert_eq!(
        counts(&[
            (Process::GPU_PROCESS, &[(Thread::IO_THREAD, 2)]),
            (
                Process::BROWSER_PROCESS,
                &[(Thread::IO_THREAD, 1), (Thread::MAIN_THREAD, 1)]
            ),
        ]),
        store.successfully_collected_counts()
    );
}

#[test]
fn successfully_collected_ignores_unsuccessful() {
    let (store, mut provider) = fixture();
    provider.on_recording_enabled();
    receive_profile(&store, Process::GPU_PROCESS, Thread::IO_THREAD);
    receive_serialized_profile(&store, Process::GPU_PROCESS, Thread::IO_THREAD);

    // A profile with no stack.
    let no_stack_profile = SampledProfile {
        trigger_event: Some(SampledProfile_TriggerEvent::PERIODIC_COLLECTION),
        process: Some(Process::BROWSER_PROCESS),
        thread: Some(Thread::MAIN_THREAD),
        ..SampledProfile::default()
    };
    store.receive_profile(ticks_now(), no_stack_profile.clone());
    store.receive_serialized_profile(ticks_now(), false, serialize(&no_stack_profile));

    // A profile with one frame.
    let mut one_frame_profile = no_stack_profile.clone();
    let mut call_stack = CallStackProfile::default();
    let mut stack = CallStackProfile_Stack::default();
    stack.frame.push(CallStackProfile_Location {
        address: Some(123),
        module_id_index: Some(1),
        ..CallStackProfile_Location::default()
    });
    call_stack.stack.push(stack);
    one_frame_profile.call_stack_profile = Some(call_stack);
    store.receive_profile(ticks_now(), one_frame_profile.clone());
    store.receive_serialized_profile(ticks_now(), false, serialize(&one_frame_profile));

    // Only the GPU_PROCESS profiles are counted.
    assert_eq!(
        counts(&[(Process::GPU_PROCESS, &[(Thread::IO_THREAD, 2)])]),
        store.successfully_collected_counts()
    );
}
