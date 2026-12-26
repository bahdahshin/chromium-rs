// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/types.{h,cc}`.
//!
//! The public types (`NetworkResponseInfo`, `DebugStreamData`, `ChromeInfo`,
//! and the id types) are in `components_signin_s6::types`. They are
//! re-exported here, as `types.h` does with `using`.
//!
//! The C++ reads the current time from `base::TimeTicks::Now()` and
//! `base::Time::Now()`. Here the caller gives the time.

use std::collections::BTreeSet;
use std::fmt;

use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::strings::{base64_decode, base64_encode, string_to_int};
use chromium_base::time::{Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use chromium_proto::components::feed::core::proto::v2::store::StreamContentHashList;
use chromium_proto::components::feed::core::proto::v2::wire::client_info::ClientInfo;
use chromium_proto::components::feed::core::proto::v2::wire::reliability_logging_enums::DiscoverLaunchResult;
use components_prefs_s2::value_conv::{
    time_delta_to_value, time_to_value, value_to_time, value_to_time_delta,
};
use components_signin_s3::enums::LoadStreamStatus;
use components_signin_s6::types::{
    DebugStreamData, NetworkResponseInfo, DEBUG_STREAM_DATA_VERSION,
};
use components_signin_s6::types::{DisplayMetrics, TabGroupEnabledState};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

pub use components_signin_s6::types::{ChromeInfo, EphemeralChangeId};

use crate::proto_util::{create_client_info, SysInfo};

/// Tag of [`ContentRevision`].
pub enum ContentRevisionClass {}

/// Tag of [`LocalActionId`].
pub enum LocalActionIdClass {}

/// `ContentRevision`: uniquely identifies a revision of a `feedstore::Content`.
/// If the content changes, it is assigned a new revision number.
pub type ContentRevision = components_signin_s6::types::IdTypeU32<ContentRevisionClass>;

/// `LocalActionId`: ID for a stored pending action. The C++ is a signed
/// `base::IdType32`. Here it is the unsigned id of `IdTypeU32`, which has the
/// same invalid value, 0.
pub type LocalActionId = components_signin_s6::types::IdTypeU32<LocalActionIdClass>;

/// `ToString(ContentRevision)`. The `c/` prefix marks slices as content. The
/// Java side reads it, so do not change it.
pub fn to_string_content_revision(c: ContentRevision) -> String {
    format!("c/{}", c.get_unsafe_value())
}

/// `ToContentRevision(const std::string&)`. Returns the invalid revision when
/// the text is too short, or does not start with `c/` and a number.
pub fn to_content_revision(text: &str) -> ContentRevision {
    if text.len() < 3 {
        return ContentRevision::default();
    }
    let bytes = text.as_bytes();
    if bytes.first() == Some(&b'c') && bytes.get(1) == Some(&b'/') {
        if let Some(rest) = text.get(2..) {
            if let Some(value) = string_to_int::<u32>(rest) {
                return ContentRevision::from_unsafe_value(value);
            }
        }
    }
    ContentRevision::default()
}

/// `feed::RequestMetadata`: the metadata that is sent with feed requests.
#[derive(Clone, Debug, PartialEq)]
pub struct RequestMetadata {
    pub chrome_info: ChromeInfo,
    pub language_tag: String,
    pub client_instance_id: String,
    pub session_id: String,
    pub country: String,
    pub display_metrics: DisplayMetrics,
    pub notice_card_acknowledged: bool,
    pub is_user_feedback_disabled: bool,
    pub tab_group_enabled_state: TabGroupEnabledState,
    pub info_card_tracking_states:
        Vec<chromium_proto::components::feed::core::proto::v2::wire::info_card::InfoCardTrackingState>,
    pub sign_in_status: chromium_proto::components::feed::core::proto::v2::wire::chrome_fulfillment_info::ChromeSignInStatus_SignInStatus,
    pub default_search_engine: chromium_proto::components::feed::core::proto::v2::wire::chrome_fulfillment_info::DefaultSearchEngine_SearchEngine,
}

impl Default for RequestMetadata {
    fn default() -> Self {
        Self {
            chrome_info: ChromeInfo::default(),
            language_tag: String::new(),
            client_instance_id: String::new(),
            session_id: String::new(),
            country: String::new(),
            display_metrics: DisplayMetrics::default(),
            notice_card_acknowledged: false,
            is_user_feedback_disabled: false,
            tab_group_enabled_state: TabGroupEnabledState::None,
            info_card_tracking_states: Vec::new(),
            sign_in_status: Default::default(),
            default_search_engine: Default::default(),
        }
    }
}

impl RequestMetadata {
    /// `RequestMetadata::ToClientInfo()`.
    pub fn to_client_info(&self, sys: &dyn SysInfo) -> ClientInfo {
        create_client_info(sys, self)
    }
}

/// `feed::PersistentMetricsData`: data of the metrics reporter that is kept in
/// the prefs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PersistentMetricsData {
    /// The midnight time for the day in which this metric was recorded.
    pub current_day_start: Time,
    /// The total recorded time spent on the Feed for the current day.
    pub accumulated_time_spent_in_feed: TimeDelta,
    /// Beginning of the most recent "visit", a period of feed use during which
    /// user interactions are no more than five minutes apart.
    pub visit_start: Time,
    /// End of the most recent "visit". Visit is ongoing if `visit_end` is less
    /// than five minutes ago.
    pub visit_end: Time,
    /// True if a "good visit" was reported during the current visit.
    pub did_report_good_visit: bool,
    /// Amount of time the user spent in the feed during the current visit.
    pub time_in_feed_for_good_visit: TimeDelta,
    /// True if the user scrolled in the feed during the current visit.
    pub did_scroll_in_visit: bool,
}

