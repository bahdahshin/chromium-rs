// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/metrics_reporter_unittest.cc`.
//!
//! The C++ fixture uses `HistogramTester`, `UserActionTester`, a mock-time task
//! environment and a `TestingPrefServiceSimple`. Here they are the per-thread
//! recorders of the module, a [`TaskQueue`] and a `PrefService` in memory.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::feed::core::proto::v2::store::{Metadata, Metadata_StreamMetadata};
use components_feed_s1::feedstore_util::to_timestamp_millis;
use components_feed_s1::types::{ContentStats, LoadLatencyTimes};
use components_metrics_s2::feed::core::common::pref_names::METRICS_DATA;
use components_metrics_s2::feed::core::v2::public::common_enums::{
    FeedEngagementType, FeedUserActionType,
};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_signin_s3::enums::{LoadStreamStatus, UserSettingsOnStart};
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::{OpenActionType, StreamKind, SurfaceId};

use crate::metrics_reporter::{
    histograms, reset_recorded_for_test, user_actions, Delegate, LoadStreamResultSummary,
    LocalTimeZone, MetricsReporter, UtcTimeZone, USER_SETTINGS_MAX_AGE,
};

const FOR_YOU_ENGAGEMENT: &str = "ContentSuggestions.Feed.EngagementType";
const COMBINED_ENGAGEMENT: &str = "ContentSuggestions.Feed.AllFeeds.EngagementType";

fn surface_id() -> SurfaceId {
    SurfaceId::new(5)
}

fn epsilon() -> TimeDelta {
    TimeDelta::from_millis(1)
}

fn content_stats() -> ContentStats {
    ContentStats {
        card_count: 12,
        total_content_frame_size_bytes: 100 * 1024,
    }
}

fn for_you() -> StreamType {
    StreamType::new(StreamKind::ForYou)
}

fn network_load_results() -> LoadStreamResultSummary {
    LoadStreamResultSummary {
        load_from_store_status: LoadStreamStatus::DataInStoreIsStale,
        final_status: LoadStreamStatus::LoadedFromNetwork,
        is_initial_load: true,
        stream_metadata: None,
    }
}

fn load_failure_results(final_status: LoadStreamStatus) -> LoadStreamResultSummary {
    LoadStreamResultSummary {
        load_from_store_status: LoadStreamStatus::DataInStoreIsStale,
        final_status,
        is_initial_load: true,
        stream_metadata: None,
    }
}

fn load_latencies() -> Option<Box<LoadLatencyTimes>> {
    Some(Box::new(LoadLatencyTimes::new(TimeTicks::default())))
}

fn add_stream_metadata(metadata: &mut Metadata, last_fetch_time_millis: i64) {
    metadata.stream_metadata.push(Metadata_StreamMetadata {
        last_fetch_time_millis,
        ..Default::default()
    });
}

/// `ReportedEngagementType`: the samples of an engagement histogram, counted per
/// value.
fn reported_engagement_type(name: &str) -> BTreeMap<i64, usize> {
    let mut counts = BTreeMap::new();
    for sample in histograms().samples(name) {
        *counts.entry(sample).or_insert(0) += 1;
    }
    counts
}

fn engagement_for_you() -> BTreeMap<i64, usize> {
    reported_engagement_type(FOR_YOU_ENGAGEMENT)
}

/// The "unspecified" stream type, which represents the combined streams.
fn engagement_combined() -> BTreeMap<i64, usize> {
    reported_engagement_type(COMBINED_ENGAGEMENT)
}

fn want(entries: &[(FeedEngagementType, usize)]) -> BTreeMap<i64, usize> {
    entries
        .iter()
        .map(|(engagement, count)| (*engagement as i64, *count))
        .collect()
}

fn expect_unique_sample(name: &str, sample: i64, count: usize) {
    assert_eq!(histograms().samples(name), vec![sample; count], "{name}");
}

fn expect_total_count(name: &str, count: usize) {
    assert_eq!(histograms().total(name), count, "{name}");
}

fn expect_bucket_count(name: &str, sample: i64, count: usize) {
    assert_eq!(histograms().count(name, sample), count, "{name}");
}

