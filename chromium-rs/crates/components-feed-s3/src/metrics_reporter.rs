// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/metrics_reporter.{h,cc}`.
//!
//! The UMA histograms and the user actions are recorded in per-thread
//! recorders, as in the other ported UMA code: [`histograms`] and
//! [`user_actions`] read them. The C++ `base::Time::Now()` and
//! `base::TimeTicks::Now()` calls read the [`TaskQueue`] that the reporter is
//! given, which is also the task runner for the load timeout.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_proto::components::feed::core::proto::v2::store::{Metadata, Metadata_StreamMetadata};
use components_feed_s1::feedstore_util::{find_metadata_for_stream, from_timestamp_millis};
use components_feed_s1::types::{
    ContentHashSet, ContentStats, LoadLatencyTimes, PersistentMetricsData, StepKind,
};
use components_feed_s2::prefs;
use components_metrics_s2::feed::core::v2::public::common_enums::{
    FeedEngagementType, FeedUserActionType,
};
use components_prefs_s2::pref_service::PrefService;
use components_signin_s3::enums::{
    user_settings_on_start_to_string, LoadStreamStatus, NetworkRequestType,
    UploadActionsBatchStatus, UploadActionsStatus, UserSettingsOnStart,
};
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::{NetworkResponseInfo, OpenActionType, StreamKind, SurfaceId};

/// If cached user setting info is older than this, it will not be reported.
pub const USER_SETTINGS_MAX_AGE: TimeDelta = TimeDelta::from_days(14);

/// Maximum time to wait before declaring a load operation failed.
/// For ContentSuggestions.Feed.UserJourney.OpenFeed.
const LOAD_TIMEOUT: TimeDelta = TimeDelta::from_secs(15);
/// For ContentSuggestions.Feed.TimeSpentInFeed, the time spent in the Feed
/// stops counting after this long without interaction.
const TIME_SPENT_IN_FEED_INTERACTION_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);
/// The maximum time between sequential interactions with the feed that are
/// considered as a single visit.
const VISIT_TIMEOUT: TimeDelta = TimeDelta::from_minutes(5);
/// A feed visit is "good" if the user spends at least this much time in the feed
/// and scrolls at least once.
const GOOD_TIME_IN_FEED: TimeDelta = TimeDelta::from_minutes(1);
/// A feed visit is "good" if the user spends at least this much time in an
/// article.
const LONG_OPEN_TIME: TimeDelta = TimeDelta::from_secs(10);
/// When calculating time spent in feed for good visits, drop periods of
/// viewport-stable feed viewing shorter than this.
const MIN_STABLE_CONTENT_SLICE_VISIBILITY_TIME: TimeDelta = TimeDelta::from_millis(500);
/// When calculating time spent in feed for good visits, cap long periods of
/// viewport-stable feed viewing to this time.
const MAX_STABLE_CONTENT_SLICE_VISIBILITY_TIME: TimeDelta = TimeDelta::from_secs(30);
/// The scroll distance, in dp, that makes a stream engaged. About 1 inch.
const MIN_SCROLL_THRESHOLD_DP: i32 = 160;
/// `kMaxSuggestionsTotal`: the upper bound of the exact linear histograms of
/// the suggestions. The recorder keeps no bounds, so only the value is here.
pub const MAX_SUGGESTIONS_TOTAL: i32 = 50;

/// The stream kinds that the reporter tracks, `kStreamKinds`.
const STREAM_KINDS: [StreamKind; 1] = [StreamKind::ForYou];

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
    static USER_ACTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The histogram samples that this thread has recorded. The clone shares the
/// same samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// The user actions that this thread has recorded, in order.
pub fn user_actions() -> Vec<String> {
    USER_ACTIONS.with(|actions| actions.borrow().clone())
}

/// Forgets the samples and user actions of this thread, so that a test starts
/// from nothing.
#[cfg(test)]
pub(crate) fn reset_recorded_for_test() {
    HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
    USER_ACTIONS.with(|actions| actions.borrow_mut().clear());
}

// Stands in for the `base::UmaHistogram*` functions.
fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

// Stands in for `base::UmaHistogramBoolean`.
fn record_bool(name: &str, value: bool) {
    record(name, i64::from(value));
}

// Stands in for the `base::UmaHistogram*Times` functions, which record
// milliseconds.
fn record_time(name: &str, delta: TimeDelta) {
    record(name, delta.in_millis());
}

// Stands in for `base::RecordAction(base::UserMetricsAction(name))`.
fn record_action(name: &str) {
    USER_ACTIONS.with(|actions| actions.borrow_mut().push(name.to_owned()));
}

/// `base::TimeDelta` and `base::Time` have no time zone. This is the part of
/// `base::Time::LocalMidnight()` that the reporter uses.
pub trait LocalTimeZone {
    /// `Time::LocalMidnight()`: the midnight of the local day of `time`.
    fn local_midnight(&self, time: Time) -> Time;
}

/// A time zone that is UTC: the local midnight is the UTC midnight.
#[derive(Clone, Copy, Debug, Default)]
pub struct UtcTimeZone;

impl LocalTimeZone for UtcTimeZone {
    fn local_midnight(&self, time: Time) -> Time {
        let day = TimeDelta::from_days(1).in_micros();
        let since_origin = time.since_origin().in_micros();
        let midnight = since_origin.div_euclid(day) * day;
        Time::from_origin(TimeDelta::from_micros(midnight))
    }
}

/// `MetricsReporter::Delegate`. The reporter does not own it.
pub trait Delegate {
    fn register_feed_user_settings_field_trial(&mut self, group: &str);
}