/// `PersistentMetricsDataToDict`.
pub fn persistent_metrics_data_to_dict(data: &PersistentMetricsData) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "day_start".to_string(),
        time_to_value(data.current_day_start),
    );
    dict.insert(
        "time_spent_in_feed".to_string(),
        time_delta_to_value(data.accumulated_time_spent_in_feed),
    );
    dict.insert("visit_start".to_string(), time_to_value(data.visit_start));
    dict.insert("visit_end".to_string(), time_to_value(data.visit_end));
    dict.insert(
        "did_report_good_visit".to_string(),
        Value::Bool(data.did_report_good_visit),
    );
    dict.insert(
        "time_in_feed_for_good_visit".to_string(),
        time_delta_to_value(data.time_in_feed_for_good_visit),
    );
    dict.insert(
        "did_scroll_in_visit".to_string(),
        Value::Bool(data.did_scroll_in_visit),
    );
    dict
}

/// `PersistentMetricsDataFromDict`. Without a valid `day_start`, the result is
/// the default data.
pub fn persistent_metrics_data_from_dict(dict: &Dict) -> PersistentMetricsData {
    let mut result = PersistentMetricsData::default();
    let Some(day_start) = dict.get("day_start").and_then(value_to_time) else {
        return result;
    };
    result.current_day_start = day_start;
    if let Some(time_spent_in_feed) = dict.get("time_spent_in_feed").and_then(value_to_time_delta) {
        result.accumulated_time_spent_in_feed = time_spent_in_feed;
    }

    result.visit_start = dict
        .get("visit_start")
        .and_then(value_to_time)
        .unwrap_or_default();
    result.visit_end = dict
        .get("visit_end")
        .and_then(value_to_time)
        .unwrap_or_default();

    if let Some(Value::Bool(value)) = dict.get("did_report_good_visit") {
        result.did_report_good_visit = *value;
    }

    result.time_in_feed_for_good_visit = dict
        .get("time_in_feed_for_good_visit")
        .and_then(value_to_time_delta)
        .unwrap_or(TimeDelta::ZERO);

    if let Some(Value::Bool(value)) = dict.get("did_scroll_in_visit") {
        result.did_scroll_in_visit = *value;
    }

    result
}

/// `feed::LoadLatencyTimes::StepKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// Time from when the LoadStreamTask was created to when it is executed.
    TaskExecution,
    /// Time spent loading the stream state from storage.
    LoadFromStore,
    /// Time spent querying for and uploading stored actions. Recorded even if
    /// no actions are uploaded.
    UploadActions,
    /// Time spent making the FeedQuery request.
    QueryRequest,
    /// A view was reported in the stream, indicating the stream was shown.
    StreamViewed,
}

/// `feed::LoadLatencyTimes::Step`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub kind: StepKind,
    pub latency: TimeDelta,
}