/// The lower bound of the bucket of `sample` in a histogram with `buckets`
/// exponential buckets from `min` to `max`, as `Histogram::InitializeBucketRanges`
/// computes them.
fn histogram_bucket_min(sample: i64, min: i64, max: i64, buckets: usize) -> i64 {
    let range_count = buckets + 1;
    let mut ranges = vec![0_i64; range_count + 1];
    let mut current = min;
    let mut index = 1;
    if let Some(first) = ranges.get_mut(index) {
        *first = current;
    }
    loop {
        index += 1;
        if range_count <= index {
            break;
        }
        let log_current = (current as f64).ln();
        let log_ratio = ((max as f64).ln() - log_current) / (range_count - index) as f64;
        let next = (log_current + log_ratio).exp().round() as i64;
        current = if next > current { next } else { current + 1 };
        if let Some(range) = ranges.get_mut(index) {
            *range = current;
        }
    }
    (1..=range_count)
        .filter_map(|i| ranges.get(i).copied())
        .filter(|&lower| lower <= sample)
        .max()
        .unwrap_or(0)
}

/// `HistogramTester::ExpectUniqueTimeSample` for `UmaHistogramLongTimes`: the
/// samples must all fall in the bucket of `delta`. Chromium's tester compares
/// buckets, so two nearby durations can match.
fn expect_unique_time_sample(name: &str, delta: TimeDelta, count: usize) {
    expect_unique_time_sample_in(name, delta, count, 1, 3_600_000, 50);
}

/// The same check for `UmaHistogramCustomTimes(50ms, 15s, 50)`, the histogram
/// of the load timeout.
fn expect_unique_open_feed_time_sample(name: &str, delta: TimeDelta, count: usize) {
    expect_unique_time_sample_in(name, delta, count, 50, 15_000, 50);
}

fn expect_unique_time_sample_in(
    name: &str,
    delta: TimeDelta,
    count: usize,
    min_ms: i64,
    max_ms: i64,
    buckets: usize,
) {
    let expected = histogram_bucket_min(delta.in_millis(), min_ms, max_ms, buckets);
    let samples = histograms().samples(name);
    assert_eq!(samples.len(), count, "{name}");
    for sample in samples {
        assert_eq!(
            histogram_bucket_min(sample, min_ms, max_ms, buckets),
            expected,
            "{name}: sample {sample} ms is not in the bucket of {} ms",
            delta.in_millis()
        );
    }
}

fn user_action_count(name: &str) -> usize {
    user_actions()
        .iter()
        .filter(|action| action.as_str() == name)
        .count()
}