/// `MetricsReporter::LoadStreamResultSummary`.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadStreamResultSummary {
    pub load_from_store_status: LoadStreamStatus,
    pub final_status: LoadStreamStatus,
    pub is_initial_load: bool,
    pub stream_metadata: Option<Metadata_StreamMetadata>,
}

impl Default for LoadStreamResultSummary {
    fn default() -> Self {
        Self {
            load_from_store_status: LoadStreamStatus::NoStatus,
            final_status: LoadStreamStatus::NoStatus,
            is_initial_load: false,
            stream_metadata: None,
        }
    }
}

/// `MetricsReporter::StreamStats`: state replicated for reporting per-stream-type
/// metrics.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct StreamStats {
    engaged_simple_reported: bool,
    engaged_reported: bool,
    scrolled_reported: bool,
}

/// `MetricsReporter::SurfaceWaiting`: the time a surface was opened, for
/// surfaces still waiting for content.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceWaiting {
    pub stream_type: StreamType,
    pub wait_start: TimeTicks,
}

impl SurfaceWaiting {
    pub fn new(stream_type: StreamType, wait_start: TimeTicks) -> Self {
        Self {
            stream_type,
            wait_start,
        }
    }
}

/// The surfaces that wait for content. The load timeout holds a `Weak` to this
/// map, so that it does nothing once the reporter is gone.
type SurfacesWaitingForContent = BTreeMap<SurfaceId, SurfaceWaiting>;

/// `MetricsReporter::GoodVisitState`. The data is shared with the reporter, which
/// reads and writes it for the preferences.
struct GoodVisitState {
    data: Rc<RefCell<PersistentMetricsData>>,
    clock: Rc<dyn Clock>,
}

impl GoodVisitState {
    fn new(data: Rc<RefCell<PersistentMetricsData>>, clock: Rc<dyn Clock>) -> Self {
        Self { data, clock }
    }

    fn on_scroll(&self) {
        self.extend_or_start_new_visit();
        let mut data = self.data.borrow_mut();
        data.did_scroll_in_visit = true;
        if data.time_in_feed_for_good_visit >= GOOD_TIME_IN_FEED {
            maybe_report_good_visit(&mut data);
        }
    }

    fn on_good_explicit_interaction(&self) {
        self.extend_or_start_new_visit();
        maybe_report_good_visit(&mut self.data.borrow_mut());
    }

    fn on_open_complete(&self, open_duration: TimeDelta) {
        if open_duration >= LONG_OPEN_TIME {
            maybe_report_good_visit(&mut self.data.borrow_mut());
        }
    }

    fn add_time_in_feed(&self, time: TimeDelta) {
        if time < MIN_STABLE_CONTENT_SLICE_VISIBILITY_TIME {
            return;
        }
        let time = std::cmp::min(time, MAX_STABLE_CONTENT_SLICE_VISIBILITY_TIME);

        self.extend_or_start_new_visit();

        let mut data = self.data.borrow_mut();
        data.time_in_feed_for_good_visit += time;
        if data.did_scroll_in_visit && data.time_in_feed_for_good_visit >= GOOD_TIME_IN_FEED {
            maybe_report_good_visit(&mut data);
        }
    }

    fn extend_or_start_new_visit(&self) {
        let now = self.clock.now();
        let mut data = self.data.borrow_mut();

        // Reset visit state if enough time has passed since visit_end.
        if now - data.visit_end >= VISIT_TIMEOUT {
            reset_visit(&mut data);
        }

        if data.visit_start.is_null() {
            data.visit_start = now;
        }
        data.visit_end = now;
    }
}

fn maybe_report_good_visit(data: &mut PersistentMetricsData) {
    if data.did_report_good_visit {
        return;
    }
    report_combined_engagement_type_histogram(FeedEngagementType::GoodVisit);
    data.did_report_good_visit = true;
}

fn reset_visit(data: &mut PersistentMetricsData) {
    data.visit_start = Time::default();
    data.visit_end = Time::default();
    data.did_report_good_visit = false;
    data.time_in_feed_for_good_visit = TimeDelta::ZERO;
    data.did_scroll_in_visit = false;
}

/// `HistogramReplacement`: the part of the histogram names for a stream type.
fn histogram_replacement(stream_type: &StreamType) -> &'static str {
    match stream_type.get_kind() {
        StreamKind::ForYou => "Feed.",
        StreamKind::Unknown => {
            debug_assert!(false, "unknown feed kind");
            "Feed."
        }
    }
}

fn report_engagement_type_histogram(stream_type: &StreamType, engagement_type: FeedEngagementType) {
    record(
        &format!(
            "ContentSuggestions.{}EngagementType",
            histogram_replacement(stream_type)
        ),
        engagement_type as i64,
    );
}

fn report_combined_engagement_type_histogram(engagement_type: FeedEngagementType) {
    record(
        "ContentSuggestions.Feed.AllFeeds.EngagementType",
        engagement_type as i64,
    );
}

fn report_content_suggestions_opened(stream_type: &StreamType, index_in_stream: i32) {
    match stream_type.get_kind() {
        StreamKind::ForYou => record(
            "NewTabPage.ContentSuggestions.Opened",
            i64::from(index_in_stream),
        ),
        StreamKind::Unknown => debug_assert!(false, "unknown feed kind"),
    }
}

fn report_user_action_histogram(action_type: FeedUserActionType) {
    record("ContentSuggestions.Feed.UserActions", action_type as i64);
}

/// `LoadLatencyStepName`: the name of a step in the load latency log.
pub fn load_latency_step_name(kind: StepKind) -> &'static str {
    match kind {
        StepKind::TaskExecution => "TaskStart",
        StepKind::LoadFromStore => "LoadFromStore",
        StepKind::UploadActions => "ActionUpload",
        StepKind::QueryRequest => "QueryRequest",
        StepKind::StreamViewed => "StreamView",
    }
}