/// `feed::LoadLatencyTimes`: the time between the steps of a load.
///
/// The C++ reads `base::TimeTicks::Now()`. The caller gives the time instead.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadLatencyTimes {
    last_time: TimeTicks,
    steps: Vec<Step>,
}

impl LoadLatencyTimes {
    /// `LoadLatencyTimes()`: the first step starts at `now`.
    pub fn new(now: TimeTicks) -> Self {
        Self {
            last_time: now,
            steps: Vec::new(),
        }
    }

    /// `StepComplete(kind)`, with the time now.
    pub fn step_complete(&mut self, kind: StepKind, now: TimeTicks) {
        self.steps.push(Step {
            kind,
            latency: now - self.last_time,
        });
        self.last_time = now;
    }

    /// `steps()`.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
}

/// `feed::ContentHashSet`: tracks a set of content IDs, for whether unread
/// content is received from the server. Each content ID is a hash of the
/// content URL.
#[derive(Clone, Debug, Default)]
pub struct ContentHashSet {
    /// Hashes in the same order as in the stream.
    original_hashes: Vec<StreamContentHashList>,
    /// Sorted hashes.
    sorted_hashes: BTreeSet<u32>,
}

/// `ContentHashSet::operator==`: the C++ compares only the sorted hashes, not
/// the order of the lists they came from.
impl PartialEq for ContentHashSet {
    fn eq(&self, rhs: &Self) -> bool {
        self.sorted_hashes == rhs.sorted_hashes
    }
}

/// `GetExpandedHashes`: all hashes of the lists, in order.
fn get_expanded_hashes(hashes_list: &[StreamContentHashList]) -> Vec<u32> {
    hashes_list
        .iter()
        .flat_map(|hash_list| hash_list.hashes.iter().copied())
        .collect()
}

impl ContentHashSet {
    /// `ContentHashSet(std::vector<feedstore::StreamContentHashList>)`.
    pub fn new(hashes: Vec<StreamContentHashList>) -> Self {
        let sorted_hashes = get_expanded_hashes(&hashes).into_iter().collect();
        Self {
            original_hashes: hashes,
            sorted_hashes,
        }
    }

    /// Returns whether this set contains all items.
    pub fn contains_all_of(&self, items: &ContentHashSet) -> bool {
        items
            .sorted_hashes
            .iter()
            .all(|hash| self.sorted_hashes.contains(hash))
    }

    /// `Contains(uint32_t)`.
    pub fn contains(&self, hash: u32) -> bool {
        self.sorted_hashes.contains(&hash)
    }

    /// `IsEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.sorted_hashes.is_empty()
    }

    /// `original_hashes()`.
    pub fn original_hashes(&self) -> &[StreamContentHashList] {
        &self.original_hashes
    }

    /// `sorted_hashes()`.
    pub fn sorted_hashes(&self) -> &BTreeSet<u32> {
        &self.sorted_hashes
    }
}

/// `operator<<(std::ostream&, const ContentHashSet&)`.
impl fmt::Display for ContentHashSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("{")?;
        for hash_list in &self.original_hashes {
            f.write_str("(")?;
            for hash in &hash_list.hashes {
                write!(f, "{hash}, ")?;
            }
            f.write_str(")")?;
        }
        f.write_str("} {")?;
        for hash in &self.sorted_hashes {
            write!(f, "{hash}, ")?;
        }
        f.write_str("}")
    }
}

/// `DocViewCount` of `view_demotion.h`, which is in no crate: a document and its
/// number of views.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DocViewCount {
    /// Uniquely identifies content.
    pub docid: u64,
    /// Number of views.
    pub view_count: i64,
}

/// `feed::ContentStats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContentStats {
    pub card_count: i32,
    pub total_content_frame_size_bytes: i32,
}

/// `feed::LaunchResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchResult {
    pub load_stream_status: LoadStreamStatus,
    pub launch_result: DiscoverLaunchResult,
}

impl LaunchResult {
    /// `LaunchResult(LoadStreamStatus, feedwire::DiscoverLaunchResult)`.
    pub fn new(load_stream_status: LoadStreamStatus, launch_result: DiscoverLaunchResult) -> Self {
        Self {
            load_stream_status,
            launch_result,
        }
    }
}