/// A user pref store that keeps its values in memory. It is always loaded.
#[derive(Default)]
pub struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        // Only a value that was there is a change, as in the C++ stores.
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// The profile prefs. The C++ fixture registers the feed prefs on a
/// `PrefRegistrySimple`, which does not give out its registry. The reporter
/// reads only the metrics data pref, so this registers that pref with the
/// default that `RegisterDictionaryPref` uses.
fn make_profile_prefs() -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    registry.register_preference(
        METRICS_DATA,
        Value::Dict(Dict::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

#[derive(Default)]
struct TestDelegate {
    register_feed_user_settings_field_trial_calls: Vec<String>,
}

impl Delegate for TestDelegate {
    fn register_feed_user_settings_field_trial(&mut self, group: &str) {
        self.register_feed_user_settings_field_trial_calls
            .push(group.to_owned());
    }
}

/// `MetricsReporterTest`.
struct Fixture {
    task_environment: TaskQueue,
    profile_prefs: Rc<PrefService>,
    delegate: Rc<RefCell<TestDelegate>>,
    reporter: MetricsReporter,
}

impl Fixture {
    fn new() -> Self {
        reset_recorded_for_test();
        let task_environment = TaskQueue::default();
        let profile_prefs = make_profile_prefs();
        let delegate = Rc::new(RefCell::new(TestDelegate::default()));

        // Tests start at the beginning of a day.
        let now = task_environment.now();
        let next_midnight = UtcTimeZone.local_midnight(now) + TimeDelta::from_days(1);
        task_environment.fast_forward_by(next_midnight - now + TimeDelta::from_secs(1));

        let reporter = create_reporter(&profile_prefs, &task_environment, &delegate);
        Self {
            task_environment,
            profile_prefs,
            delegate,
            reporter,
        }
    }

    fn recreate_metrics_reporter(&mut self) {
        // As in C++, the new reporter is made before the old one is dropped.
        self.reporter =
            create_reporter(&self.profile_prefs, &self.task_environment, &self.delegate);
    }

    fn fast_forward_by(&self, delta: TimeDelta) {
        self.task_environment.fast_forward_by(delta);
    }

    fn registered_calls(&self) -> Vec<String> {
        self.delegate
            .borrow()
            .register_feed_user_settings_field_trial_calls
            .clone()
    }
}

fn create_reporter(
    profile_prefs: &Rc<PrefService>,
    task_environment: &TaskQueue,
    delegate: &Rc<RefCell<TestDelegate>>,
) -> MetricsReporter {
    let mut reporter = MetricsReporter::new(
        profile_prefs.clone(),
        task_environment.clone(),
        Rc::new(UtcTimeZone),
    );
    let delegate_dyn: Rc<RefCell<dyn Delegate>> = delegate.clone();
    reporter.initialize(Rc::downgrade(&delegate_dyn));
    reporter
}

#[test]
fn slice_viewed_reports_suggestion_shown() {
    let f = Fixture::new();
    f.reporter.content_slice_viewed(&for_you(), 5, 7);
    expect_unique_sample("NewTabPage.ContentSuggestions.Shown", 5, 1);
    expect_total_count("ContentSuggestions.Feed.ReachedEndOfFeed", 0);
}

#[test]
fn last_slice_viewed_reports_reached_end_of_feed() {
    let f = Fixture::new();
    f.reporter.content_slice_viewed(&for_you(), 5, 6);
    expect_unique_sample("ContentSuggestions.Feed.ReachedEndOfFeed", 6, 1);
}

#[test]
fn scrolling_small() {
    let mut f = Fixture::new();
    f.reporter.stream_scrolled(&for_you(), 100);

    let expected = want(&[
        (FeedEngagementType::FeedScrolled, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
}

#[test]
fn scrolling_can_trigger_engaged() {
    let mut f = Fixture::new();
    f.reporter.stream_scrolled(&for_you(), 161);

    let expected = want(&[
        (FeedEngagementType::FeedScrolled, 1),
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
}

#[test]
fn opening_content_is_interacting() {
    let mut f = Fixture::new();
    f.reporter
        .open_action(&for_you(), 5, OpenActionType::Default);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
}

#[test]
fn removing_content_is_interacting() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedHideStory);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
}

#[test]
fn not_interested_in_is_interacting() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedNotInterestedIn);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
}

#[test]
fn manage_interests_in_is_interacting() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedManageInterests);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
}

#[test]
fn visits_can_last_more_than_five_minutes() {
    let mut f = Fixture::new();
    f.reporter.stream_scrolled(&for_you(), 1);
    f.fast_forward_by(TimeDelta::from_minutes(5) - epsilon());
    f.reporter
        .open_action(&for_you(), 0, OpenActionType::Default);
    f.fast_forward_by(TimeDelta::from_minutes(5) - epsilon());
    f.reporter.stream_scrolled(&for_you(), 1);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedScrolled, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
}

#[test]
fn new_visit_after_inactivity() {
    let mut f = Fixture::new();
    f.reporter
        .open_action(&for_you(), 0, OpenActionType::Default);
    f.reporter.stream_scrolled(&for_you(), 1);
    f.fast_forward_by(TimeDelta::from_minutes(5) + epsilon());
    f.reporter
        .open_action(&for_you(), 0, OpenActionType::Default);
    f.reporter.stream_scrolled(&for_you(), 1);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 2),
        (FeedEngagementType::FeedInteracted, 2),
        (FeedEngagementType::FeedEngagedSimple, 2),
        (FeedEngagementType::FeedScrolled, 2),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
}

#[test]
fn reports_load_stream_status() {
    let mut f = Fixture::new();
    f.reporter.on_load_stream(
        &for_you(),
        &network_load_results(),
        &content_stats(),
        load_latencies(),
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.Initial",
        LoadStreamStatus::LoadedFromNetwork as i64,
        1,
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.InitialFromStore",
        LoadStreamStatus::DataInStoreIsStale as i64,
        1,
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.StreamContentSizeKB",
        i64::from(content_stats().total_content_frame_size_bytes / 1024),
        1,
    );
}

