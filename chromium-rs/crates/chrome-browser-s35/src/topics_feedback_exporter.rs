// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/topics/topics_feedback_exporter.{h,cc}`.
//!
//! Builds the Topics fishfood feedback export from data that is already
//! gathered from History and the context hub. Everything here is pure.
//!
//! The mojom types of `chrome/browser/ui/webui/context_hub/context_hub.mojom`
//! are in no crate of the tree, so the structs and enums that the export uses
//! are written in [`mojom`], with the C++ names and fields.
//!
//! The bundle is compact JSON. The C++ pretty-prints it with
//! `JSONWriter::OPTIONS_PRETTY_PRINT`, and `chromium-base` has no pretty
//! printer: the keys and values are the same, the whitespace is not.

use std::collections::{BTreeMap, BTreeSet};

use chrome_browser_s34::topics_feedback_url_util::{
    is_default_excluded_domain, minimize_url_for_topics_feedback,
};
use chromium_base::time::Time;
use chromium_base::value::{Dict, List, Value};
use components_history_s1::journeys::journey::{Journey, JourneyVisit};
use url_s2::gurl::GURL;

/// The mojom types of `context_hub.mojom` that the export uses.
pub mod mojom {
    use chromium_base::time::Time;
    use url_s2::gurl::GURL;

    /// `TopicDefectCategory`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum TopicDefectCategory {
        IrrelevantInformationIncluded,
        RelatedInformationMissing,
        TitleWrongOrVague,
        EmojiWrong,
        OverviewInaccurate,
        TooBroad,
        CombinesSeparateTopics,
        TooNarrowOrFragmented,
        IncidentalBrowsing,
        DuplicateOfAnotherTopic,
        SensitiveTopic,
        Other,
        Outdated,
    }

    /// `TopicRating`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum TopicRating {
        #[default]
        Unrated,
        Liked,
        Disliked,
    }

    /// `TopicSnapshot`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TopicSnapshot {
        pub title: String,
        pub emoji: String,
        pub overview: String,
        pub visit_times: Vec<Time>,
        pub time_rated: Time,
    }

    /// `TopicQueryFeedback`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TopicQueryFeedback {
        pub index: i32,
        pub query_text: String,
        pub liked: bool,
    }

    /// `DuplicateTopicSnapshot`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct DuplicateTopicSnapshot {
        pub id: String,
        pub title: String,
        pub visit_times: Vec<Time>,
    }

    /// `TopicCollectionFeedback`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TopicCollectionFeedback {
        pub title: String,
        pub rating: TopicRating,
        pub rejected_item_visits: Vec<Time>,
    }

    /// `TopicFeedback`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TopicFeedback {
        pub id: String,
        pub snapshot: TopicSnapshot,
        pub rating: TopicRating,
        pub defects: Vec<TopicDefectCategory>,
        pub comment: String,
        pub query_feedbacks: Vec<TopicQueryFeedback>,
        pub rejected_visits: Vec<Time>,
        pub duplicate_of: Option<DuplicateTopicSnapshot>,
        pub collection_feedbacks: Vec<TopicCollectionFeedback>,
    }

    /// `TopicsFeedbackExportStats`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct TopicsFeedbackExportStats {
        pub topics: u32,
        pub visits: u32,
        pub unclustered_visits: u32,
        pub unresolvable_topics: u32,
    }

    /// `TopicsFeedbackExportUrl`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct TopicsFeedbackExportUrl {
        pub url: GURL,
        pub title: String,
        pub visit_count: u32,
    }

    /// `TopicsFeedbackExportDomain`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TopicsFeedbackExportDomain {
        pub domain: String,
        pub visit_count: u32,
        pub default_excluded: bool,
        pub urls: Vec<TopicsFeedbackExportUrl>,
    }

    /// `TopicsFeedbackExportPreview`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TopicsFeedbackExportPreview {
        pub stats: TopicsFeedbackExportStats,
        pub domains: Vec<TopicsFeedbackExportDomain>,
    }

    /// `TopicsFeedbackExportOptions`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TopicsFeedbackExportOptions {
        pub window_days: i32,
        pub excluded_domains: Vec<String>,
        pub excluded_urls: Vec<GURL>,
        pub excluded_topic_ids: Vec<String>,
        pub missing_topics: String,
    }
}

use mojom::{
    DuplicateTopicSnapshot, TopicCollectionFeedback, TopicDefectCategory, TopicFeedback,
    TopicQueryFeedback, TopicRating, TopicsFeedbackExportDomain, TopicsFeedbackExportOptions,
    TopicsFeedbackExportPreview, TopicsFeedbackExportStats, TopicsFeedbackExportUrl,
};

/// The version of the exported JSON bundle format. 2 added the Topics'
/// collections and the feedback on them.
pub const TOPICS_FEEDBACK_SCHEMA_VERSION: i32 = 2;

/// The smallest number of days of history in the export window.
pub const MIN_TOPICS_FEEDBACK_WINDOW_DAYS: i32 = 1;
/// The number of days of history in the export window by default.
pub const DEFAULT_TOPICS_FEEDBACK_WINDOW_DAYS: i32 = 5;
/// The largest number of days of history in the export window.
pub const MAX_TOPICS_FEEDBACK_WINDOW_DAYS: i32 = 14;

/// `ClampTopicsFeedbackWindowDays(window_days)`: `window_days` clamped to
/// `[MIN_TOPICS_FEEDBACK_WINDOW_DAYS, MAX_TOPICS_FEEDBACK_WINDOW_DAYS]`.
pub fn clamp_topics_feedback_window_days(window_days: i32) -> i32 {
    window_days.clamp(
        MIN_TOPICS_FEEDBACK_WINDOW_DAYS,
        MAX_TOPICS_FEEDBACK_WINDOW_DAYS,
    )
}

/// A history visit in the export window, before minimization.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TopicsFeedbackHistoryVisit {
    pub url: GURL,
    /// The title as UTF-16 code units, as the C++ `std::u16string`.
    pub title: Vec<u16>,
    pub visit_time: Time,
    /// True if the visit was synced from another device.
    pub is_foreign: bool,
}

/// Everything the export is built from.
#[derive(Clone, Debug, Default)]
pub struct TopicsFeedbackExportData {
    /// Resolved Topics, in the order they are exported. If a visit belongs to
    /// more than one, it is linked to the first.
    pub journeys: Vec<Journey>,
    /// Visits in the export window, newest first.
    pub visits: Vec<TopicsFeedbackHistoryVisit>,
    /// Start of the export window. Topic visits since then that are missing from
    /// `visits` are exported too.
    pub window_start: Time,
    /// Number of stored Topics that could not be resolved on this device.
    pub unresolvable_topics: usize,
    /// Stored fishfood feedback.
    pub feedbacks: Vec<TopicFeedback>,
}

/// The Chrome and experiment state recorded in the bundle.
#[derive(Clone, Debug, PartialEq)]
pub struct TopicsFeedbackExportContext {
    pub exported_at: Time,
    /// Start of the export window, i.e. the cutoff of the history query.
    pub window_start: Time,
    pub window_days: i32,
    pub chrome_version: String,
    pub chrome_channel: String,
    /// The field trial that the Topics feature is associated with, if any.
    pub finch: Option<FinchGroup>,
    /// The parameters of the Topics feature.
    pub feature_params: BTreeMap<String, String>,
}

/// A field trial and its group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FinchGroup {
    pub trial: String,
    pub group: String,
}