fn report_content_lifetime_stale_age(content_lifetime_stale_age: TimeDelta) {
    if content_lifetime_stale_age == TimeDelta::ZERO {
        record_bool(
            "ContentSuggestions.Feed.ContentLifetime.StaleAgeIsPresent",
            false,
        );
        return;
    }
    record_bool(
        "ContentSuggestions.Feed.ContentLifetime.StaleAgeIsPresent",
        true,
    );
    record_time(
        "ContentSuggestions.Feed.ContentLifetime.StaleAge",
        content_lifetime_stale_age,
    );
}

fn report_content_lifetime_invalid_age(content_lifetime_invalid_age: TimeDelta) {
    if content_lifetime_invalid_age == TimeDelta::ZERO {
        record_bool(
            "ContentSuggestions.Feed.ContentLifetime.InvalidAgeIsPresent",
            false,
        );
        return;
    }
    record_bool(
        "ContentSuggestions.Feed.ContentLifetime.InvalidAgeIsPresent",
        true,
    );
    record_time(
        "ContentSuggestions.Feed.ContentLifetime.InvalidAge",
        content_lifetime_invalid_age,
    );
}

/// `NetworkRequestTypeUmaName`: the name of a request type in the histograms.
pub fn network_request_type_uma_name(request_type: NetworkRequestType) -> &'static str {
    match request_type {
        NetworkRequestType::FeedQuery => "FeedQuery",
        NetworkRequestType::UploadActions => "UploadActions",
        NetworkRequestType::NextPage => "NextPage",
        NetworkRequestType::QueryInteractiveFeed => "QueryInteractiveFeed",
        NetworkRequestType::QueryBackgroundFeed => "QueryBackgroundFeed",
        NetworkRequestType::QueryNextPage => "QueryNextPage",
    }
}

fn info_card_action_uma_name(stream_type: &StreamType, action_name: &str) -> String {
    format!(
        "ContentSuggestions.{}InfoCard.{}",
        histogram_replacement(stream_type),
        action_name
    )
}

/// `GetUserSettingsOnStart`. `now` is `base::Time::Now()`.
fn get_user_settings_on_start(
    is_enabled_by_enterprise_policy: bool,
    is_feed_visible: bool,
    is_signed_in: bool,
    is_enabled: bool,
    metadata: &Metadata,
    now: Time,
) -> UserSettingsOnStart {
    if !is_enabled_by_enterprise_policy {
        return UserSettingsOnStart::FeedNotEnabledByPolicy;
    }
    if !is_enabled {
        return UserSettingsOnStart::FeedNotEnabled;
    }
    if !is_feed_visible {
        if is_signed_in {
            return UserSettingsOnStart::FeedNotVisibleSignedIn;
        }
        return UserSettingsOnStart::FeedNotVisibleSignedOut;
    }
    if !is_signed_in {
        return UserSettingsOnStart::SignedOut;
    }

    let mut has_recent_data = false;
    for stream_meta in &metadata.stream_metadata {
        let delta = now - from_timestamp_millis(stream_meta.last_fetch_time_millis);
        if delta >= TimeDelta::ZERO && delta <= USER_SETTINGS_MAX_AGE {
            has_recent_data = true;
        }
    }

    if !has_recent_data {
        return UserSettingsOnStart::SignedInNoRecentData;
    }

    if metadata.web_and_app_activity_enabled {
        if metadata.discover_personalization_enabled {
            UserSettingsOnStart::SignedInWaaOnDpOn
        } else {
            UserSettingsOnStart::SignedInWaaOnDpOff
        }
    } else if metadata.discover_personalization_enabled {
        UserSettingsOnStart::SignedInWaaOffDpOn
    } else {
        UserSettingsOnStart::SignedInWaaOffDpOff
    }
}

/// `IsGoodExplicitInteraction`.
fn is_good_explicit_interaction(action: FeedUserActionType) -> bool {
    matches!(
        action,
        FeedUserActionType::AddedToReadLater
            | FeedUserActionType::TappedFollowButton
            | FeedUserActionType::Share
            | FeedUserActionType::TappedAddToReadingList
            | FeedUserActionType::TappedDownload
            | FeedUserActionType::TappedOpenInNewIncognitoTab
    )
}

/// `feed::MetricsReporter`: reports UMA metrics for the feed.
pub struct MetricsReporter {
    profile_prefs: Rc<PrefService>,
    // Not owned, as the C++ delegate is not owned.
    delegate: Option<Weak<RefCell<dyn Delegate>>>,
    task_runner: TaskQueue,
    // Shared with `good_visit_state` and with the load timeouts, which hold it
    // weakly.
    clock: Rc<dyn Clock>,
    zone: Rc<dyn LocalTimeZone>,

    for_you_stats: StreamStats,
    combined_stats: StreamStats,

    // State below here is shared between all stream types.
    //
    // Persistent data stored in prefs. Data is read in the constructor, and then
    // written back to prefs on backgrounding.
    persistent_data: Rc<RefCell<PersistentMetricsData>>,

    visit_start_time: TimeTicks,

    // The time a surface was opened, for surfaces still waiting for content.
    surfaces_waiting_for_content: Rc<RefCell<SurfacesWaitingForContent>>,

    // For tracking time spent in the Feed.
    time_in_feed_start: Option<TimeTicks>,
    // Non-null only directly after a stream load.
    load_latencies: Option<Box<LoadLatencyTimes>>,

    good_visit_state: GoodVisitState,
}