#[test]
fn reports_load_stream_status_when_disabled() {
    let mut f = Fixture::new();
    f.reporter.on_load_stream(
        &for_you(),
        &load_failure_results(LoadStreamStatus::LoadNotAllowedDisabled),
        &content_stats(),
        load_latencies(),
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.Initial",
        LoadStreamStatus::LoadNotAllowedDisabled as i64,
        1,
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.InitialFromStore",
        LoadStreamStatus::DataInStoreIsStale as i64,
        1,
    );
}

#[test]
fn reports_load_stream_status_for_manual_refresh() {
    let mut f = Fixture::new();
    let mut result_summary = network_load_results();
    result_summary.is_initial_load = false;
    f.reporter.on_load_stream(
        &for_you(),
        &result_summary,
        &content_stats(),
        load_latencies(),
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.Initial",
        LoadStreamStatus::LoadedFromNetwork as i64,
        0,
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.InitialFromStore",
        LoadStreamStatus::DataInStoreIsStale as i64,
        0,
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.ManualRefresh",
        LoadStreamStatus::LoadedFromNetwork as i64,
        1,
    );
}

#[test]
fn reports_load_stream_status_ignores_no_status_from_store() {
    let mut f = Fixture::new();
    let mut result_summary = network_load_results();
    result_summary.load_from_store_status = LoadStreamStatus::NoStatus;
    f.reporter.on_load_stream(
        &for_you(),
        &result_summary,
        &content_stats(),
        load_latencies(),
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.Initial",
        LoadStreamStatus::LoadedFromNetwork as i64,
        1,
    );
    expect_total_count(
        "ContentSuggestions.Feed.LoadStreamStatus.InitialFromStore",
        0,
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.UserRefresh",
        LoadStreamStatus::LoadedFromNetwork as i64,
        0,
    );
}

#[test]
fn reports_load_more_status() {
    let f = Fixture::new();
    f.reporter.on_load_more(
        &for_you(),
        LoadStreamStatus::LoadedFromNetwork,
        &content_stats(),
    );

    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.LoadMore",
        LoadStreamStatus::LoadedFromNetwork as i64,
        1,
    );
}

#[test]
fn reports_background_refresh_status() {
    let f = Fixture::new();
    f.reporter
        .on_background_refresh(&for_you(), LoadStreamStatus::LoadedFromNetwork);

    expect_unique_sample(
        "ContentSuggestions.Feed.LoadStreamStatus.BackgroundRefresh",
        LoadStreamStatus::LoadedFromNetwork as i64,
        1,
    );
}

#[test]
fn open_action() {
    let mut f = Fixture::new();
    f.reporter
        .open_action(&for_you(), 5, OpenActionType::Default);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.Open")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedOnCard as i64,
        1,
    );
    expect_unique_sample("NewTabPage.ContentSuggestions.Opened", 5, 1);
}

#[test]
fn open_in_new_tab_action() {
    let mut f = Fixture::new();
    f.reporter
        .open_action(&for_you(), 5, OpenActionType::NewTab);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.OpenInNewTab")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedOpenInNewTab as i64,
        1,
    );
    expect_unique_sample("NewTabPage.ContentSuggestions.Opened", 5, 1);
}

#[test]
fn open_in_new_tab_in_group_action() {
    let mut f = Fixture::new();
    f.reporter
        .open_action(&for_you(), 5, OpenActionType::NewTabInGroup);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.OpenInNewTabInGroup")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedOpenInNewTabInGroup as i64,
        1,
    );
    expect_unique_sample("NewTabPage.ContentSuggestions.Opened", 5, 1);
}

#[test]
fn open_in_new_incognito_tab_action() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedOpenInNewIncognitoTab);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());

    let expected_all_feeds = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
        (FeedEngagementType::GoodVisit, 1),
    ]);
    assert_eq!(expected_all_feeds, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.OpenInNewIncognitoTab")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedOpenInNewIncognitoTab as i64,
        1,
    );
    expect_total_count("NewTabPage.ContentSuggestions.Opened", 0);
}

#[test]
fn send_feedback_action() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedSendFeedback);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.SendFeedback")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedSendFeedback as i64,
        1,
    );
}