/// `PickleNetworkResponseInfo`.
fn pickle_network_response_info(value: &NetworkResponseInfo, pickle: &mut Pickle) {
    pickle.write_int(value.status_code);
    // `InMilliseconds()` gives an `int64_t`, which is written as `uint64_t`.
    pickle.write_u64(value.fetch_duration.in_millis() as u64);
    let since_epoch = value.fetch_time - Time::UNIX_EPOCH;
    pickle.write_u64(since_epoch.in_millis() as u64);
    pickle.write_string(value.bless_nonce.as_bytes());
    pickle.write_string(value.base_request_url.spec());
}

/// `UnpickleNetworkResponseInfo`. Returns `None` where the C++ returns false.
fn unpickle_network_response_info(
    iterator: &mut PickleIterator<'_>,
) -> Option<NetworkResponseInfo> {
    let status_code = iterator.read_int()?;
    let fetch_duration_ms = iterator.read_u64()?;
    let fetch_time_ms = iterator.read_u64()?;
    let bless_nonce = String::from_utf8(iterator.read_string()?.to_vec()).ok()?;
    let base_request_url = iterator.read_string()?.to_vec();
    let mut value = NetworkResponseInfo {
        status_code,
        bless_nonce,
        ..NetworkResponseInfo::default()
    };
    value.fetch_duration = TimeDelta::from_millis(fetch_duration_ms as i64);
    // `base::Time + base::TimeDelta` saturates in C++.
    value.fetch_time = Time::UNIX_EPOCH + TimeDelta::from_millis(fetch_time_ms as i64);
    value.base_request_url = GURL::from_bytes(&Url::default(), &base_request_url);
    Some(value)
}

/// `PickleOptionalNetworkResponseInfo`.
fn pickle_optional_network_response_info(value: &Option<NetworkResponseInfo>, pickle: &mut Pickle) {
    match value {
        Some(info) => {
            pickle.write_bool(true);
            pickle_network_response_info(info, pickle);
        }
        None => pickle.write_bool(false),
    }
}

/// `UnpickleOptionalNetworkResponseInfo`. The outer `None` is an error.
fn unpickle_optional_network_response_info(
    iterator: &mut PickleIterator<'_>,
) -> Option<Option<NetworkResponseInfo>> {
    if iterator.read_bool()? {
        Some(Some(unpickle_network_response_info(iterator)?))
    } else {
        Some(None)
    }
}

/// `PickleDebugStreamData`.
fn pickle_debug_stream_data(value: &DebugStreamData, pickle: &mut Pickle) {
    pickle.write_int(DEBUG_STREAM_DATA_VERSION);
    pickle_optional_network_response_info(&value.fetch_info, pickle);
    pickle_optional_network_response_info(&value.upload_info, pickle);
    pickle.write_string(value.load_stream_status.as_bytes());
}

/// `UnpickleDebugStreamData`. Only the current version is accepted.
fn unpickle_debug_stream_data(iterator: &mut PickleIterator<'_>) -> Option<DebugStreamData> {
    let version = iterator.read_int()?;
    if version != DEBUG_STREAM_DATA_VERSION {
        return None;
    }
    let fetch_info = unpickle_optional_network_response_info(iterator)?;
    let upload_info = unpickle_optional_network_response_info(iterator)?;
    let load_stream_status = String::from_utf8(iterator.read_string()?.to_vec()).ok()?;
    Some(DebugStreamData {
        fetch_info,
        upload_info,
        load_stream_status,
    })
}

/// `SerializeDebugStreamData`: the pickle, base64-encoded.
pub fn serialize_debug_stream_data(data: &DebugStreamData) -> String {
    let mut pickle = Pickle::new();
    pickle_debug_stream_data(data, &mut pickle);
    base64_encode(&pickle.as_bytes())
}

/// `DeserializeDebugStreamData`: `None` when the text is not base64, or when
/// the pickle is not the current `DebugStreamData`.
pub fn deserialize_debug_stream_data(base64_encoded: &str) -> Option<DebugStreamData> {
    let binary_data = base64_decode(base64_encoded)?;
    let mut iterator = PickleIterator::with_data(&binary_data);
    unpickle_debug_stream_data(&mut iterator)
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod tests;