impl MetricsReporter {
    /// `kUnknownCardIndex`: for 'index_in_stream' parameters, when the card index
    /// is unknown.
    pub const UNKNOWN_CARD_INDEX: i32 = i32::MAX;

    /// `MetricsReporter(PrefService* profile_prefs)`. The reporter takes the
    /// clock and the task runner from `task_runner`, which is the queue of the
    /// thread that the reporter runs on.
    pub fn new(
        profile_prefs: Rc<PrefService>,
        task_runner: TaskQueue,
        zone: Rc<dyn LocalTimeZone>,
    ) -> Self {
        let clock: Rc<dyn Clock> = Rc::new(task_runner.clone());
        let persistent_data = Rc::new(RefCell::new(PersistentMetricsData::default()));
        let good_visit_state = GoodVisitState::new(persistent_data.clone(), clock.clone());
        let reporter = Self {
            profile_prefs,
            delegate: None,
            task_runner,
            clock,
            zone,
            for_you_stats: StreamStats::default(),
            combined_stats: StreamStats::default(),
            persistent_data,
            visit_start_time: TimeTicks::default(),
            surfaces_waiting_for_content: Rc::new(RefCell::new(BTreeMap::new())),
            time_in_feed_start: None,
            load_latencies: None,
            good_visit_state,
        };
        let loaded = prefs::get_persistent_metrics_data(&reporter.profile_prefs);
        *reporter.persistent_data.borrow_mut() = loaded;
        reporter.report_persistent_data_if_day_is_done();
        reporter
    }

    /// `Initialize(Delegate*)`: the two-step initialization, required for the
    /// circular dependency.
    pub fn initialize(&mut self, delegate: Weak<RefCell<dyn Delegate>>) {
        self.delegate = Some(delegate);
    }

    pub fn on_metadata_initialized(
        &mut self,
        is_enabled_by_enterprise_policy: bool,
        is_feed_visible: bool,
        is_signed_in: bool,
        is_enabled: bool,
        metadata: &Metadata,
    ) {
        let settings = get_user_settings_on_start(
            is_enabled_by_enterprise_policy,
            is_feed_visible,
            is_signed_in,
            is_enabled,
            metadata,
            self.clock.now(),
        );
        // The delegate is not owned. If it is gone, the field trial is not
        // registered.
        if let Some(delegate) = self.delegate.as_ref().and_then(Weak::upgrade) {
            delegate
                .borrow_mut()
                .register_feed_user_settings_field_trial(user_settings_on_start_to_string(
                    settings,
                ));
        }
        record(
            "ContentSuggestions.Feed.UserSettingsOnStart",
            settings as i64,
        );
    }

    /// Called when Chrome is entering the background.
    pub fn on_enter_background(&mut self) {
        self.finalize_metrics();
    }

    // Engagement Tracking.

    fn record_interaction(&mut self, stream_type: &StreamType) {
        self.record_engagement(stream_type, 0, true);
        report_engagement_type_histogram(stream_type, FeedEngagementType::FeedInteracted);
        report_combined_engagement_type_histogram(FeedEngagementType::FeedInteracted);
    }

    fn log_content_stats(&self, stream_type: &StreamType, content_stats: &ContentStats) {
        // Don't report anything if there's no content.
        if content_stats.card_count == 0 {
            return;
        }

        record(
            &format!(
                "ContentSuggestions.{}StreamContentSizeKB",
                histogram_replacement(stream_type)
            ),
            i64::from(content_stats.total_content_frame_size_bytes / 1024),
        );
    }

    fn track_time_spent_in_feed(&mut self, interacted_or_scrolled: bool) {
        if let Some(start) = self.time_in_feed_start {
            self.report_persistent_data_if_day_is_done();
            let elapsed = self.clock.now_ticks() - start;
            let mut data = self.persistent_data.borrow_mut();
            data.accumulated_time_spent_in_feed +=
                std::cmp::min(TIME_SPENT_IN_FEED_INTERACTION_TIMEOUT, elapsed);
            self.time_in_feed_start = None;
        }

        if interacted_or_scrolled {
            self.time_in_feed_start = Some(self.clock.now_ticks());
        }
    }

    fn finalize_visit(&mut self) {
        let mut has_engagement = false;
        for stream_kind in STREAM_KINDS {
            let data = self.for_stream(&StreamType::new(stream_kind));
            if !data.engaged_simple_reported {
                continue;
            }
            has_engagement = true;
            data.engaged_reported = false;
            data.engaged_simple_reported = false;
            data.scrolled_reported = false;
        }
        if has_engagement {
            self.track_time_spent_in_feed(false);
        }
        self.combined_stats.engaged_reported = false;
        self.combined_stats.engaged_simple_reported = false;
        self.combined_stats.scrolled_reported = false;
    }

    fn record_engagement(
        &mut self,
        stream_type: &StreamType,
        scroll_distance_dp: i32,
        interacted: bool,
    ) {
        // For i32::MIN the wrapped value stays negative.
        let scroll_distance_dp = scroll_distance_dp.wrapping_abs();
        // Determine if this interaction is part of a new feed 'visit'.
        let now = self.clock.now_ticks();
        if now - self.visit_start_time > VISIT_TIMEOUT {
            self.finalize_visit();
        }
        // Reset the last active time for visit measurement.
        self.visit_start_time = now;

        self.track_time_spent_in_feed(true);

        let data = self.for_stream(stream_type);
        // Report the user as engaged-simple if they have scrolled any amount or
        // interacted with the card, and we have not already reported it for this
        // chrome run.
        let report_simple = !data.engaged_simple_reported && (scroll_distance_dp > 0 || interacted);
        if report_simple {
            data.engaged_simple_reported = true;
        }
        // Report the user as engaged if they have scrolled more than the threshold
        // or interacted with the card, and we have not already reported it this
        // chrome run.
        let report_engaged =
            !data.engaged_reported && (scroll_distance_dp > MIN_SCROLL_THRESHOLD_DP || interacted);
        if report_engaged {
            data.engaged_reported = true;
        }

        if report_simple {
            report_engagement_type_histogram(stream_type, FeedEngagementType::FeedEngagedSimple);
            if !self.combined_stats.engaged_simple_reported {
                report_combined_engagement_type_histogram(FeedEngagementType::FeedEngagedSimple);
                self.combined_stats.engaged_simple_reported = true;
            }
        }
        if report_engaged {
            report_engagement_type_histogram(stream_type, FeedEngagementType::FeedEngaged);
            if !self.combined_stats.engaged_reported {
                report_combined_engagement_type_histogram(FeedEngagementType::FeedEngaged);
                self.combined_stats.engaged_reported = true;
            }
        }
    }