#[test]
fn download_action() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedDownload);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());

    let expected_all_feeds = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
        (FeedEngagementType::GoodVisit, 1),
    ]);
    assert_eq!(expected_all_feeds, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.Download")
    );
    expect_bucket_count(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedDownload as i64,
        1,
    );
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn learn_more_action() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedLearnMore);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.LearnMore")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedLearnMore as i64,
        1,
    );
}

#[test]
fn remove_action() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedHideStory);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.HideStory")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedHideStory as i64,
        1,
    );
}

#[test]
fn not_interested_in_action() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedNotInterestedIn);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.NotInterestedIn")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedNotInterestedIn as i64,
        1,
    );
}

#[test]
fn manage_interests_action() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedManageInterests);

    let expected = want(&[
        (FeedEngagementType::FeedEngaged, 1),
        (FeedEngagementType::FeedInteracted, 1),
        (FeedEngagementType::FeedEngagedSimple, 1),
    ]);
    assert_eq!(expected, engagement_for_you());
    assert_eq!(expected, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.ManageInterests")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedManageInterests as i64,
        1,
    );
}

#[test]
fn context_menu_opened() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::OpenedContextMenu);

    let want_empty = want(&[]);
    assert_eq!(want_empty, engagement_for_you());
    assert_eq!(want_empty, engagement_combined());
    assert_eq!(
        1,
        user_action_count("ContentSuggestions.Feed.CardAction.ContextMenu")
    );
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::OpenedContextMenu as i64,
        1,
    );
}

#[test]
fn surface_opened() {
    let mut f = Fixture::new();
    f.reporter.surface_opened(&for_you(), surface_id());

    let want_empty = want(&[]);
    assert_eq!(want_empty, engagement_for_you());
    assert_eq!(want_empty, engagement_combined());
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::OpenedFeedSurface as i64,
        1,
    );
}

#[test]
fn open_feed_success_duration() {
    let mut f = Fixture::new();
    f.reporter.surface_opened(&for_you(), surface_id());
    f.fast_forward_by(TimeDelta::from_secs(9));
    f.reporter.feed_viewed(surface_id());

    expect_unique_open_feed_time_sample(
        "ContentSuggestions.Feed.UserJourney.OpenFeed.SuccessDuration",
        TimeDelta::from_secs(9),
        1,
    );
}

#[test]
fn open_feed_load_timeout() {
    let mut f = Fixture::new();
    f.reporter.surface_opened(&for_you(), surface_id());
    f.fast_forward_by(TimeDelta::from_secs(16));

    expect_unique_open_feed_time_sample(
        "ContentSuggestions.Feed.UserJourney.OpenFeed.FailureDuration",
        TimeDelta::from_secs(15),
        1,
    );
    expect_total_count(
        "ContentSuggestions.Feed.UserJourney.OpenFeed.SuccessDuration",
        0,
    );
}

#[test]
fn open_feed_close_before_load() {
    let mut f = Fixture::new();
    f.reporter.surface_opened(&for_you(), surface_id());
    f.fast_forward_by(TimeDelta::from_secs(14));
    f.reporter.surface_closed(surface_id());

    expect_unique_open_feed_time_sample(
        "ContentSuggestions.Feed.UserJourney.OpenFeed.FailureDuration",
        TimeDelta::from_secs(14),
        1,
    );
    expect_total_count(
        "ContentSuggestions.Feed.UserJourney.OpenFeed.SuccessDuration",
        0,
    );
}

#[test]
fn time_spent_in_feed_counts_only_foreground_time() {
    let mut f = Fixture::new();
    f.reporter
        .open_action(&for_you(), 0, OpenActionType::Default);
    f.fast_forward_by(TimeDelta::from_secs(1));
    f.reporter.on_enter_background();
    f.fast_forward_by(TimeDelta::from_secs(2));
    f.reporter
        .open_action(&for_you(), 0, OpenActionType::Default);
    f.fast_forward_by(TimeDelta::from_secs(3));
    f.reporter.on_enter_background();

    // Trigger reporting the persistent metrics the next day.
    f.fast_forward_by(TimeDelta::from_days(1));
    f.recreate_metrics_reporter();

    expect_unique_time_sample(
        "ContentSuggestions.Feed.TimeSpentInFeed",
        TimeDelta::from_secs(4),
        1,
    );
}