impl Default for TopicsFeedbackExportContext {
    fn default() -> Self {
        Self {
            exported_at: Time::default(),
            window_start: Time::default(),
            window_days: DEFAULT_TOPICS_FEEDBACK_WINDOW_DAYS,
            chrome_version: String::new(),
            chrome_channel: String::new(),
            finch: None,
            feature_params: BTreeMap::new(),
        }
    }
}

/// `FormatTopicsFeedbackTime(time)`: a UTC ISO-8601 timestamp with microsecond
/// precision, such as `2026-09-22T10:01:02.123456Z`.
pub fn format_topics_feedback_time(time: Time) -> String {
    let micros = micros_since_unix_epoch(time);
    let seconds = micros.div_euclid(MICROS_PER_SECOND);
    let micro_part = micros.rem_euclid(MICROS_PER_SECOND);
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{micro_part:06}Z",
        second_of_day / 3600,
        second_of_day % 3600 / 60,
        second_of_day % 60,
    )
}

const MICROS_PER_SECOND: i64 = 1_000_000;

/// Microseconds since 1970-01-01 UTC.
fn micros_since_unix_epoch(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_micros()
}

/// The civil (year, month, day) of a day count since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Converts a count to `u32`. The C++ `checked_cast` and `saturated_cast`
/// CHECK or saturate; this saturates.
fn saturating_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Converts a count to `i32` with saturation.
fn saturating_i32(count: u32) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// A visit that survives minimization, linked to its Topic.
struct ExportedVisit<'a> {
    visit_time: Time,
    /// The minimized URL.
    url: GURL,
    /// Points into `TopicsFeedbackExportData::visits` or `journeys`.
    title: &'a [u16],
    is_foreign: bool,
    /// The id of the Topic the visit belongs to, or `None` if it is unclustered.
    topic_id: Option<&'a str>,
}

/// A visit of a Topic in `TopicsFeedbackExportData::journeys`, and whether a
/// history visit was linked to it.
struct TopicVisit<'a> {
    visit: &'a JourneyVisit,
    topic_id: &'a str,
    /// The minimized URL of the visit.
    url: GURL,
    linked: bool,
}

/// Key of a visit: its time in microseconds, and its minimized URL.
type VisitKey = (i64, Vec<u8>);

/// `MinimizeAndLinkVisits`: drops the visits that must not be exported,
/// minimizes the URLs of the rest, and links each one to the first Topic with a
/// visit at the same time to the same minimized URL, preferring Topics that are
/// not in `excluded_topic_ids`. Then it adds the Topic visits since
/// `data.window_start` that are missing from `data.visits`, and returns all the
/// visits, newest first.
fn minimize_and_link_visits<'a>(
    data: &'a TopicsFeedbackExportData,
    excluded_topic_ids: &BTreeSet<String>,
) -> Vec<ExportedVisit<'a>> {
    let mut topic_visits: BTreeMap<VisitKey, TopicVisit<'a>> = BTreeMap::new();
    for journey in &data.journeys {
        let excluded = excluded_topic_ids.contains(&journey.journey_id);
        for visit in &journey.visits {
            if let Some(url) = minimize_url_for_topics_feedback(&visit.url) {
                let topic_visit = TopicVisit {
                    visit,
                    topic_id: &journey.journey_id,
                    url: url.clone(),
                    linked: false,
                };
                // If a visit is in several Topics, keep the first one that is not
                // left out.
                let key = (
                    micros_since_unix_epoch(visit.visit_time),
                    url.spec().to_vec(),
                );
                match topic_visits.entry(key) {
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(topic_visit);
                    }
                    std::collections::btree_map::Entry::Occupied(mut entry) => {
                        if !excluded && excluded_topic_ids.contains(entry.get().topic_id) {
                            entry.insert(topic_visit);
                        }
                    }
                }
            }
        }
    }

    let mut exported_visits = Vec::with_capacity(data.visits.len() + topic_visits.len());
    for visit in &data.visits {
        let Some(url) = minimize_url_for_topics_feedback(&visit.url) else {
            continue;
        };
        let key = (
            micros_since_unix_epoch(visit.visit_time),
            url.spec().to_vec(),
        );
        let topic_id = match topic_visits.get_mut(&key) {
            Some(topic_visit) => {
                topic_visit.linked = true;
                Some(topic_visit.topic_id)
            }
            None => None,
        };
        exported_visits.push(ExportedVisit {
            visit_time: visit.visit_time,
            url,
            title: &visit.title,
            is_foreign: visit.is_foreign,
            topic_id,
        });
    }

    // History does not return some visits that Topics contain, for example the
    // ones that a client redirect replaced.
    for topic_visit in topic_visits.values() {
        let visit = topic_visit.visit;
        if topic_visit.linked || visit.visit_time < data.window_start {
            continue;
        }
        exported_visits.push(ExportedVisit {
            visit_time: visit.visit_time,
            url: topic_visit.url.clone(),
            title: &visit.title,
            is_foreign: visit.is_foreign,
            topic_id: Some(topic_visit.topic_id),
        });
    }
    // Newest first. The sort is stable.
    exported_visits.sort_by_key(|visit| std::cmp::Reverse(visit.visit_time));
    exported_visits
}

/// `ComputeStats`: the counts of the export. Topics in `excluded_topic_ids` are
/// not counted, and their visits count as unclustered, as the bundle exports
/// them.
fn compute_stats(
    data: &TopicsFeedbackExportData,
    visits: &[ExportedVisit<'_>],
    excluded_topic_ids: &BTreeSet<String>,
) -> TopicsFeedbackExportStats {
    let topics = data
        .journeys
        .iter()
        .filter(|journey| !excluded_topic_ids.contains(&journey.journey_id))
        .count();
    let unclustered_visits = visits
        .iter()
        .filter(|visit| {
            visit
                .topic_id
                .is_none_or(|topic_id| excluded_topic_ids.contains(topic_id))
        })
        .count();
    TopicsFeedbackExportStats {
        topics: saturating_u32(topics),
        visits: saturating_u32(visits.len()),
        unclustered_visits: saturating_u32(unclustered_visits),
        unresolvable_topics: saturating_u32(data.unresolvable_topics),
    }
}

/// `DeviceToString(is_foreign)`.
fn device_to_string(is_foreign: bool) -> &'static str {
    if is_foreign {
        "synced"
    } else {
        "local"
    }
}

/// `RatingToString(rating)`.
fn rating_to_string(rating: TopicRating) -> &'static str {
    match rating {
        TopicRating::Unrated => "unrated",
        TopicRating::Liked => "liked",
        TopicRating::Disliked => "disliked",
    }
}

/// `DefectToString(defect)`.
fn defect_to_string(defect: TopicDefectCategory) -> &'static str {
    match defect {
        TopicDefectCategory::IrrelevantInformationIncluded => "irrelevant_information_included",
        TopicDefectCategory::RelatedInformationMissing => "related_information_missing",
        TopicDefectCategory::TitleWrongOrVague => "title_wrong_or_vague",
        TopicDefectCategory::EmojiWrong => "emoji_wrong",
        TopicDefectCategory::OverviewInaccurate => "overview_inaccurate",
        TopicDefectCategory::TooBroad => "too_broad",
        TopicDefectCategory::CombinesSeparateTopics => "combines_separate_topics",
        TopicDefectCategory::TooNarrowOrFragmented => "too_narrow_or_fragmented",
        TopicDefectCategory::IncidentalBrowsing => "incidental_browsing",
        TopicDefectCategory::DuplicateOfAnotherTopic => "duplicate_of_another_topic",
        TopicDefectCategory::SensitiveTopic => "sensitive_topic",
        TopicDefectCategory::Other => "other",
        TopicDefectCategory::Outdated => "outdated",
    }
}