    pub fn stream_scroll_start(&mut self) {
        // Note that `track_time_spent_in_feed` is called as a result of
        // `stream_scrolled` as well. Tracking the start of scroll events ensures we
        // don't miss out on long and slow scrolling.
        self.track_time_spent_in_feed(true);
    }

    /// Indicates the user scrolled the feed by `distance_dp` and then stopped
    /// scrolling.
    pub fn stream_scrolled(&mut self, stream_type: &StreamType, distance_dp: i32) {
        self.record_engagement(stream_type, distance_dp, false);

        let data = self.for_stream(stream_type);
        if !data.scrolled_reported {
            data.scrolled_reported = true;
            report_engagement_type_histogram(stream_type, FeedEngagementType::FeedScrolled);
            if !self.combined_stats.scrolled_reported {
                report_combined_engagement_type_histogram(FeedEngagementType::FeedScrolled);
                self.combined_stats.scrolled_reported = true;
            }
        }

        self.good_visit_state.on_scroll();
    }

    pub fn content_slice_viewed(
        &self,
        stream_type: &StreamType,
        index_in_stream: i32,
        stream_slice_count: i32,
    ) {
        match stream_type.get_kind() {
            StreamKind::ForYou => record(
                "NewTabPage.ContentSuggestions.Shown",
                i64::from(index_in_stream),
            ),
            StreamKind::Unknown => debug_assert!(false, "unknown feed kind"),
        }

        // Wrapping subtraction: for i32::MIN the difference wraps around.
        if index_in_stream == stream_slice_count.wrapping_sub(1) {
            record(
                &format!(
                    "ContentSuggestions.{}ReachedEndOfFeed",
                    histogram_replacement(stream_type)
                ),
                i64::from(stream_slice_count),
            );
        }
    }

    pub fn feed_viewed(&mut self, surface_id: SurfaceId) {
        if let Some(mut load_latencies) = self.load_latencies.take() {
            load_latencies.step_complete(StepKind::StreamViewed, self.clock.now_ticks());
        }
        self.report_open_feed_if_needed(surface_id, true);
        self.good_visit_state.extend_or_start_new_visit();
    }

    pub fn open_action(
        &mut self,
        stream_type: &StreamType,
        index_in_stream: i32,
        action_type: OpenActionType,
    ) {
        match action_type {
            OpenActionType::Default => {
                report_user_action_histogram(FeedUserActionType::TappedOnCard);
                record_action("ContentSuggestions.Feed.CardAction.Open");
            }
            OpenActionType::NewTab => {
                report_user_action_histogram(FeedUserActionType::TappedOpenInNewTab);
                record_action("ContentSuggestions.Feed.CardAction.OpenInNewTab");
            }
            OpenActionType::NewTabInGroup => {
                report_user_action_histogram(FeedUserActionType::TappedOpenInNewTabInGroup);
                record_action("ContentSuggestions.Feed.CardAction.OpenInNewTabInGroup");
            }
        }
        report_content_suggestions_opened(stream_type, index_in_stream);
        self.record_interaction(stream_type);
        self.good_visit_state.extend_or_start_new_visit();
    }

    pub fn open_visit_complete(&self, visit_time: TimeDelta) {
        record_time("ContentSuggestions.Feed.VisitDuration", visit_time);

        self.good_visit_state.on_open_complete(visit_time);
    }