#[test]
fn time_spent_in_feed_limits_idle_time() {
    let mut f = Fixture::new();
    f.reporter
        .open_action(&for_you(), 0, OpenActionType::Default);
    f.fast_forward_by(TimeDelta::from_secs(31));
    f.reporter.on_enter_background();

    // Trigger reporting the persistent metrics the next day.
    f.fast_forward_by(TimeDelta::from_days(1));
    f.recreate_metrics_reporter();

    expect_unique_time_sample(
        "ContentSuggestions.Feed.TimeSpentInFeed",
        TimeDelta::from_secs(30),
        1,
    );
}

#[test]
fn time_spent_in_feed_is_per_day() {
    // One interaction every hour for 2 days. Should be reported at 30 seconds per
    // interaction due to the interaction timeout. The 49th |OpenAction()| call
    // triggers reporting the UMA for the previous day.
    let mut f = Fixture::new();
    for _ in 0..49 {
        f.reporter
            .open_action(&for_you(), 0, OpenActionType::Default);
        f.fast_forward_by(TimeDelta::from_hours(1));
    }

    expect_unique_time_sample(
        "ContentSuggestions.Feed.TimeSpentInFeed",
        TimeDelta::from_secs(30).mul(24),
        2,
    );
}

#[test]
fn time_spent_is_persisted() {
    // Verify that the previous test also works when |MetricsReporter| is
    // destroyed and recreated. The 49th |OpenAction()| call triggers reporting
    // the UMA for the previous day.
    let mut f = Fixture::new();
    for _ in 0..49 {
        f.reporter
            .open_action(&for_you(), 0, OpenActionType::Default);
        f.fast_forward_by(TimeDelta::from_hours(1));
        f.reporter.on_enter_background();
        f.recreate_metrics_reporter();
    }

    expect_unique_time_sample(
        "ContentSuggestions.Feed.TimeSpentInFeed",
        TimeDelta::from_secs(30).mul(24),
        2,
    );
}

#[test]
fn time_spent_in_feed_tracks_whole_scroll_time() {
    let mut f = Fixture::new();
    f.reporter.stream_scroll_start();
    f.fast_forward_by(TimeDelta::from_secs(2));
    f.reporter.stream_scrolled(&for_you(), 1);
    f.fast_forward_by(TimeDelta::from_secs(1));
    f.reporter.on_enter_background();

    // Trigger reporting the persistent metrics the next day.
    f.fast_forward_by(TimeDelta::from_days(1));
    f.recreate_metrics_reporter();

    expect_unique_time_sample(
        "ContentSuggestions.Feed.TimeSpentInFeed",
        TimeDelta::from_secs(3),
        1,
    );
}

#[test]
fn turn_on_action() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedTurnOn);
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedTurnOn as i64,
        1,
    );
}

#[test]
fn turn_off_action() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedTurnOff);
    expect_unique_sample(
        "ContentSuggestions.Feed.UserActions",
        FeedUserActionType::TappedTurnOff as i64,
        1,
    );
}

fn user_settings_histogram() -> &'static str {
    "ContentSuggestions.Feed.UserSettingsOnStart"
}

#[test]
fn user_settings_on_start_feed_not_enabled() {
    let mut f = Fixture::new();
    f.reporter
        .on_metadata_initialized(true, false, false, false, &Metadata::default());
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::FeedNotEnabled as i64,
        1,
    );
    assert_eq!(vec!["FeedNotEnabled".to_owned()], f.registered_calls());
}

#[test]
fn user_settings_on_start_feed_not_enabled_by_policy() {
    let mut f = Fixture::new();
    f.reporter
        .on_metadata_initialized(false, false, false, true, &Metadata::default());
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::FeedNotEnabledByPolicy as i64,
        1,
    );
    assert_eq!(
        vec!["FeedNotEnabledByPolicy".to_owned()],
        f.registered_calls()
    );
}

#[test]
fn user_settings_on_start_feed_not_visible_signed_out() {
    let mut f = Fixture::new();
    f.reporter
        .on_metadata_initialized(true, false, false, true, &Metadata::default());
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::FeedNotVisibleSignedOut as i64,
        1,
    );
    assert_eq!(
        vec!["FeedNotVisibleSignedOut".to_owned()],
        f.registered_calls()
    );
}