/// `TimesToList(times)`: the formatted times, as a list.
fn times_to_list(times: &[Time]) -> Value {
    Value::List(
        times
            .iter()
            .map(|time| Value::String(format_topics_feedback_time(*time)))
            .collect(),
    )
}

/// Builds a dictionary from `(key, value)` pairs.
fn dict<const N: usize>(entries: [(&str, Value); N]) -> Dict {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

/// `StatsToDict(stats)`.
fn stats_to_dict(stats: &TopicsFeedbackExportStats) -> Dict {
    dict([
        ("topics", Value::Int(saturating_i32(stats.topics))),
        ("visits", Value::Int(saturating_i32(stats.visits))),
        (
            "unclustered_visits",
            Value::Int(saturating_i32(stats.unclustered_visits)),
        ),
        (
            "unresolvable_topics",
            Value::Int(saturating_i32(stats.unresolvable_topics)),
        ),
    ])
}

/// `JourneyToDict(journey)`.
fn journey_to_dict(journey: &Journey) -> Dict {
    let visits: List = journey
        .visits
        .iter()
        .map(|visit| {
            Value::Dict(dict([
                (
                    "t",
                    Value::String(format_topics_feedback_time(visit.visit_time)),
                ),
                (
                    "device",
                    Value::String(device_to_string(visit.is_foreign).to_owned()),
                ),
            ]))
        })
        .collect();

    let continuation_queries: List = journey
        .continuation_queries
        .iter()
        .map(|query| {
            Value::Dict(dict([
                ("title", Value::String(query.title.clone())),
                ("prompt", Value::String(query.prompt.clone())),
            ]))
        })
        .collect();

    // A collection's pages are visits of the Topic, so they are exported as
    // visit times, which join to `visits`. Redacting a visit thus also hides the
    // page.
    let collections: List = journey
        .collections
        .iter()
        .map(|collection| {
            let visit_times: List = collection
                .visits
                .iter()
                .map(|visit| Value::String(format_topics_feedback_time(visit.visit_time)))
                .collect();
            Value::Dict(dict([
                ("title", Value::String(collection.title.clone())),
                ("visit_times", Value::List(visit_times)),
            ]))
        })
        .collect();

    dict([
        ("id", Value::String(journey.journey_id.clone())),
        ("title", Value::String(journey.title.clone())),
        (
            "emoji",
            Value::String(journey.emoji.clone().unwrap_or_default()),
        ),
        (
            "overview",
            Value::String(journey.overview.clone().unwrap_or_default()),
        ),
        (
            "short_overview",
            Value::String(journey.short_overview.clone().unwrap_or_default()),
        ),
        (
            "created_at",
            Value::String(format_topics_feedback_time(journey.creation_time)),
        ),
        ("visits", Value::List(visits)),
        ("continuation_queries", Value::List(continuation_queries)),
        ("collections", Value::List(collections)),
    ])
}

/// `DuplicateTopicToDict(duplicate)`.
fn duplicate_topic_to_dict(duplicate: &DuplicateTopicSnapshot) -> Dict {
    dict([
        ("id", Value::String(duplicate.id.clone())),
        ("title", Value::String(duplicate.title.clone())),
        ("visit_times", times_to_list(&duplicate.visit_times)),
    ])
}

/// `FeedbackToDict(feedback, excluded_topic_ids)`. `duplicate_of` is exported as
/// null if it is in `excluded_topic_ids`.
fn feedback_to_dict(feedback: &TopicFeedback, excluded_topic_ids: &BTreeSet<String>) -> Dict {
    let defects: List = feedback
        .defects
        .iter()
        .map(|defect| Value::String(defect_to_string(*defect).to_owned()))
        .collect();

    let query_feedbacks: List = feedback
        .query_feedbacks
        .iter()
        .map(|query_feedback: &TopicQueryFeedback| {
            Value::Dict(dict([
                ("index", Value::Int(query_feedback.index)),
                (
                    "query_text",
                    Value::String(query_feedback.query_text.clone()),
                ),
                ("liked", Value::Bool(query_feedback.liked)),
            ]))
        })
        .collect();

    let collection_feedbacks: List = feedback
        .collection_feedbacks
        .iter()
        .map(|collection_feedback: &TopicCollectionFeedback| {
            Value::Dict(dict([
                ("title", Value::String(collection_feedback.title.clone())),
                (
                    "rating",
                    Value::String(rating_to_string(collection_feedback.rating).to_owned()),
                ),
                (
                    "rejected_item_visits",
                    times_to_list(&collection_feedback.rejected_item_visits),
                ),
            ]))
        })
        .collect();

    let snapshot = &feedback.snapshot;
    let has_duplicate = feedback
        .duplicate_of
        .as_ref()
        .is_some_and(|duplicate| !excluded_topic_ids.contains(&duplicate.id));
    let duplicate_of = match (&feedback.duplicate_of, has_duplicate) {
        (Some(duplicate), true) => Value::Dict(duplicate_topic_to_dict(duplicate)),
        _ => Value::Null,
    };

    dict([
        ("id", Value::String(feedback.id.clone())),
        (
            "snapshot",
            Value::Dict(dict([
                ("title", Value::String(snapshot.title.clone())),
                ("emoji", Value::String(snapshot.emoji.clone())),
                ("overview", Value::String(snapshot.overview.clone())),
                ("visit_times", times_to_list(&snapshot.visit_times)),
                (
                    "time_rated",
                    Value::String(format_topics_feedback_time(snapshot.time_rated)),
                ),
            ])),
        ),
        (
            "rating",
            Value::String(rating_to_string(feedback.rating).to_owned()),
        ),
        ("defects", Value::List(defects)),
        ("comment", Value::String(feedback.comment.clone())),
        ("query_feedbacks", Value::List(query_feedbacks)),
        ("rejected_visits", times_to_list(&feedback.rejected_visits)),
        // Null rather than absent when there is no duplicate, so that every key
        // is always present.
        ("duplicate_of", duplicate_of),
        ("collection_feedbacks", Value::List(collection_feedbacks)),
    ])
}

/// `BuildTopicsFeedbackExportPreview(data)`: the preview that the rater sees
/// before the export. It has the summary stats, and the minimized visits of the
/// window grouped by host.
pub fn build_topics_feedback_export_preview(
    data: &TopicsFeedbackExportData,
) -> TopicsFeedbackExportPreview {
    // The rater picks the Topics to leave out after seeing the preview.
    let no_excluded_topics = BTreeSet::new();
    let visits = minimize_and_link_visits(data, &no_excluded_topics);

    // Domains and their URLs, keyed by host and URL spec. Visits are newest
    // first, so the first visit to a URL gives its title.
    let mut urls_by_domain: BTreeMap<String, BTreeMap<Vec<u8>, TopicsFeedbackExportUrl>> =
        BTreeMap::new();
    for visit in &visits {
        // Host names are ASCII once canonicalized.
        let host = String::from_utf8_lossy(visit.url.host()).into_owned();
        let url = urls_by_domain
            .entry(host)
            .or_default()
            .entry(visit.url.spec().to_vec())
            .or_insert_with(|| TopicsFeedbackExportUrl {
                url: visit.url.clone(),
                title: String::from_utf16_lossy(visit.title),
                visit_count: 0,
            });
        url.visit_count += 1;
    }

    let mut domains: Vec<TopicsFeedbackExportDomain> = Vec::with_capacity(urls_by_domain.len());
    for (host, urls_by_spec) in urls_by_domain {
        let mut domain = TopicsFeedbackExportDomain {
            default_excluded: is_default_excluded_domain(host.as_bytes()),
            domain: host,
            ..Default::default()
        };
        domain.urls.reserve(urls_by_spec.len());
        for (_spec, url) in urls_by_spec {
            domain.visit_count += url.visit_count;
            domain.urls.push(url);
        }
        // Most visited first. The sort is stable, so ties stay ordered by spec.
        domain
            .urls
            .sort_by_key(|url| std::cmp::Reverse(url.visit_count));
        domains.push(domain);
    }
    // Default-excluded first, then most visited first. Ties stay ordered by host.
    domains.sort_by(|a, b| {
        (b.default_excluded, b.visit_count).cmp(&(a.default_excluded, a.visit_count))
    });

    TopicsFeedbackExportPreview {
        stats: compute_stats(data, &visits, &no_excluded_topics),
        domains,
    }
}

/// `BuildTopicsFeedbackBundle(data, context, options)`: the schema version 2
/// JSON bundle.
///
/// Visits with non-http(s) URLs are dropped, and the rest are minimized. Each
/// visit is linked to the Topic that has a visit at the same time and minimized
/// URL, and the Topic visits since `data.window_start` that are missing from
/// `data.visits` are added. Visits to `options.excluded_domains` or
/// `options.excluded_urls` are exported as stubs without a URL or title. The
/// Topics in `options.excluded_topic_ids` are dropped along with their feedback,
/// and their visits are exported as stubs, unless a kept Topic contains them.
pub fn build_topics_feedback_bundle(
    data: &TopicsFeedbackExportData,
    context: &TopicsFeedbackExportContext,
    options: &TopicsFeedbackExportOptions,
) -> String {
    let excluded_topic_ids: BTreeSet<String> = options.excluded_topic_ids.iter().cloned().collect();
    let visits = minimize_and_link_visits(data, &excluded_topic_ids);

    let excluded_domains: BTreeSet<String> = options.excluded_domains.iter().cloned().collect();
    // Minimize the URLs, so that they compare equal to the exported ones even if
    // the caller passed them unminimized.
    let mut excluded_urls: BTreeSet<Vec<u8>> = BTreeSet::new();
    for url in &options.excluded_urls {
        if let Some(minimized) = minimize_url_for_topics_feedback(url) {
            excluded_urls.insert(minimized.spec().to_vec());
        }
    }

    let feature_params: Dict = context
        .feature_params
        .iter()
        .map(|(name, value)| (name.clone(), Value::String(value.clone())))
        .collect();

    let finch = match &context.finch {
        Some(finch) => Value::Dict(dict([
            ("trial", Value::String(finch.trial.clone())),
            ("group", Value::String(finch.group.clone())),
        ])),
        None => Value::Null,
    };

    let mut topics: List = Vec::with_capacity(data.journeys.len());
    let mut excluded_topics_count = 0usize;
    for journey in &data.journeys {
        if excluded_topic_ids.contains(&journey.journey_id) {
            excluded_topics_count += 1;
            continue;
        }
        topics.push(Value::Dict(journey_to_dict(journey)));
    }

    let mut visits_list: List = Vec::with_capacity(visits.len());
    for visit in &visits {
        let in_excluded_topic = visit
            .topic_id
            .is_some_and(|topic_id| excluded_topic_ids.contains(topic_id));
        let topic_id = match visit.topic_id {
            Some(topic_id) if !in_excluded_topic => Value::String(topic_id.to_owned()),
            _ => Value::Null,
        };
        // A visit is either exported with its URL and title, or redacted.
        let redacted = in_excluded_topic
            || excluded_domains.contains(String::from_utf8_lossy(visit.url.host()).as_ref())
            || excluded_urls.contains(visit.url.spec());
        let mut visit_dict = dict([
            (
                "t",
                Value::String(format_topics_feedback_time(visit.visit_time)),
            ),
            ("topic_id", topic_id),
            (
                "device",
                Value::String(device_to_string(visit.is_foreign).to_owned()),
            ),
            ("redacted", Value::Bool(redacted)),
        ]);
        if !redacted {
            visit_dict.insert(
                "url".to_owned(),
                Value::String(String::from_utf8_lossy(visit.url.spec()).into_owned()),
            );
            visit_dict.insert(
                "title".to_owned(),
                Value::String(String::from_utf16_lossy(visit.title)),
            );
        }
        visits_list.push(Value::Dict(visit_dict));
    }

    let mut feedbacks: List = Vec::with_capacity(data.feedbacks.len());
    for feedback in &data.feedbacks {
        if excluded_topic_ids.contains(&feedback.id) {
            continue;
        }
        feedbacks.push(Value::Dict(feedback_to_dict(feedback, &excluded_topic_ids)));
    }

    let bundle = dict([
        ("schema_version", Value::Int(TOPICS_FEEDBACK_SCHEMA_VERSION)),
        (
            "exported_at",
            Value::String(format_topics_feedback_time(context.exported_at)),
        ),
        (
            "chrome",
            Value::Dict(dict([
                ("version", Value::String(context.chrome_version.clone())),
                ("channel", Value::String(context.chrome_channel.clone())),
            ])),
        ),
        (
            "feature_params",
            Value::Dict(dict([("Topics", Value::Dict(feature_params))])),
        ),
        ("finch", finch),
        ("window_days", Value::Int(context.window_days)),
        (
            "window_start",
            Value::String(format_topics_feedback_time(context.window_start)),
        ),
        (
            "redaction",
            Value::Dict(dict([
                (
                    "excluded_domains_count",
                    Value::Int(saturating_i32(saturating_u32(excluded_domains.len()))),
                ),
                (
                    "excluded_urls_count",
                    Value::Int(saturating_i32(saturating_u32(excluded_urls.len()))),
                ),
                (
                    "excluded_topics_count",
                    Value::Int(saturating_i32(saturating_u32(excluded_topics_count))),
                ),
            ])),
        ),
        (
            "stats",
            Value::Dict(stats_to_dict(&compute_stats(
                data,
                &visits,
                &excluded_topic_ids,
            ))),
        ),
        ("topics", Value::List(topics)),
        ("visits", Value::List(visits_list)),
        (
            "feedback",
            Value::Dict(dict([
                ("topics", Value::List(feedbacks)),
                (
                    "missing_topics",
                    Value::String(options.missing_topics.clone()),
                ),
            ])),
        ),
    ]);
    Value::Dict(bundle).to_json()
}

#[cfg(test)]
mod tests {
    use super::mojom::{
        DuplicateTopicSnapshot, TopicCollectionFeedback, TopicDefectCategory, TopicFeedback,
        TopicQueryFeedback, TopicRating, TopicSnapshot, TopicsFeedbackExportOptions,
    };
    use super::*;
    use components_history_s1::journeys::journey::JourneyVisitCollection;
    use components_history_s1::journeys::journey_row::JourneyContinuationQuery;
    use url_parse_s1::gurl;

    /// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
    fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = if month > 2 { month - 3 } else { month + 9 };
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// `UtcTime` of the C++ test.
    fn utc_time(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> Time {
        let seconds =
            days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
        Time::from_time_t(seconds)
    }

    struct Times {
        time0: Time,
        time1: Time,
        time2: Time,
        time3: Time,
    }

    fn times() -> Times {
        Times {
            time0: utc_time(2026, 9, 10, 8, 0, 0),
            time1: utc_time(2026, 9, 22, 10, 1, 2)
                + chromium_base::time::TimeDelta::from_micros(123_456),
            time2: utc_time(2026, 9, 22, 10, 5, 0),
            time3: utc_time(2026, 9, 23, 9, 0, 0),
        }
    }

    fn visit(
        url: &str,
        title: &str,
        visit_time: Time,
        is_foreign: bool,
    ) -> TopicsFeedbackHistoryVisit {
        TopicsFeedbackHistoryVisit {
            url: gurl(url),
            title: title.encode_utf16().collect(),
            visit_time,
            is_foreign,
        }
    }

    fn journey_visit(url: &str, visit_time: Time) -> JourneyVisit {
        JourneyVisit::new(gurl(url), Vec::new(), visit_time, false)
    }

    fn journey_visit_foreign(url: &str, visit_time: Time) -> JourneyVisit {
        JourneyVisit::new(gurl(url), Vec::new(), visit_time, true)
    }

    fn journey(id: &str, visits: Vec<JourneyVisit>) -> Journey {
        Journey::new(
            id.to_owned(),
            "Title".to_owned(),
            Time::UNIX_EPOCH,
            None,
            None,
            None,
            visits,
            Vec::new(),
            Vec::new(),
        )
    }

    fn default_options() -> TopicsFeedbackExportOptions {
        TopicsFeedbackExportOptions {
            window_days: DEFAULT_TOPICS_FEEDBACK_WINDOW_DAYS,
            ..Default::default()
        }
    }

    fn bundle(
        data: &TopicsFeedbackExportData,
        context: &TopicsFeedbackExportContext,
        options: &TopicsFeedbackExportOptions,
    ) -> Value {
        Value::from_json(&build_topics_feedback_bundle(data, context, options))
            .expect("the bundle is valid JSON")
    }

    fn visits_of(bundle_value: &Value) -> Vec<Value> {
        bundle_value
            .find_path("visits")
            .and_then(Value::as_list)
            .expect("visits is a list")
            .clone()
    }

    fn json(text: &str) -> Value {
        Value::from_json(text).expect("the expected JSON is valid")
    }

    fn str_field(value: &Value, key: &str) -> Option<String> {
        value
            .find_path(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    fn feedback_topic(id: &str) -> TopicFeedback {
        TopicFeedback {
            id: id.to_owned(),
            snapshot: TopicSnapshot::default(),
            ..Default::default()
        }
    }

    #[test]
    fn clamp_window_days() {
        assert_eq!(1, clamp_topics_feedback_window_days(-3));
        assert_eq!(1, clamp_topics_feedback_window_days(0));
        assert_eq!(5, clamp_topics_feedback_window_days(5));
        assert_eq!(14, clamp_topics_feedback_window_days(14));
        assert_eq!(14, clamp_topics_feedback_window_days(30));
    }

    #[test]
    fn format_time() {
        let t = times();
        assert_eq!(
            "2026-09-22T10:01:02.123456Z",
            format_topics_feedback_time(t.time1)
        );
        assert_eq!(
            "2026-09-22T10:05:00.000000Z",
            format_topics_feedback_time(t.time2)
        );
    }

    #[test]
    fn preview_groups_minimized_visits_by_domain() {
        let t = times();
        let data = TopicsFeedbackExportData {
            journeys: vec![journey(
                "topic",
                vec![journey_visit("https://example.com/a", t.time1)],
            )],
            // Newest first. The fragment is dropped, so both example.com/a visits are
            // the same URL, titled after the newest visit.
            visits: vec![
                visit("https://docs.google.com/d", "Doc", t.time3, false),
                visit("https://example.com/a#section", "A (new)", t.time2, false),
                visit("https://example.com/b", "B", t.time2, false),
                visit("https://example.com/a", "A (old)", t.time1, false),
                visit("chrome://settings", "Settings", t.time1, false),
            ],
            unresolvable_topics: 3,
            ..Default::default()
        };

        let preview = build_topics_feedback_export_preview(&data);

        assert_eq!(1, preview.stats.topics);
        assert_eq!(4, preview.stats.visits);
        // Only the time1 example.com/a visit is linked to the topic.
        assert_eq!(3, preview.stats.unclustered_visits);
        assert_eq!(3, preview.stats.unresolvable_topics);

        assert_eq!(2, preview.domains.len());
        // Default-excluded domains come first, even if visited less.
        let docs = &preview.domains[0];
        assert_eq!("docs.google.com", docs.domain);
        assert_eq!(1, docs.visit_count);
        assert!(docs.default_excluded);

        let example = &preview.domains[1];
        assert_eq!("example.com", example.domain);
        assert_eq!(3, example.visit_count);
        assert!(!example.default_excluded);
        assert_eq!(2, example.urls.len());
        assert_eq!(gurl("https://example.com/a"), example.urls[0].url);
        assert_eq!("A (new)", example.urls[0].title);
        assert_eq!(2, example.urls[0].visit_count);
        assert_eq!(gurl("https://example.com/b"), example.urls[1].url);
        assert_eq!(1, example.urls[1].visit_count);
    }

    #[test]
    fn preview_empty() {
        let preview = build_topics_feedback_export_preview(&TopicsFeedbackExportData::default());
        assert_eq!(0, preview.stats.topics);
        assert_eq!(0, preview.stats.visits);
        assert_eq!(0, preview.stats.unclustered_visits);
        assert!(preview.domains.is_empty());
    }

    #[test]
    fn preview_includes_topic_visits_missing_from_history() {
        let t = times();
        let data = TopicsFeedbackExportData {
            window_start: t.time1,
            journeys: vec![journey(
                "topic",
                vec![
                    JourneyVisit::new(
                        gurl("https://example.com/login"),
                        "Sign in".encode_utf16().collect(),
                        t.time2,
                        false,
                    ),
                    journey_visit("https://example.com/old", t.time0),
                ],
            )],
            ..Default::default()
        };

        let preview = build_topics_feedback_export_preview(&data);

        assert_eq!(1, preview.stats.visits);
        assert_eq!(0, preview.stats.unclustered_visits);
        assert_eq!(1, preview.domains.len());
        assert_eq!(1, preview.domains[0].urls.len());
        assert_eq!(
            gurl("https://example.com/login"),
            preview.domains[0].urls[0].url
        );
        assert_eq!("Sign in", preview.domains[0].urls[0].title);
    }

    #[test]
    fn bundle_links_visits_by_time_and_minimized_url() {
        let t = times();
        let data = TopicsFeedbackExportData {
            journeys: vec![
                journey(
                    "topic-1",
                    vec![
                        journey_visit("https://example.com/a#frag", t.time1),
                        journey_visit("https://example.com/b", t.time2),
                    ],
                ),
                // A visit in two topics is linked to the first.
                journey(
                    "topic-2",
                    vec![
                        journey_visit("https://example.com/b", t.time2),
                        journey_visit("https://example.com/c", t.time3),
                    ],
                ),
            ],
            visits: vec![
                visit("https://example.com/c", "", t.time3, false),
                // Same URL as a topic visit, but a different time.
                visit("https://example.com/c", "", t.time2, false),
                visit("https://example.com/b", "", t.time2, false),
                // Same time as a topic visit, but a different URL.
                visit("https://example.com/z", "", t.time1, false),
                // Matches the topic visit once both fragments are dropped.
                visit("https://example.com/a#other", "", t.time1, false),
            ],
            ..Default::default()
        };

        let value = bundle(
            &data,
            &TopicsFeedbackExportContext::default(),
            &default_options(),
        );
        let visits = visits_of(&value);

        assert_eq!(5, visits.len());
        assert_eq!(
            Some("topic-2"),
            visits[0].find_path("topic_id").and_then(Value::as_str)
        );
        assert_eq!(Some(&Value::Null), visits[1].find_path("topic_id"));
        assert_eq!(
            Some("topic-1"),
            visits[2].find_path("topic_id").and_then(Value::as_str)
        );
        assert_eq!(Some(&Value::Null), visits[3].find_path("topic_id"));
        assert_eq!(
            Some("topic-1"),
            visits[4].find_path("topic_id").and_then(Value::as_str)
        );

        let preview = build_topics_feedback_export_preview(&data);
        assert_eq!(2, preview.stats.unclustered_visits);
    }

    #[test]
    fn bundle_adds_topic_visits_missing_from_history() {
        let t = times();
        let data = TopicsFeedbackExportData {
            window_start: t.time1,
            journeys: vec![journey(
                "topic",
                vec![
                    journey_visit("https://example.com/home", t.time3),
                    JourneyVisit::new(
                        gurl("https://example.com/login#f"),
                        "Sign in".encode_utf16().collect(),
                        t.time2,
                        true,
                    ),
                    // Before the window.
                    journey_visit("https://example.com/old", t.time0),
                ],
            )],
            // History doesn't return the time2 and time0 topic visits.
            visits: vec![
                visit("https://example.com/home", "Home", t.time3, false),
                visit("https://example.com/b", "B", t.time1, false),
            ],
            ..Default::default()
        };

        let value = bundle(
            &data,
            &TopicsFeedbackExportContext::default(),
            &default_options(),
        );
        let expected = json(
            r#"[
    {
      "t": "2026-09-23T09:00:00.000000Z",
      "url": "https://example.com/home",
      "title": "Home",
      "topic_id": "topic",
      "device": "local",
      "redacted": false
    },
    {
      "t": "2026-09-22T10:05:00.000000Z",
      "url": "https://example.com/login",
      "title": "Sign in",
      "topic_id": "topic",
      "device": "synced",
      "redacted": false
    },
    {
      "t": "2026-09-22T10:01:02.123456Z",
      "url": "https://example.com/b",
      "title": "B",
      "topic_id": null,
      "device": "local",
      "redacted": false
    }
  ]"#,
        );
        assert_eq!(expected, Value::List(visits_of(&value)));
    }

    #[test]
    fn bundle_drops_non_web_visits_and_minimizes_urls() {
        let t = times();
        let data = TopicsFeedbackExportData {
            visits: vec![
                visit("chrome://settings", "Settings", t.time3, false),
                visit("file:///home/alice/notes.txt", "notes", t.time3, false),
                visit("data:text/html,hi", "", t.time3, false),
                visit(
                    "chrome-extension://abcdefghijklmnop/page.html",
                    "",
                    t.time3,
                    false,
                ),
                visit(
                    "https://user:pass@example.com/p?q=cats&access_token=x&v=42#f",
                    "Cats",
                    t.time2,
                    false,
                ),
            ],
            ..Default::default()
        };

        let value = bundle(
            &data,
            &TopicsFeedbackExportContext::default(),
            &default_options(),
        );
        let visits = visits_of(&value);

        assert_eq!(1, visits.len());
        assert_eq!(
            Some("https://example.com/p?q=cats&access_token=REDACTED&v=42".to_owned()),
            str_field(&visits[0], "url")
        );
    }

    #[test]
    fn bundle_records_device() {
        let t = times();
        let data = TopicsFeedbackExportData {
            journeys: vec![journey(
                "topic",
                vec![
                    journey_visit_foreign("https://example.com/a", t.time1),
                    journey_visit("https://example.com/b", t.time2),
                ],
            )],
            visits: vec![
                visit("https://example.com/b", "", t.time2, false),
                visit("https://example.com/a", "", t.time1, true),
            ],
            ..Default::default()
        };

        let value = bundle(
            &data,
            &TopicsFeedbackExportContext::default(),
            &default_options(),
        );
        let expected_visits = json(
            r#"[
    {
      "t": "2026-09-22T10:05:00.000000Z",
      "url": "https://example.com/b",
      "title": "",
      "topic_id": "topic",
      "device": "local",
      "redacted": false
    },
    {
      "t": "2026-09-22T10:01:02.123456Z",
      "url": "https://example.com/a",
      "title": "",
      "topic_id": "topic",
      "device": "synced",
      "redacted": false
    }
  ]"#,
        );
        assert_eq!(expected_visits, Value::List(visits_of(&value)));
        let topic_visits = value
            .find_path("topics")
            .and_then(Value::as_list)
            .and_then(|topics| topics.first())
            .and_then(|topic| topic.find_path("visits"));
        assert_eq!(
            Some(&json(
                r#"[
                {"t": "2026-09-22T10:01:02.123456Z", "device": "synced"},
                {"t": "2026-09-22T10:05:00.000000Z", "device": "local"}
              ]"#
            )),
            topic_visits
        );
    }

    #[test]
    fn bundle_excluded_domains_are_redacted_stubs() {
        let t = times();
        let data = TopicsFeedbackExportData {
            journeys: vec![journey(
                "topic",
                vec![journey_visit("https://docs.google.com/d", t.time3)],
            )],
            visits: vec![
                visit("https://docs.google.com/d", "Secret doc", t.time3, false),
                visit("https://mail.google.com/inbox", "Inbox", t.time2, true),
                visit("https://example.com/", "Example", t.time1, false),
            ],
            ..Default::default()
        };
        // mail.google.com is excluded by default but the rater opted it back in.
        let mut options = default_options();
        options.excluded_domains = vec!["docs.google.com".to_owned(), "example.com".to_owned()];

        let value = bundle(&data, &TopicsFeedbackExportContext::default(), &options);
        let expected = json(
            r#"[
    {
      "t": "2026-09-23T09:00:00.000000Z",
      "topic_id": "topic",
      "device": "local",
      "redacted": true
    },
    {
      "t": "2026-09-22T10:05:00.000000Z",
      "url": "https://mail.google.com/inbox",
      "title": "Inbox",
      "topic_id": null,
      "device": "synced",
      "redacted": false
    },
    {
      "t": "2026-09-22T10:01:02.123456Z",
      "topic_id": null,
      "device": "local",
      "redacted": true
    }
  ]"#,
        );
        assert_eq!(expected, Value::List(visits_of(&value)));
    }

    #[test]
    fn bundle_excluded_urls_are_redacted_stubs() {
        let t = times();
        let data = TopicsFeedbackExportData {
            visits: vec![
                visit("https://example.com/private", "Private", t.time3, false),
                visit("https://example.com/public", "Public", t.time2, false),
                visit(
                    "https://example.com/private#again",
                    "Private",
                    t.time1,
                    true,
                ),
            ],
            ..Default::default()
        };
        let mut options = default_options();
        // Unminimized URLs are matched after minimization.
        options.excluded_urls = vec![gurl("https://example.com/private#frag")];

        let value = bundle(&data, &TopicsFeedbackExportContext::default(), &options);
        let expected = json(
            r#"[
    {
      "t": "2026-09-23T09:00:00.000000Z",
      "topic_id": null,
      "device": "local",
      "redacted": true
    },
    {
      "t": "2026-09-22T10:05:00.000000Z",
      "url": "https://example.com/public",
      "title": "Public",
      "topic_id": null,
      "device": "local",
      "redacted": false
    },
    {
      "t": "2026-09-22T10:01:02.123456Z",
      "topic_id": null,
      "device": "synced",
      "redacted": true
    }
  ]"#,
        );
        assert_eq!(expected, Value::List(visits_of(&value)));
    }

    #[test]
    fn bundle_redacts_topic_visits_missing_from_history() {
        let t = times();
        let data = TopicsFeedbackExportData {
            journeys: vec![journey(
                "topic",
                vec![journey_visit("https://example.com/login", t.time2)],
            )],
            ..Default::default()
        };
        let mut options = default_options();
        options.excluded_urls = vec![gurl("https://example.com/login")];

        let value = bundle(&data, &TopicsFeedbackExportContext::default(), &options);
        let expected = json(
            r#"[{
    "t": "2026-09-22T10:05:00.000000Z",
    "topic_id": "topic",
    "device": "local",
    "redacted": true
  }]"#,
        );
        assert_eq!(expected, Value::List(visits_of(&value)));
    }

    #[test]
    fn bundle_excluded_topics_are_left_out() {
        let t = times();
        let data = TopicsFeedbackExportData {
            // The shared visit is in both topics, so it stays linked to the kept one.
            journeys: vec![
                journey(
                    "left-out",
                    vec![
                        journey_visit("https://a.com/shared", t.time2),
                        journey_visit("https://a.com/private", t.time1),
                        journey_visit("https://a.com/missing", t.time3),
                    ],
                ),
                journey("kept", vec![journey_visit("https://a.com/shared", t.time2)]),
            ],
            visits: vec![
                visit("https://a.com/shared", "Shared", t.time2, false),
                visit("https://a.com/private", "Private", t.time1, false),
            ],
            feedbacks: vec![feedback_topic("left-out"), feedback_topic("kept")],
            ..Default::default()
        };
        let mut options = default_options();
        options.excluded_topic_ids = vec!["left-out".to_owned()];

        let value = bundle(&data, &TopicsFeedbackExportContext::default(), &options);

        let topics = value
            .find_path("topics")
            .and_then(Value::as_list)
            .expect("topics");
        assert_eq!(1, topics.len());
        assert_eq!(Some("kept".to_owned()), str_field(&topics[0], "id"));
        let feedbacks = value
            .find_path("feedback.topics")
            .and_then(Value::as_list)
            .expect("feedback.topics");
        assert_eq!(1, feedbacks.len());
        assert_eq!(Some("kept".to_owned()), str_field(&feedbacks[0], "id"));
        assert_eq!(
            Some(&Value::Int(1)),
            value.find_path("redaction.excluded_topics_count")
        );
        assert_eq!(Some(&Value::Int(1)), value.find_path("stats.topics"));
        assert_eq!(
            Some(&Value::Int(2)),
            value.find_path("stats.unclustered_visits")
        );
        let expected = json(
            r#"[
    {
      "t": "2026-09-23T09:00:00.000000Z",
      "topic_id": null,
      "device": "local",
      "redacted": true
    },
    {
      "t": "2026-09-22T10:05:00.000000Z",
      "url": "https://a.com/shared",
      "title": "Shared",
      "topic_id": "kept",
      "device": "local",
      "redacted": false
    },
    {
      "t": "2026-09-22T10:01:02.123456Z",
      "topic_id": null,
      "device": "local",
      "redacted": true
    }
  ]"#,
        );
        assert_eq!(expected, Value::List(visits_of(&value)));
    }

    #[test]
    fn bundle_visits_link_to_kept_topic_in_any_order() {
        let t = times();
        let data = TopicsFeedbackExportData {
            // "a.com/kept" is in a kept topic listed before a left-out one, and
            // "a.com/left-out" is only in left-out topics.
            journeys: vec![
                journey("kept", vec![journey_visit("https://a.com/kept", t.time2)]),
                journey(
                    "left-out-1",
                    vec![
                        journey_visit("https://a.com/kept", t.time2),
                        journey_visit("https://a.com/left-out", t.time1),
                    ],
                ),
                journey(
                    "left-out-2",
                    vec![journey_visit("https://a.com/left-out", t.time1)],
                ),
            ],
            visits: vec![
                visit("https://a.com/kept", "Kept", t.time2, false),
                visit("https://a.com/left-out", "Left out", t.time1, false),
            ],
            ..Default::default()
        };
        let mut options = default_options();
        options.excluded_topic_ids = vec!["left-out-1".to_owned(), "left-out-2".to_owned()];

        let value = bundle(&data, &TopicsFeedbackExportContext::default(), &options);
        let expected = json(
            r#"[
    {
      "t": "2026-09-22T10:05:00.000000Z",
      "url": "https://a.com/kept",
      "title": "Kept",
      "topic_id": "kept",
      "device": "local",
      "redacted": false
    },
    {
      "t": "2026-09-22T10:01:02.123456Z",
      "topic_id": null,
      "device": "local",
      "redacted": true
    }
  ]"#,
        );
        assert_eq!(expected, Value::List(visits_of(&value)));
    }

    #[test]
    fn bundle_drops_duplicate_of_excluded_topic() {
        let t = times();
        let mut kept = feedback_topic("kept");
        kept.duplicate_of = Some(DuplicateTopicSnapshot {
            id: "left-out".to_owned(),
            title: "Left out".to_owned(),
            visit_times: vec![t.time2],
        });
        let data = TopicsFeedbackExportData {
            feedbacks: vec![kept],
            ..Default::default()
        };
        let mut options = default_options();
        options.excluded_topic_ids = vec!["left-out".to_owned()];

        let value = bundle(&data, &TopicsFeedbackExportContext::default(), &options);
        let feedbacks = value
            .find_path("feedback.topics")
            .and_then(Value::as_list)
            .expect("feedback.topics");
        assert_eq!(1, feedbacks.len());
        assert_eq!(Some(&Value::Null), feedbacks[0].find_path("duplicate_of"));
    }

    #[test]
    fn bundle_keeps_titles_of_unredacted_visits() {
        let t = times();
        let data = TopicsFeedbackExportData {
            visits: vec![
                visit("https://a.com/", "A", t.time2, false),
                visit("https://b.com/", "B", t.time1, false),
            ],
            ..Default::default()
        };

        let value = bundle(
            &data,
            &TopicsFeedbackExportContext::default(),
            &default_options(),
        );
        let visits = visits_of(&value);

        assert_eq!(2, visits.len());
        assert_eq!(Some("A".to_owned()), str_field(&visits[0], "title"));
        assert_eq!(Some("B".to_owned()), str_field(&visits[1], "title"));
    }

    #[test]
    fn bundle_feedback_duplicate_of() {
        let t = times();
        let mut feedback = feedback_topic("topic-1");
        feedback.snapshot.title = "Topic 1".to_owned();
        feedback.snapshot.time_rated = t.time3;
        feedback.rating = TopicRating::Liked;
        feedback.duplicate_of = Some(DuplicateTopicSnapshot {
            id: "topic-2".to_owned(),
            title: "Topic 2".to_owned(),
            visit_times: vec![t.time2],
        });
        let data = TopicsFeedbackExportData {
            feedbacks: vec![feedback],
            ..Default::default()
        };

        let value = bundle(
            &data,
            &TopicsFeedbackExportContext::default(),
            &default_options(),
        );
        let expected = json(
            r#"[{
    "id": "topic-1",
    "snapshot": {
      "title": "Topic 1",
      "emoji": "",
      "overview": "",
      "visit_times": [],
      "time_rated": "2026-09-23T09:00:00.000000Z"
    },
    "rating": "liked",
    "defects": [],
    "comment": "",
    "query_feedbacks": [],
    "rejected_visits": [],
    "duplicate_of": {
      "id": "topic-2",
      "title": "Topic 2",
      "visit_times": ["2026-09-22T10:05:00.000000Z"]
    },
    "collection_feedbacks": []
  }]"#,
        );
        assert_eq!(Some(&expected), value.find_path("feedback.topics"),);
    }

    #[test]
    fn bundle_matches_schema() {
        let t = times();
        let data = TopicsFeedbackExportData {
            journeys: vec![Journey::new(
                "topic-1".to_owned(),
                "Trip planning".to_owned(),
                t.time3,
                Some("E".to_owned()),
                Some("Long overview".to_owned()),
                None,
                vec![
                    journey_visit("https://example.com/a#frag", t.time1),
                    journey_visit_foreign("https://other.com/x", t.time0),
                ],
                vec![JourneyContinuationQuery::new(
                    "Query title".to_owned(),
                    "Query prompt".to_owned(),
                )],
                vec![JourneyVisitCollection::new(
                    "Pages you compared".to_owned(),
                    vec![
                        journey_visit("https://example.com/a#frag", t.time1),
                        journey_visit_foreign("https://other.com/x", t.time0),
                    ],
                )],
            )],
            visits: vec![
                visit("https://docs.google.com/doc", "Doc", t.time3, false),
                visit("https://news.com/?token=abc&q=1", "News", t.time2, true),
                visit("chrome://settings", "Settings", t.time1, false),
                visit("https://example.com/a", "Page A", t.time1, false),
            ],
            unresolvable_topics: 2,
            // After time0, so the other.com topic visit isn't added to "visits".
            window_start: utc_time(2026, 9, 19, 21, 0, 0),
            feedbacks: vec![TopicFeedback {
                id: "topic-1".to_owned(),
                snapshot: TopicSnapshot {
                    title: "Trip planning".to_owned(),
                    emoji: "E".to_owned(),
                    overview: "Long overview".to_owned(),
                    visit_times: vec![t.time1, t.time0],
                    time_rated: t.time3,
                },
                rating: TopicRating::Disliked,
                defects: vec![
                    TopicDefectCategory::TooBroad,
                    TopicDefectCategory::Other,
                    TopicDefectCategory::Outdated,
                ],
                comment: "Needs narrower scoping.".to_owned(),
                query_feedbacks: vec![TopicQueryFeedback {
                    index: 0,
                    query_text: "Query title".to_owned(),
                    liked: true,
                }],
                rejected_visits: vec![t.time0],
                duplicate_of: None,
                collection_feedbacks: vec![TopicCollectionFeedback {
                    title: "Pages you compared".to_owned(),
                    rating: TopicRating::Disliked,
                    rejected_item_visits: vec![t.time0],
                }],
            }],
        };

        let context = TopicsFeedbackExportContext {
            exported_at: utc_time(2026, 9, 24, 21, 0, 0),
            window_start: utc_time(2026, 9, 19, 21, 0, 0),
            window_days: 5,
            chrome_version: "155.0.8043.0".to_owned(),
            chrome_channel: "canary".to_owned(),
            finch: Some(FinchGroup {
                trial: "TopicsStudy".to_owned(),
                group: "Enabled".to_owned(),
            }),
            feature_params: BTreeMap::from([("fishfood_feedback".to_owned(), "true".to_owned())]),
        };
        let options = TopicsFeedbackExportOptions {
            window_days: 5,
            excluded_domains: vec!["docs.google.com".to_owned()],
            missing_topics: "A topic about my garden.".to_owned(),
            ..Default::default()
        };

        let value = bundle(&data, &context, &options);
        let expected = json(
            r#"{
    "schema_version": 2,
    "exported_at": "2026-09-24T21:00:00.000000Z",
    "chrome": {"version": "155.0.8043.0", "channel": "canary"},
    "feature_params": {"Topics": {"fishfood_feedback": "true"}},
    "finch": {"trial": "TopicsStudy", "group": "Enabled"},
    "window_days": 5,
    "window_start": "2026-09-19T21:00:00.000000Z",
    "redaction": {
      "excluded_domains_count": 1,
      "excluded_urls_count": 0,
      "excluded_topics_count": 0
    },
    "stats": {
      "topics": 1,
      "visits": 3,
      "unclustered_visits": 2,
      "unresolvable_topics": 2
    },
    "topics": [{
      "id": "topic-1",
      "title": "Trip planning",
      "emoji": "E",
      "overview": "Long overview",
      "short_overview": "",
      "created_at": "2026-09-23T09:00:00.000000Z",
      "visits": [
        {"t": "2026-09-22T10:01:02.123456Z", "device": "local"},
        {"t": "2026-09-10T08:00:00.000000Z", "device": "synced"}
      ],
      "continuation_queries": [
        {"title": "Query title", "prompt": "Query prompt"}
      ],
      "collections": [{
        "title": "Pages you compared",
        "visit_times": [
          "2026-09-22T10:01:02.123456Z",
          "2026-09-10T08:00:00.000000Z"
        ]
      }]
    }],
    "visits": [
      {
        "t": "2026-09-23T09:00:00.000000Z",
        "topic_id": null,
        "device": "local",
        "redacted": true
      },
      {
        "t": "2026-09-22T10:05:00.000000Z",
        "url": "https://news.com/?token=REDACTED&q=1",
        "title": "News",
        "topic_id": null,
        "device": "synced",
        "redacted": false
      },
      {
        "t": "2026-09-22T10:01:02.123456Z",
        "url": "https://example.com/a",
        "title": "Page A",
        "topic_id": "topic-1",
        "device": "local",
        "redacted": false
      }
    ],
    "feedback": {
      "topics": [{
        "id": "topic-1",
        "snapshot": {
          "title": "Trip planning",
          "emoji": "E",
          "overview": "Long overview",
          "visit_times": [
            "2026-09-22T10:01:02.123456Z",
            "2026-09-10T08:00:00.000000Z"
          ],
          "time_rated": "2026-09-23T09:00:00.000000Z"
        },
        "rating": "disliked",
        "defects": ["too_broad", "other", "outdated"],
        "comment": "Needs narrower scoping.",
        "query_feedbacks": [
          {"index": 0, "query_text": "Query title", "liked": true}
        ],
        "rejected_visits": ["2026-09-10T08:00:00.000000Z"],
        "duplicate_of": null,
        "collection_feedbacks": [{
          "title": "Pages you compared",
          "rating": "disliked",
          "rejected_item_visits": ["2026-09-10T08:00:00.000000Z"]
        }]
      }],
      "missing_topics": "A topic about my garden."
    }
  }"#,
        );
        assert_eq!(expected, value);
    }

    #[test]
    fn bundle_no_finch_trial() {
        let value = bundle(
            &TopicsFeedbackExportData::default(),
            &TopicsFeedbackExportContext::default(),
            &default_options(),
        );
        assert_eq!(Some(&Value::Null), value.find_path("finch"));
        assert_eq!(Some(&json("{}")), value.find_path("feature_params.Topics"));
    }
}