    /// `OtherUserAction(const StreamType&, FeedUserActionType)`.
    pub fn other_user_action(&mut self, stream_type: &StreamType, action_type: FeedUserActionType) {
        if is_good_explicit_interaction(action_type) {
            self.good_visit_state.on_good_explicit_interaction();
        }

        report_user_action_histogram(action_type);
        match action_type {
            FeedUserActionType::TappedOnCard
            | FeedUserActionType::TappedOpenInNewTab
            | FeedUserActionType::TappedOpenInNewTabInGroup => {
                debug_assert!(false, "This should be reported with OpenAction() instead");
            }
            FeedUserActionType::ShownCardDeprecated => {
                debug_assert!(false, "deprecated");
            }
            FeedUserActionType::OpenedFeedSurface => {
                debug_assert!(
                    false,
                    "This should be reported with SurfaceOpened() instead"
                );
            }
            FeedUserActionType::TappedSendFeedback => {
                record_action("ContentSuggestions.Feed.CardAction.SendFeedback");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedLearnMore => {
                record_action("ContentSuggestions.Feed.CardAction.LearnMore");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedHideStory => {
                // Not visible to client code, so not yet used (crbug.com/40708979).
                record_action("ContentSuggestions.Feed.CardAction.HideStory");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedNotInterestedIn => {
                // Not visible to client code, so not yet used (crbug.com/40708979).
                record_action("ContentSuggestions.Feed.CardAction.NotInterestedIn");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedManageInterests => {
                record_action("ContentSuggestions.Feed.CardAction.ManageInterests");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedDownload => {
                record_action("ContentSuggestions.Feed.CardAction.Download");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedAddToReadingList => {
                record_action("ContentSuggestions.Feed.CardAction.ReadLater");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::OpenedContextMenu => {
                record_action("ContentSuggestions.Feed.CardAction.ContextMenu");
            }
            FeedUserActionType::TappedOpenInNewIncognitoTab => {
                record_action("ContentSuggestions.Feed.CardAction.OpenInNewIncognitoTab");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedManageActivity => {
                record_action("ContentSuggestions.Feed.CardAction.ManageActivity");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedManageReactions => {
                record_action("ContentSuggestions.Feed.CardAction.ManageReactions");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::Share => {
                record_action("ContentSuggestions.Feed.CardAction.Share");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedManage => {
                record_action("ContentSuggestions.Feed.CardAction.Manage");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedManageHidden => {
                record_action("ContentSuggestions.Feed.CardAction.ManageHidden");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::TappedManageFollowing => {
                record_action("ContentSuggestions.Feed.CardAction.ManageFollowing");
                self.record_interaction(stream_type);
            }
            FeedUserActionType::AddedToReadLater
            | FeedUserActionType::TappedFollowButton
            | FeedUserActionType::EphemeralChange
            | FeedUserActionType::EphemeralChangeRejected
            | FeedUserActionType::TappedTurnOn
            | FeedUserActionType::TappedTurnOff
            | FeedUserActionType::ClosedContextMenu
            | FeedUserActionType::EphemeralChangeCommited
            | FeedUserActionType::OpenedDialog
            | FeedUserActionType::ClosedDialog
            | FeedUserActionType::ShowSnackbar
            | FeedUserActionType::OpenedNativeActionSheet
            | FeedUserActionType::OpenedNativeContextMenu
            | FeedUserActionType::ClosedNativeContextMenu
            | FeedUserActionType::OpenedNativePulldownMenu
            | FeedUserActionType::ClosedNativePulldownMenu
            | FeedUserActionType::TappedFollowOnManagementSurface
            | FeedUserActionType::TappedUnfollowOnManagementSurface
            | FeedUserActionType::TappedFollowOnFollowAccelerator
            | FeedUserActionType::TappedFollowTryAgainOnSnackbar
            | FeedUserActionType::TappedRefollowAfterUnfollowOnSnackbar
            | FeedUserActionType::TappedUnfollowTryAgainOnSnackbar
            | FeedUserActionType::TappedDiscoverFeedPreview
            | FeedUserActionType::OpenedAutoplaySettings
            | FeedUserActionType::TappedUnfollowButton
            | FeedUserActionType::TappedGoToFeedOnSnackbar
            | FeedUserActionType::FollowingFeedSelectedGroupByPublisher
            | FeedUserActionType::FollowingFeedSelectedSortByLatest
            | FeedUserActionType::TappedFollowOnRecommendationFollowAccelerator
            | FeedUserActionType::TappedRefreshFollowingFeedOnSnackbar
            | FeedUserActionType::NonSwipeManualRefresh => {
                // Nothing additional for these actions. Note that some of these are iOS
                // only.
            }
        }
    }

    /// `OtherUserAction(FeedUserActionType)`: the overload without a stream type.
    pub fn other_user_action_without_stream(&mut self, action_type: FeedUserActionType) {
        if is_good_explicit_interaction(action_type) {
            self.good_visit_state.on_good_explicit_interaction();
        }

        report_user_action_histogram(action_type);
        match action_type {
            FeedUserActionType::TappedManageInterests => {
                record_action("ContentSuggestions.Feed.CardAction.ManageInterests");
            }
            FeedUserActionType::TappedManageActivity => {
                record_action("ContentSuggestions.Feed.CardAction.ManageActivity");
            }
            FeedUserActionType::TappedManageHidden => {
                record_action("ContentSuggestions.Feed.CardAction.ManageHidden");
            }
            FeedUserActionType::TappedManageFollowing => {
                record_action("ContentSuggestions.Feed.CardAction.ManageFollowing");
            }
            FeedUserActionType::TappedLearnMore => {
                record_action("ContentSuggestions.Feed.CardAction.LearnMore");
            }
            _ => {}
        }
    }

    pub fn report_stable_content_slice_visibility_time_for_good_visits(&self, delta: TimeDelta) {
        self.good_visit_state.add_time_in_feed(delta);
    }

    /// Called when the Feed surface is opened.
    pub fn surface_opened(&mut self, stream_type: &StreamType, surface_id: SurfaceId) {
        self.report_persistent_data_if_day_is_done();
        self.surfaces_waiting_for_content
            .borrow_mut()
            .entry(surface_id)
            .or_insert_with(|| SurfaceWaiting::new(*stream_type, self.clock.now_ticks()));
        report_user_action_histogram(FeedUserActionType::OpenedFeedSurface);

        let surfaces = self.get_weak_ptr();
        let clock = Rc::downgrade(&self.clock);
        // The timer does nothing once the reporter is destroyed, as a
        // `base::WeakPtr` does.
        let _ = self.task_runner.post_delayed(LOAD_TIMEOUT, move || {
            if let (Some(surfaces), Some(clock)) = (surfaces.upgrade(), clock.upgrade()) {
                report_open_feed_if_needed_in(&surfaces, clock.now_ticks(), surface_id, false);
            }
        });
    }

    /// Called when the Feed surface is closed.
    pub fn surface_closed(&mut self, surface_id: SurfaceId) {
        self.report_open_feed_if_needed(surface_id, false);
    }

    fn finalize_metrics(&mut self) {
        self.finalize_visit();
        let waiting: Vec<SurfaceId> = self
            .surfaces_waiting_for_content
            .borrow()
            .keys()
            .copied()
            .collect();
        for surface_id in waiting {
            self.report_open_feed_if_needed(surface_id, false);
        }
        let data = *self.persistent_data.borrow();
        prefs::set_persistent_metrics_data(&data, &self.profile_prefs);
    }

    fn report_open_feed_if_needed(&self, surface_id: SurfaceId, success: bool) {
        report_open_feed_if_needed_in(
            &self.surfaces_waiting_for_content,
            self.clock.now_ticks(),
            surface_id,
            success,
        );
    }

    /// `GetWeakPtr()`. The C++ returns a `WeakPtr` to the reporter. The load
    /// timeout only needs the surfaces that wait for content, so this returns a
    /// `Weak` to that map. It stops working when the reporter is destroyed, as the
    /// `WeakPtr` does.
    fn get_weak_ptr(&self) -> Weak<RefCell<SurfacesWaitingForContent>> {
        Rc::downgrade(&self.surfaces_waiting_for_content)
    }

    /// `NetworkRequestComplete`. Static in C++.
    pub fn network_request_complete(
        request_type: NetworkRequestType,
        response_info: &NetworkResponseInfo,
    ) {
        let request_name = network_request_type_uma_name(request_type);
        record(
            &format!(
                "ContentSuggestions.Feed.Network.ResponseStatus.{}",
                request_name
            ),
            i64::from(response_info.status_code),
        );
        record_time(
            &format!("ContentSuggestions.Feed.Network.Duration.{}", request_name),
            response_info.fetch_duration,
        );
        record(
            &format!(
                "ContentSuggestions.Feed.Network.CompressedResponseSizeKB.{}",
                request_name
            ),
            i64::try_from(response_info.encoded_size_bytes / 1024).unwrap_or(i64::MAX),
        );
    }

    /// `OnLoadStream`. `load_latencies` may be absent, as the C++ `unique_ptr`
    /// may be null.
    pub fn on_load_stream(
        &mut self,
        stream_type: &StreamType,
        result_summary: &LoadStreamResultSummary,
        content_stats: &ContentStats,
        load_latencies: Option<Box<LoadLatencyTimes>>,
    ) {
        let load_from_store_status = result_summary.load_from_store_status;
        let final_status = result_summary.final_status;
        let is_initial_load = result_summary.is_initial_load;
        let stream_metadata = &result_summary.stream_metadata;
        self.load_latencies = load_latencies;

        let load_type_name = if is_initial_load {
            "Initial"
        } else {
            "ManualRefresh"
        };
        record(
            &format!(
                "ContentSuggestions.{}LoadStreamStatus.{}",
                histogram_replacement(stream_type),
                load_type_name
            ),
            final_status as i64,
        );

        if let Some(stream_metadata) = stream_metadata {
            let content_lifetime = stream_metadata.content_lifetime();
            report_content_lifetime_stale_age(TimeDelta::from_millis(
                content_lifetime.stale_age_ms,
            ));
            report_content_lifetime_invalid_age(TimeDelta::from_millis(
                content_lifetime.invalid_age_ms,
            ));
        }

        if !is_initial_load {
            return;
        }

        if load_from_store_status != LoadStreamStatus::NoStatus {
            record(
                &format!(
                    "ContentSuggestions.{}LoadStreamStatus.InitialFromStore",
                    histogram_replacement(stream_type)
                ),
                load_from_store_status as i64,
            );
        }

        self.log_content_stats(stream_type, content_stats);
    }

    pub fn on_background_refresh(&self, stream_type: &StreamType, final_status: LoadStreamStatus) {
        record(
            &format!(
                "ContentSuggestions.{}LoadStreamStatus.BackgroundRefresh",
                histogram_replacement(stream_type)
            ),
            final_status as i64,
        );
    }

    pub fn on_manual_refresh(
        &self,
        stream_type: &StreamType,
        metadata: &Metadata,
        content_hashes: &ContentHashSet,
    ) {
        if !stream_type.is_for_you() {
            return;
        }
        let Some(stream_metadata) = find_metadata_for_stream(metadata, stream_type) else {
            return;
        };

        record_time(
            "ContentSuggestions.Feed.ManualRefreshInterval",
            self.clock.now() - from_timestamp_millis(stream_metadata.last_fetch_time_millis),
        );

        let mut viewed_count: i64 = 0;
        let mut viewed_percentage: i64 = 0;
        let original_count =
            i64::try_from(content_hashes.original_hashes().len()).unwrap_or(i64::MAX);
        if original_count > 0 {
            viewed_count =
                i64::try_from(stream_metadata.viewed_content_hashes.len()).unwrap_or(i64::MAX);
            viewed_percentage = 100 * viewed_count / original_count;
        }

        record(
            "ContentSuggestions.Feed.ViewedCardCountAtManualRefresh",
            viewed_count,
        );

        record(
            "ContentSuggestions.Feed.ViewedCardPercentageAtManualRefresh",
            viewed_percentage,
        );
    }

    pub fn on_load_more_begin(&self, _stream_type: &StreamType, _surface_id: SurfaceId) {}

    pub fn on_load_more(
        &self,
        stream_type: &StreamType,
        status: LoadStreamStatus,
        content_stats: &ContentStats,
    ) {
        record(
            "ContentSuggestions.Feed.LoadStreamStatus.LoadMore",
            status as i64,
        );
        self.log_content_stats(stream_type, content_stats);
    }

    /// `OnResourceFetched`. Static in C++.
    pub fn on_resource_fetched(net_error_or_http_status: i32) {
        record(
            "ContentSuggestions.Feed.ResourceFetchStatus",
            i64::from(net_error_or_http_status),
        );
    }

    /// `OnUploadActionsBatch`. Static in C++.
    pub fn on_upload_actions_batch(status: UploadActionsBatchStatus) {
        record(
            "ContentSuggestions.Feed.UploadActionsBatchStatus",
            status as i64,
        );
    }

    pub fn on_upload_actions(&self, status: UploadActionsStatus) {
        record("ContentSuggestions.Feed.UploadActionsStatus", status as i64);
    }

    /// `ActivityLoggingEnabled`. Static in C++.
    pub fn activity_logging_enabled(response_has_logging_enabled: bool) {
        record_bool(
            "ContentSuggestions.Feed.ActivityLoggingEnabled",
            response_has_logging_enabled,
        );
    }

    /// `NoticeCardFulfilled`. Static in C++.
    pub fn notice_card_fulfilled(response_has_notice_card: bool) {
        record_bool(
            "ContentSuggestions.Feed.NoticeCardFulfilled2",
            response_has_notice_card,
        );
    }

    fn report_persistent_data_if_day_is_done(&self) {
        // Reset the persistent data if 24 hours have elapsed, or if it has never
        // been initialized.
        let mut reset_data = false;
        let current_day_start = self.persistent_data.borrow().current_day_start;
        if current_day_start.is_null() {
            reset_data = true;
        } else {
            // Report metrics if 24 hours have passed since the day started.
            let since_day_start = self.clock.now() - current_day_start;
            if since_day_start > TimeDelta::from_days(1)
                // Allow up to 1 hour of negative delta, for expected clock changes.
                || since_day_start < -TimeDelta::from_hours(1)
            {
                let accumulated = self.persistent_data.borrow().accumulated_time_spent_in_feed;
                if accumulated > TimeDelta::ZERO {
                    record_time("ContentSuggestions.Feed.TimeSpentInFeed", accumulated);
                }

                reset_data = true;
            }
        }

        if reset_data {
            let now = self.clock.now();
            let data = PersistentMetricsData {
                current_day_start: self.zone.local_midnight(now),
                ..PersistentMetricsData::default()
            };
            *self.persistent_data.borrow_mut() = data;
            prefs::set_persistent_metrics_data(&data, &self.profile_prefs);
        }
    }

    fn for_stream(&mut self, stream_type: &StreamType) -> &mut StreamStats {
        match stream_type.get_kind() {
            StreamKind::ForYou => &mut self.for_you_stats,
            StreamKind::Unknown => {
                debug_assert!(false, "unknown feed kind");
                &mut self.for_you_stats
            }
        }
    }

    pub fn on_info_card_track_view_started(&self, stream_type: &StreamType, info_card_type: i32) {
        record(
            &info_card_action_uma_name(stream_type, "Started"),
            i64::from(info_card_type),
        );
    }

    pub fn on_info_card_viewed(&self, stream_type: &StreamType, info_card_type: i32) {
        record(
            &info_card_action_uma_name(stream_type, "Viewed"),
            i64::from(info_card_type),
        );
    }

    pub fn on_info_card_clicked(&self, stream_type: &StreamType, info_card_type: i32) {
        record(
            &info_card_action_uma_name(stream_type, "Clicked"),
            i64::from(info_card_type),
        );
    }

    pub fn on_info_card_dismissed_explicitly(&self, stream_type: &StreamType, info_card_type: i32) {
        record(
            &info_card_action_uma_name(stream_type, "Dismissed"),
            i64::from(info_card_type),
        );
    }

    pub fn on_info_card_state_reset(&self, stream_type: &StreamType, info_card_type: i32) {
        record(
            &info_card_action_uma_name(stream_type, "Reset"),
            i64::from(info_card_type),
        );
    }

    pub fn report_content_duplication(
        &self,
        is_duplicated_at_pos_1: bool,
        is_duplicated_at_pos_2: bool,
        is_duplicated_at_pos_3: bool,
        duplicate_percentage_for_first_10: i32,
        duplicate_percentage_for_all: i32,
    ) {
        record_bool(
            "ContentSuggestions.Feed.ContentDuplication2.Position1",
            is_duplicated_at_pos_1,
        );
        record_bool(
            "ContentSuggestions.Feed.ContentDuplication2.Position2",
            is_duplicated_at_pos_2,
        );
        record_bool(
            "ContentSuggestions.Feed.ContentDuplication2.Position3",
            is_duplicated_at_pos_3,
        );
        record(
            "ContentSuggestions.Feed.ContentDuplication2.First10",
            i64::from(duplicate_percentage_for_first_10),
        );
        record(
            "ContentSuggestions.Feed.ContentDuplication2.All",
            i64::from(duplicate_percentage_for_all),
        );
    }
}

impl Drop for MetricsReporter {
    fn drop(&mut self) {
        self.finalize_metrics();
    }
}

/// `MetricsReporter::ReportOpenFeedIfNeeded`, on the map of surfaces that wait for
/// content. `now` is the time of the report.
fn report_open_feed_if_needed_in(
    surfaces: &RefCell<SurfacesWaitingForContent>,
    now: TimeTicks,
    surface_id: SurfaceId,
    success: bool,
) {
    let removed = surfaces.borrow_mut().remove(&surface_id);
    let Some(surface_waiting) = removed else {
        return;
    };

    record_time(
        &format!(
            "ContentSuggestions.Feed.UserJourney.Open{}{}",
            histogram_replacement(&surface_waiting.stream_type),
            if success {
                "SuccessDuration"
            } else {
                "FailureDuration"
            }
        ),
        now - surface_waiting.wait_start,
    );
}