#[test]
fn user_settings_on_start_feed_not_visible_signed_in() {
    let mut f = Fixture::new();
    f.reporter
        .on_metadata_initialized(true, false, true, true, &Metadata::default());
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::FeedNotVisibleSignedIn as i64,
        1,
    );
    assert_eq!(
        vec!["FeedNotVisibleSignedIn".to_owned()],
        f.registered_calls()
    );
}

#[test]
fn user_settings_on_start_enabled_signed_out() {
    let mut f = Fixture::new();
    f.reporter
        .on_metadata_initialized(true, true, false, true, &Metadata::default());
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::SignedOut as i64,
        1,
    );
    assert_eq!(vec!["SignedOut".to_owned()], f.registered_calls());
}

#[test]
fn user_settings_on_start_waa_off_dp_off() {
    let mut f = Fixture::new();
    let mut metadata = Metadata::default();
    // Content age is within kUserSettingsMaxAge.
    let fetch_time = f.task_environment.now() - USER_SETTINGS_MAX_AGE;
    add_stream_metadata(&mut metadata, to_timestamp_millis(fetch_time));
    f.reporter
        .on_metadata_initialized(true, true, true, true, &metadata);
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::SignedInWaaOffDpOff as i64,
        1,
    );
    assert_eq!(vec!["SignedInWaaOffDpOff".to_owned()], f.registered_calls());
}

#[test]
fn user_settings_on_start_waa_on_dp_off() {
    let mut f = Fixture::new();
    let mut metadata = Metadata::default();
    // Content age is within kUserSettingsMaxAge.
    let fetch_time = f.task_environment.now();
    add_stream_metadata(&mut metadata, to_timestamp_millis(fetch_time));
    metadata.web_and_app_activity_enabled = true;
    f.reporter
        .on_metadata_initialized(true, true, true, true, &metadata);
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::SignedInWaaOnDpOff as i64,
        1,
    );
    assert_eq!(vec!["SignedInWaaOnDpOff".to_owned()], f.registered_calls());
}

#[test]
fn user_settings_on_start_waa_off_dp_on() {
    let mut f = Fixture::new();
    let mut metadata = Metadata::default();
    // Only the first stream has age less than kUserSettingsMaxAge.
    let now = f.task_environment.now();
    add_stream_metadata(&mut metadata, to_timestamp_millis(now));
    add_stream_metadata(
        &mut metadata,
        to_timestamp_millis(now - USER_SETTINGS_MAX_AGE - TimeDelta::from_secs(1)),
    );
    metadata.discover_personalization_enabled = true;
    f.reporter
        .on_metadata_initialized(true, true, true, true, &metadata);
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::SignedInWaaOffDpOn as i64,
        1,
    );
    assert_eq!(vec!["SignedInWaaOffDpOn".to_owned()], f.registered_calls());
}

#[test]
fn user_settings_on_start_waa_on_dp_on() {
    let mut f = Fixture::new();
    let mut metadata = Metadata::default();
    // Only the second stream has age less than kUserSettingsMaxAge.
    let now = f.task_environment.now();
    add_stream_metadata(
        &mut metadata,
        to_timestamp_millis(now - USER_SETTINGS_MAX_AGE - TimeDelta::from_secs(1)),
    );
    add_stream_metadata(&mut metadata, to_timestamp_millis(now));
    metadata.discover_personalization_enabled = true;
    metadata.web_and_app_activity_enabled = true;
    f.reporter
        .on_metadata_initialized(true, true, true, true, &metadata);
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::SignedInWaaOnDpOn as i64,
        1,
    );
    assert_eq!(vec!["SignedInWaaOnDpOn".to_owned()], f.registered_calls());
}

#[test]
fn user_settings_on_start_feed_data_too_old() {
    let mut f = Fixture::new();
    let mut metadata = Metadata::default();
    let fetch_time = f.task_environment.now() - USER_SETTINGS_MAX_AGE - TimeDelta::from_secs(1);
    add_stream_metadata(&mut metadata, to_timestamp_millis(fetch_time));
    f.reporter
        .on_metadata_initialized(true, true, true, true, &metadata);
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::SignedInNoRecentData as i64,
        1,
    );
    assert_eq!(
        vec!["SignedInNoRecentData".to_owned()],
        f.registered_calls()
    );
}

#[test]
fn user_settings_on_start_feed_data_from_future() {
    let mut f = Fixture::new();
    let mut metadata = Metadata::default();
    let fetch_time = f.task_environment.now() + TimeDelta::from_secs(1);
    add_stream_metadata(&mut metadata, to_timestamp_millis(fetch_time));
    f.reporter
        .on_metadata_initialized(true, true, true, true, &metadata);
    expect_unique_sample(
        user_settings_histogram(),
        UserSettingsOnStart::SignedInNoRecentData as i64,
        1,
    );
    assert_eq!(
        vec!["SignedInNoRecentData".to_owned()],
        f.registered_calls()
    );
}

#[test]
fn report_info_card() {
    let f = Fixture::new();
    f.reporter.on_info_card_track_view_started(&for_you(), 0);
    expect_unique_sample("ContentSuggestions.Feed.InfoCard.Started", 0, 1);

    f.reporter.on_info_card_viewed(&for_you(), 0);
    expect_unique_sample("ContentSuggestions.Feed.InfoCard.Viewed", 0, 1);

    f.reporter.on_info_card_dismissed_explicitly(&for_you(), 0);
    expect_unique_sample("ContentSuggestions.Feed.InfoCard.Dismissed", 0, 1);
}

#[test]
fn good_visit_scroll_good_time_spent_in_feed() {
    let mut f = Fixture::new();
    f.reporter.stream_scrolled(&for_you(), 1);
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_secs(30));
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        0,
    );

    // Passing a minute in the feed should log a Good Visit since a scroll
    // happened.
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_secs(30));
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn good_visit_good_time_spent_in_feed_scroll() {
    let mut f = Fixture::new();
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_secs(30));
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_secs(30));
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        0,
    );

    // Scrolling should log a good visit since the user already spent a minute in
    // the feed.
    f.reporter.stream_scrolled(&for_you(), 1);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn good_visit_small_times_dropped() {
    let mut f = Fixture::new();
    // Reach 59.9 seconds and a scroll.
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_secs(30));
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(
            TimeDelta::from_secs(29) + TimeDelta::from_millis(900),
        );
    f.reporter.stream_scrolled(&for_you(), 1);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        0,
    );

    // Ignore less than half a second.
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_millis(200));
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        0,
    );

    // More than half a second counts.
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_millis(501));
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn good_visit_large_times_capped() {
    let mut f = Fixture::new();
    f.reporter.stream_scrolled(&for_you(), 1);
    // Capped to 30 seconds.
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_secs(61));
    // 59 seconds so far.
    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_secs(29));
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        0,
    );

    f.reporter
        .report_stable_content_slice_visibility_time_for_good_visits(TimeDelta::from_secs(2));
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn good_visit_good_explicit_interaction_share() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::Share);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn good_visit_good_explicit_interaction_download() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedDownload);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn good_visit_good_explicit_interaction_add_to_reading_list() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::TappedAddToReadingList);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn good_visit_good_explicit_interaction_add_to_read_later() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::AddedToReadLater);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn good_visit_long_click() {
    let f = Fixture::new();
    f.reporter.open_visit_complete(TimeDelta::from_secs(9));
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        0,
    );

    f.reporter.open_visit_complete(TimeDelta::from_secs(10));
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}

#[test]
fn good_visit_only_logged_once_per_visit() {
    let mut f = Fixture::new();
    // Start with a good visit.
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::Share);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );

    // Things that would normally count as a good visit shouldn't count
    // until the next visit.
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::Share);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );

    f.fast_forward_by(TimeDelta::from_minutes(5));
    // A new visit has started and can be a good visit.
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::Share);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        2,
    );
}

#[test]
fn good_visit_state_is_persistent() {
    let mut f = Fixture::new();
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::Share);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
    f.reporter.on_enter_background();
    f.recreate_metrics_reporter();

    // This one shouldn't report a good visit.
    f.reporter
        .other_user_action(&for_you(), FeedUserActionType::Share);
    expect_bucket_count(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        FeedEngagementType::GoodVisit as i64,
        1,
    );
}
