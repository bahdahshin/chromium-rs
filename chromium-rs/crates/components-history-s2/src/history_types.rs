// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/history_types.{h,cc}`.
//!
//! The C++ `base::Time::Now()` and `Time::LocalMidnight()` calls are taken as
//! arguments, because `chromium-base` has no system clock and no time zone.
//! `std::u16string` is `Vec<u16>`, `std::map` and `std::set` are `BTreeMap`
//! and `BTreeSet`, and `std::optional` is `Option`.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Index, IndexMut};

use chromium_base::time::{Time, TimeDelta};
use components_feature_engagement_s1::session_id::SessionID;
use components_history_s1::url_row::{URLResult, URLRow, UrlId, VisitContentAnnotations, VisitId};
use components_segmentation_platform_s2::history_context::ContextID;
use components_segmentation_platform_s5::history::core::browser::page_usage_data::PageUsageData;
use components_segmentation_platform_s5::history::core::browser::segment_scorer::LocalTimeZone;
use components_sync_device_info_s1::device_info::{FormFactor, OsType};
use query_parser::{MatchPosition, MatchingAlgorithm};
use ui_base_s1::page_transition_types::PageTransition;
use url_s2::gurl::GURL;

/// `history::RedirectList`.
pub type RedirectList = Vec<GURL>;

/// `history::SegmentID`: URL segments for the most visited view.
pub type SegmentId = i64;

/// `history::VisitedLinkID`.
pub type VisitedLinkId = i64;

/// `kInvalidVisitedLinkID`.
pub const INVALID_VISITED_LINK_ID: VisitedLinkId = 0;

/// `history::VisitSource`. The discriminants are the stored values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VisitSource {
    /// `SOURCE_SYNCED`: synchronized from somewhere else. It is the zero value.
    #[default]
    Synced = 0,
    /// `SOURCE_BROWSED`: user browsed.
    Browsed = 1,
    /// `SOURCE_EXTENSION`: added by an extension.
    Extension = 2,
    /// `SOURCE_FIREFOX_IMPORTED`.
    FirefoxImported = 3,
    /// `SOURCE_IE_IMPORTED`.
    IeImported = 4,
    /// `SOURCE_SAFARI_IMPORTED`.
    SafariImported = 5,
    /// `SOURCE_ACTOR`: added by the GLIC actor.
    Actor = 6,
    /// `SOURCE_OS_MIGRATION_IMPORTED`.
    OsMigrationImported = 7,
}

/// `history::VisitSourceMap`.
pub type VisitSourceMap = BTreeMap<VisitId, VisitSource>;

/// `kNoAppIdFilter`.
pub const NO_APP_ID_FILTER: Option<String> = None;

/// `history::ClusterId`, which is `base::IdType64<ClusterIdTag>`. Zero is the
/// default value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClusterId(u64);

impl ClusterId {
    /// Wraps a raw ID.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The raw ID.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// `history::VisitRow`: one visit to a URL.
#[derive(Clone, Debug, PartialEq)]
pub struct VisitRow {
    pub visit_id: VisitId,
    pub url_id: UrlId,
    pub visit_time: Time,
    pub referring_visit: VisitId,
    pub external_referrer_url: GURL,
    pub transition: PageTransition,
    pub segment_id: SegmentId,
    pub visit_duration: TimeDelta,
    pub incremented_omnibox_typed_score: bool,
    pub opener_visit: VisitId,
    pub consider_for_ntp_most_visited: bool,
    pub originator_cache_guid: String,
    pub originator_visit_id: VisitId,
    pub originator_referring_visit: VisitId,
    pub originator_opener_visit: VisitId,
    pub is_known_to_sync: bool,
    pub visited_link_id: VisitedLinkId,
    pub app_id: Option<String>,
    pub source: Option<VisitSource>,
}

impl Default for VisitRow {
    /// `VisitRow()`.
    fn default() -> Self {
        Self {
            visit_id: 0,
            url_id: 0,
            visit_time: Time::default(),
            referring_visit: 0,
            external_referrer_url: GURL::default(),
            transition: PageTransition::LINK,
            segment_id: 0,
            visit_duration: TimeDelta::ZERO,
            incremented_omnibox_typed_score: false,
            opener_visit: 0,
            consider_for_ntp_most_visited: true,
            originator_cache_guid: String::new(),
            originator_visit_id: 0,
            originator_referring_visit: 0,
            originator_opener_visit: 0,
            is_known_to_sync: false,
            visited_link_id: INVALID_VISITED_LINK_ID,
            app_id: None,
            source: None,
        }
    }
}

impl VisitRow {
    /// `VisitRow(URLID, Time, VisitID, PageTransition, SegmentID, bool, VisitID)`.
    pub fn new(
        url_id: UrlId,
        visit_time: Time,
        referring_visit: VisitId,
        transition: PageTransition,
        segment_id: SegmentId,
        incremented_omnibox_typed_score: bool,
        opener_visit: VisitId,
    ) -> Self {
        Self {
            url_id,
            visit_time,
            referring_visit,
            transition,
            segment_id,
            incremented_omnibox_typed_score,
            opener_visit,
            ..Self::default()
        }
    }

    /// `VisitRow::operator<`: orders visits by `visit_time` only.
    pub fn visit_time_lt(&self, other: &Self) -> bool {
        self.visit_time < other.visit_time
    }
}

/// `history::VisitVector`.
pub type VisitVector = Vec<VisitRow>;

/// `history::VisitInfo`.
pub type VisitInfo = (Time, PageTransition);

/// `history::VisitUpdateReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisitUpdateReason {
    SetPageLanguage,
    SetPasswordState,
    UpdateVisitDuration,
    UpdateTransition,
    UpdateSyncedVisit,
    AddContextAnnotations,
    SetOnCloseContextAnnotations,
}

/// `history::VisitResponseCodeCategory`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VisitResponseCodeCategory {
    /// `kNot404`.
    #[default]
    Not404,
    /// `k404`.
    Is404,
}

/// `history::VisitContextEphemerality`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VisitContextEphemerality {
    #[default]
    NotEphemeral,
    Ephemeral,
}

/// `history::VisitedLinkRow`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct VisitedLinkRow {
    pub id: VisitedLinkId,
    pub link_url_id: UrlId,
    pub top_level_url: GURL,
    pub frame_url: GURL,
    pub visit_count: i32,
}

/// `history::VisitedLinkRows`.
pub type VisitedLinkRows = Vec<VisitedLinkRow>;

/// `history::QueryResults`: the results of a history query, with an index from
/// each URL to the positions of its results.
#[derive(Debug, Default)]
pub struct QueryResults {
    has_more_results: bool,
    results: Vec<URLResult>,
    url_to_results: BTreeMap<GURL, Vec<usize>>,
}

impl QueryResults {
    /// `set_has_more_results()`.
    pub fn set_has_more_results(&mut self, has_more: bool) {
        self.has_more_results = has_more;
    }

    /// `has_more_results()`.
    pub fn has_more_results(&self) -> bool {
        self.has_more_results
    }

    /// `size()`.
    pub fn size(&self) -> usize {
        self.results.len()
    }

    /// `empty()`.
    pub fn empty(&self) -> bool {
        self.results.is_empty()
    }

    /// `back()`. It returns `None` for an empty list.
    pub fn back(&self) -> Option<&URLResult> {
        self.results.last()
    }

    /// `back()` that can change the result. Returns `None` when the list is
    /// empty.
    pub fn back_mut(&mut self) -> Option<&mut URLResult> {
        self.results.last_mut()
    }

    /// `begin()` and `end()`: iterates over the results in order.
    pub fn iter(&self) -> std::slice::Iter<'_, URLResult> {
        self.results.iter()
    }

    /// `rbegin()` and `rend()`: iterates over the results from the last.
    pub fn reverse_iter(&self) -> std::iter::Rev<std::slice::Iter<'_, URLResult>> {
        self.results.iter().rev()
    }

    /// `MatchesForURL()`. It returns the indices of the results for `url`, or
    /// `None` when there are none. The C++ `num_matches` output is the length
    /// of the slice.
    pub fn matches_for_url(&self, url: &GURL) -> Option<&[usize]> {
        self.url_to_results.get(url).map(Vec::as_slice)
    }

    /// `Swap()`.
    pub fn swap(&mut self, other: &mut QueryResults) {
        std::mem::swap(&mut self.has_more_results, &mut other.has_more_results);
        std::mem::swap(&mut self.results, &mut other.results);
        std::mem::swap(&mut self.url_to_results, &mut other.url_to_results);
    }

    /// `SetURLResults()`. It replaces the results and rebuilds the index.
    pub fn set_url_results(&mut self, results: Vec<URLResult>) {
        self.results = results;
        self.url_to_results.clear();
        let urls: Vec<GURL> = self.results.iter().map(|r| r.url().clone()).collect();
        for (index, url) in urls.into_iter().enumerate() {
            self.add_url_usage_at_index(url, index);
        }
    }

    /// `DeleteURL()`: removes every result for `url`.
    pub fn delete_url(&mut self, url: &GURL) {
        while let Some(first) = self
            .matches_for_url(url)
            .and_then(|matches| matches.first().copied())
        {
            self.delete_range(first, first);
        }
    }

    /// `DeleteRange()`: removes the results from `begin` to `end`, both
    /// included.
    ///
    /// # Panics
    ///
    /// Panics when `begin > end` or `end` is not less than `size()`. C++ checks
    /// this with a DCHECK.
    pub fn delete_range(&mut self, begin: usize, end: usize) {
        assert!(begin <= end && begin < self.size() && end < self.size());
        let mut urls_modified = BTreeSet::new();
        for result in &self.results[begin..=end] {
            urls_modified.insert(result.url().clone());
        }
        self.results.drain(begin..=end);
        for url in &urls_modified {
            let Some(indices) = self.url_to_results.get_mut(url) else {
                // The index entry is missing, which is a bug. Skip the URL.
                debug_assert!(false, "every modified URL has an index entry");
                continue;
            };
            indices.retain(|&i| i < begin || i > end);
            if indices.is_empty() {
                self.url_to_results.remove(url);
            }
        }
        // Results after the deleted range move down by the number of deleted
        // results. `end` is `usize::MAX` in C++, so every later index moves.
        let count = end - begin + 1;
        self.adjust_result_map(end + 1, usize::MAX, -(count as isize));
    }

    fn add_url_usage_at_index(&mut self, url: GURL, index: usize) {
        self.url_to_results.entry(url).or_default().push(index);
    }

    fn adjust_result_map(&mut self, begin: usize, end: usize, delta: isize) {
        for indices in self.url_to_results.values_mut() {
            for index in indices.iter_mut() {
                if *index >= begin && *index <= end {
                    *index = index.wrapping_add_signed(delta);
                }
            }
        }
    }
}

impl Index<usize> for QueryResults {
    type Output = URLResult;

    /// `operator[]`. Panics when `i` is out of range, like the C++ vector
    /// access does in checked builds.
    fn index(&self, i: usize) -> &URLResult {
        &self.results[i]
    }
}

impl IndexMut<usize> for QueryResults {
    fn index_mut(&mut self, i: usize) -> &mut URLResult {
        &mut self.results[i]
    }
}

/// `history::VisitQuery404sPolicy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VisitQuery404sPolicy {
    #[default]
    Include404s,
    Exclude404s,
}

/// `history::QueryOptions`.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryOptions {
    pub begin_time: Time,
    pub end_time: Time,
    pub max_count: i32,
    pub policy_for_404_visits: VisitQuery404sPolicy,
    pub duplicate_policy: DuplicateHandling,
    pub matching_algorithm: Option<MatchingAlgorithm>,
    pub hostname_suffix: String,
    pub visit_order: VisitOrder,
    pub app_id: Option<String>,
    pub include_actor_visits: bool,
    pub include_user_visits: bool,
    pub restrict_to_synced_urls: bool,
    pub client_ids: Vec<String>,
}

/// `QueryOptions::DuplicateHandling`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DuplicateHandling {
    #[default]
    RemoveAllDuplicates,
    RemoveDuplicatesPerDay,
    KeepAllDuplicates,
}

/// `QueryOptions::VisitOrder`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VisitOrder {
    #[default]
    RecentFirst,
    OldestFirst,
}

impl Default for QueryOptions {
    fn default() -> Self {
        Self {
            begin_time: Time::default(),
            end_time: Time::default(),
            max_count: 0,
            policy_for_404_visits: VisitQuery404sPolicy::Include404s,
            duplicate_policy: DuplicateHandling::RemoveAllDuplicates,
            matching_algorithm: None,
            hostname_suffix: String::new(),
            visit_order: VisitOrder::RecentFirst,
            app_id: None,
            include_actor_visits: false,
            include_user_visits: true,
            restrict_to_synced_urls: false,
            client_ids: Vec::new(),
        }
    }
}

impl QueryOptions {
    /// `SetRecentDayRange()`. `now` is `base::Time::Now()`.
    pub fn set_recent_day_range(&mut self, now: Time, days_ago: i32) {
        self.end_time = now;
        self.begin_time = now - TimeDelta::from_days(i64::from(days_ago));
    }

    /// `EffectiveBeginTime()`: the begin time as microseconds since the origin.
    pub fn effective_begin_time(&self) -> i64 {
        self.begin_time.since_origin().in_micros()
    }

    /// `EffectiveEndTime()`. A null end time means no end.
    pub fn effective_end_time(&self) -> i64 {
        if self.end_time.is_null() {
            i64::MAX
        } else {
            self.end_time.since_origin().in_micros()
        }
    }

    /// `EffectiveMaxCount()`. Zero means no limit.
    pub fn effective_max_count(&self) -> i32 {
        if self.max_count != 0 {
            self.max_count
        } else {
            i32::MAX
        }
    }
}

/// `history::QueryURLResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueryURLResult {
    pub success: bool,
    pub row: URLRow,
}

/// `history::QueryURLAndVisitsResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueryURLAndVisitsResult {
    pub success: bool,
    pub row: URLRow,
    pub visits: VisitVector,
}

/// `history::VisibleVisitCountToHostResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VisibleVisitCountToHostResult {
    pub success: bool,
    pub count: i32,
    pub first_visit: Time,
}

/// `history::MostVisitedURL`. Two rows are equal when their URLs are equal.
#[derive(Clone, Debug, Default)]
pub struct MostVisitedURL {
    /// The URL of the page.
    pub url: GURL,
    /// The title of the page.
    pub title: Vec<u16>,
    /// The page visit count.
    pub visit_count: i32,
    /// The time of the last visit to the page.
    pub last_visit_time: Time,
    /// The frecency score of the page.
    pub score: f64,
}

impl MostVisitedURL {
    /// `MostVisitedURL(const GURL&, const std::u16string&)`.
    pub fn new(url: GURL, title: Vec<u16>) -> Self {
        Self {
            url,
            title,
            ..Self::default()
        }
    }
}

impl PartialEq for MostVisitedURL {
    fn eq(&self, other: &Self) -> bool {
        self.url == other.url
    }
}

/// `history::FilteredURL`.
#[derive(Clone, Debug, Default)]
pub struct FilteredURL {
    pub url: GURL,
    pub title: Vec<u16>,
    pub score: f64,
    pub extended_info: FilteredUrlExtendedInfo,
}

/// `FilteredURL::ExtendedInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilteredUrlExtendedInfo {
    pub total_visits: u32,
    pub visits: u32,
    pub duration_opened: i64,
    pub last_visit_time: Time,
}

impl FilteredURL {
    /// `explicit FilteredURL(const PageUsageData&)`.
    pub fn new(page_data: &PageUsageData) -> Self {
        Self {
            url: page_data.get_url().clone(),
            title: page_data.get_title().to_vec(),
            score: page_data.get_score(),
            extended_info: FilteredUrlExtendedInfo::default(),
        }
    }
}

/// `history::GetAllAppIdsResult`.
#[derive(Clone, Debug, Default)]
pub struct GetAllAppIdsResult {
    pub app_ids: Vec<String>,
}

/// `history::DomainsVisitedResult`.
#[derive(Clone, Debug, Default)]
pub struct DomainsVisitedResult {
    pub locally_visited_domains: Vec<String>,
    pub all_visited_domains: Vec<String>,
}

/// `history::Opener`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opener {
    pub context_id: ContextID,
    pub nav_entry_id: i32,
    pub url: GURL,
}

impl Opener {
    /// `Opener(ContextID, int, const GURL&)`.
    pub fn new(context_id: ContextID, nav_entry_id: i32, url: GURL) -> Self {
        Self {
            context_id,
            nav_entry_id,
            url,
        }
    }
}

/// `history::MostVisitedURLList`.
pub type MostVisitedURLList = Vec<MostVisitedURL>;

/// `history::MostVisitedURLWithRank`.
#[derive(Clone, Debug, Default)]
pub struct MostVisitedURLWithRank {
    pub url: MostVisitedURL,
    pub rank: i32,
}

/// `history::MostVisitedURLWithRankList`.
pub type MostVisitedURLWithRankList = Vec<MostVisitedURLWithRank>;

/// `history::TopSitesDelta`.
#[derive(Clone, Debug, Default)]
pub struct TopSitesDelta {
    pub deleted: MostVisitedURLList,
    pub added: MostVisitedURLWithRankList,
    pub moved: MostVisitedURLWithRankList,
}

/// `history::OriginCountAndLastVisitMap`.
pub type OriginCountAndLastVisitMap = BTreeMap<GURL, (i32, Time)>;

/// `history::SyncDeviceInfoMap`.
pub type SyncDeviceInfoMap = BTreeMap<String, (OsType, FormFactor)>;

/// `history::HistoryCountResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HistoryCountResult {
    pub success: bool,
    pub count: i32,
}

/// `history::DomainMetricCountType`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DomainMetricCountType {
    pub count: i32,
    pub start_time: Time,
}

impl DomainMetricCountType {
    /// `DomainMetricCountType(int, const base::Time&)`.
    pub fn new(metric_count: i32, metric_start_time: Time) -> Self {
        Self {
            count: metric_count,
            start_time: metric_start_time,
        }
    }
}

/// `history::DomainMetricSet`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DomainMetricSet {
    pub one_day_metric: Option<DomainMetricCountType>,
    pub seven_day_metric: Option<DomainMetricCountType>,
    pub twenty_eight_day_metric: Option<DomainMetricCountType>,
    pub end_time: Time,
}

/// `history::DomainDiversityResults`.
pub type DomainDiversityResults = Vec<DomainMetricSet>;

/// `history::DomainDiversityCallback`, a `base::OnceCallback`.
pub type DomainDiversityCallback = Box<dyn FnOnce(DomainDiversityResults)>;

/// `history::DomainMetricBitmaskType`.
pub type DomainMetricBitmaskType = u32;

/// `history::DomainMetricType`: the bits of a `DomainMetricBitmaskType`.
pub struct DomainMetricType;

impl DomainMetricType {
    /// `kNoMetric`.
    pub const NO_METRIC: DomainMetricBitmaskType = 0;
    /// `kEnableLast1DayMetric`.
    pub const ENABLE_LAST_1_DAY_METRIC: DomainMetricBitmaskType = 1 << 0;
    /// `kEnableLast7DayMetric`.
    pub const ENABLE_LAST_7_DAY_METRIC: DomainMetricBitmaskType = 1 << 1;
    /// `kEnableLast28DayMetric`.
    pub const ENABLE_LAST_28_DAY_METRIC: DomainMetricBitmaskType = 1 << 2;
}

/// `history::HistoryLastVisitResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryLastVisitResult {
    pub success: bool,
    pub last_visit: Time,
    pub last_visited_url: GURL,
}

/// `history::DailyVisitsResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DailyVisitsResult {
    pub success: bool,
    pub days_with_visits: i32,
    pub total_visits: i32,
}

/// `history::ExpireHistoryArgs`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExpireHistoryArgs {
    pub urls: BTreeSet<GURL>,
    pub begin_time: Time,
    pub end_time: Time,
    pub restrict_app_id: Option<String>,
}

impl ExpireHistoryArgs {
    /// `SetTimeRangeForOneDay()`: the local day that contains `time`. The begin
    /// is `time.LocalMidnight()`. The end is `time.NextLocalMidnight()`, which
    /// is `LocalMidnightWithOffset(1)`: the local midnight of the local midnight
    /// shifted by 12 hours and one day. Adding a day to the midnight directly
    /// is wrong on a day of 25 hours, so C++ does not do it.
    pub fn set_time_range_for_one_day(&mut self, time: Time, zone: &dyn LocalTimeZone) {
        let midnight = zone.local_midnight(time);
        self.begin_time = midnight;
        self.end_time =
            zone.local_midnight(midnight + TimeDelta::from_hours(12) + TimeDelta::from_days(1));
    }
}

/// `history::DeletionTimeRange`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeletionTimeRange {
    begin: Time,
    end: Time,
}

impl DeletionTimeRange {
    /// `DeletionTimeRange()`, private in C++: an inverted range.
    fn invalid_range() -> Self {
        Self {
            begin: Time::MAX,
            end: Time::from_origin(TimeDelta::MIN),
        }
    }

    /// `DeletionTimeRange::Invalid()`.
    pub fn invalid() -> Self {
        Self::invalid_range()
    }

    /// `DeletionTimeRange::AllTime()`.
    pub fn all_time() -> Self {
        Self {
            begin: Time::default(),
            end: Time::MAX,
        }
    }

    /// `DeletionTimeRange(base::Time, base::Time)`.
    ///
    /// The C++ DCHECKs that the range is valid. That is a debug assertion here.
    pub fn new(begin: Time, end: Time) -> Self {
        let range = Self { begin, end };
        debug_assert!(range.is_valid());
        range
    }

    /// `begin()`.
    pub fn begin(&self) -> Time {
        debug_assert!(self.is_valid());
        self.begin
    }

    /// `end()`.
    pub fn end(&self) -> Time {
        debug_assert!(self.is_valid());
        self.end
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        self.end.is_null() || self.begin <= self.end
    }

    /// `IsAllTime()`.
    pub fn is_all_time(&self) -> bool {
        self.begin.is_null() && (self.end.is_null() || self.end == Time::MAX)
    }
}

/// `history::DeletionInfo::Reason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeletionReason {
    DeleteAllForeignVisits,
    #[default]
    Other,
}

/// `history::DeletionInfo`.
#[derive(Debug)]
pub struct DeletionInfo {
    time_range: DeletionTimeRange,
    is_from_expiration: bool,
    deletion_reason: DeletionReason,
    deleted_rows: URLRows,
    deleted_visit_ids: BTreeSet<VisitId>,
    favicon_urls: BTreeSet<GURL>,
    restrict_urls: Option<BTreeSet<GURL>>,
    deleted_urls_origin_map: OriginCountAndLastVisitMap,
}

/// `history::URLRows`.
pub type URLRows = Vec<URLRow>;

impl DeletionInfo {
    /// `DeletionInfo::ForAllHistory()`.
    pub fn for_all_history() -> Self {
        Self::new(
            DeletionTimeRange::all_time(),
            false,
            Vec::new(),
            BTreeSet::new(),
            None,
        )
    }

    /// `DeletionInfo::ForUrls()`.
    pub fn for_urls(deleted_rows: URLRows, favicon_urls: BTreeSet<GURL>) -> Self {
        Self::new(
            DeletionTimeRange::invalid(),
            false,
            deleted_rows,
            favicon_urls,
            None,
        )
    }

    /// `DeletionInfo(const DeletionTimeRange&, bool, URLRows, std::set<GURL>,
    /// std::optional<std::set<GURL>>)`. The reason is `Reason::kOther`.
    pub fn new(
        time_range: DeletionTimeRange,
        is_from_expiration: bool,
        deleted_rows: URLRows,
        favicon_urls: BTreeSet<GURL>,
        restrict_urls: Option<BTreeSet<GURL>>,
    ) -> Self {
        Self::new_with_reason(
            time_range,
            is_from_expiration,
            DeletionReason::Other,
            deleted_rows,
            BTreeSet::new(),
            favicon_urls,
            restrict_urls,
        )
    }

    /// `DeletionInfo(const DeletionTimeRange&, bool, Reason, URLRows,
    /// std::set<VisitID>, std::set<GURL>, std::optional<std::set<GURL>>)`.
    ///
    /// The C++ DCHECKs are debug assertions here.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_reason(
        time_range: DeletionTimeRange,
        is_from_expiration: bool,
        deletion_reason: DeletionReason,
        deleted_rows: URLRows,
        deleted_visit_ids: BTreeSet<VisitId>,
        favicon_urls: BTreeSet<GURL>,
        restrict_urls: Option<BTreeSet<GURL>>,
    ) -> Self {
        debug_assert!(!time_range.is_all_time() || restrict_urls.is_none());
        debug_assert!(time_range.is_valid() || restrict_urls.is_none());
        debug_assert!(restrict_urls.as_ref().is_none_or(|urls| !urls.is_empty()));
        Self {
            time_range,
            is_from_expiration,
            deletion_reason,
            deleted_rows,
            deleted_visit_ids,
            favicon_urls,
            restrict_urls,
            deleted_urls_origin_map: BTreeMap::new(),
        }
    }

    /// `IsAllHistory()`.
    pub fn is_all_history(&self) -> bool {
        self.time_range.is_all_time()
    }

    /// `time_range()`.
    pub fn time_range(&self) -> &DeletionTimeRange {
        &self.time_range
    }

    /// `restrict_urls()`.
    pub fn restrict_urls(&self) -> &Option<BTreeSet<GURL>> {
        &self.restrict_urls
    }

    /// `is_from_expiration()`.
    pub fn is_from_expiration(&self) -> bool {
        self.is_from_expiration
    }

    /// `deletion_reason()`.
    pub fn deletion_reason(&self) -> DeletionReason {
        self.deletion_reason
    }

    /// `deleted_rows()`.
    pub fn deleted_rows(&self) -> &URLRows {
        &self.deleted_rows
    }

    /// `deleted_visit_ids()`.
    pub fn deleted_visit_ids(&self) -> &BTreeSet<VisitId> {
        &self.deleted_visit_ids
    }

    /// `favicon_urls()`.
    pub fn favicon_urls(&self) -> &BTreeSet<GURL> {
        &self.favicon_urls
    }

    /// `deleted_urls_origin_map()`. The C++ DCHECKs that the map is filled
    /// when there are deleted rows, which is a debug assertion here.
    pub fn deleted_urls_origin_map(&self) -> &OriginCountAndLastVisitMap {
        debug_assert!(self.deleted_rows.is_empty() || !self.deleted_urls_origin_map.is_empty());
        &self.deleted_urls_origin_map
    }

    /// `set_deleted_urls_origin_map()`. The map can be set once.
    pub fn set_deleted_urls_origin_map(&mut self, origin_map: OriginCountAndLastVisitMap) {
        debug_assert!(self.deleted_urls_origin_map.is_empty());
        self.deleted_urls_origin_map = origin_map;
    }
}

/// `history::DeletedVisitedLink`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeletedVisitedLink {
    pub link_url: GURL,
    pub visited_link_row: VisitedLinkRow,
}

/// `history::DeletedVisit`.
#[derive(Clone, Debug, PartialEq)]
pub struct DeletedVisit {
    pub visit_row: VisitRow,
    pub deleted_visited_link: Option<DeletedVisitedLink>,
}

impl DeletedVisit {
    /// `explicit DeletedVisit(VisitRow)`.
    pub fn new(visit: VisitRow) -> Self {
        Self {
            visit_row: visit,
            deleted_visited_link: None,
        }
    }

    /// `DeletedVisit(VisitRow, DeletedVisitedLink)`.
    pub fn with_deleted_visited_link(
        visit: VisitRow,
        deleted_visited_link: DeletedVisitedLink,
    ) -> Self {
        Self {
            visit_row: visit,
            deleted_visited_link: Some(deleted_visited_link),
        }
    }
}

/// `history::DomainVisit`.
#[derive(Clone, Debug, PartialEq)]
pub struct DomainVisit {
    domain: String,
    visit_time: Time,
}

impl DomainVisit {
    /// `DomainVisit(const std::string&, base::Time)`.
    pub fn new(domain: &str, visit_time: Time) -> Self {
        Self {
            domain: domain.to_owned(),
            visit_time,
        }
    }

    /// `domain()`.
    pub fn domain(&self) -> &str {
        &self.domain
    }

    /// `visit_time()`.
    pub fn visit_time(&self) -> Time {
        self.visit_time
    }
}

/// `history::VisitContextAnnotations`.
#[derive(Clone, Debug, PartialEq)]
pub struct VisitContextAnnotations {
    pub on_visit: OnVisitFields,
    pub omnibox_url_copied: bool,
    pub is_existing_part_of_tab_group: bool,
    pub is_placed_in_tab_group: bool,
    pub is_existing_bookmark: bool,
    pub is_new_bookmark: bool,
    pub is_ntp_custom_link: bool,
    pub duration_since_last_visit: TimeDelta,
    pub page_end_reason: i32,
    pub total_foreground_duration: TimeDelta,
}

impl Default for VisitContextAnnotations {
    fn default() -> Self {
        Self {
            on_visit: OnVisitFields::default(),
            omnibox_url_copied: false,
            is_existing_part_of_tab_group: false,
            is_placed_in_tab_group: false,
            is_existing_bookmark: false,
            is_new_bookmark: false,
            is_ntp_custom_link: false,
            duration_since_last_visit: TimeDelta::from_secs(-1),
            page_end_reason: 0,
            total_foreground_duration: TimeDelta::from_secs(-1),
        }
    }
}

/// `VisitContextAnnotations::BrowserType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrowserType {
    #[default]
    Unknown = 0,
    Tabbed = 1,
    Popup = 2,
    CustomTab = 3,
    AuthTab = 4,
}

/// `VisitContextAnnotations::OnVisitFields`.
#[derive(Clone, Debug, PartialEq)]
pub struct OnVisitFields {
    pub browser_type: BrowserType,
    pub window_id: SessionID,
    pub tab_id: SessionID,
    pub task_id: i64,
    pub root_task_id: i64,
    pub parent_task_id: i64,
    pub response_code: i32,
}

impl Default for OnVisitFields {
    fn default() -> Self {
        Self {
            browser_type: BrowserType::Unknown,
            window_id: SessionID::invalid_value(),
            tab_id: SessionID::invalid_value(),
            task_id: -1,
            root_task_id: -1,
            parent_task_id: -1,
            response_code: 0,
        }
    }
}

/// `history::AnnotatedVisit`.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotatedVisit {
    pub url_row: URLRow,
    pub visit_row: VisitRow,
    pub context_annotations: VisitContextAnnotations,
    pub content_annotations: VisitContentAnnotations,
    pub referring_visit_of_redirect_chain_start: VisitId,
    pub opener_visit_of_redirect_chain_start: VisitId,
    pub source: VisitSource,
}

impl Default for AnnotatedVisit {
    /// `AnnotatedVisit()`. `source` is `VisitSource::Synced`, the zero value.
    fn default() -> Self {
        Self {
            url_row: URLRow::default(),
            visit_row: VisitRow::default(),
            context_annotations: VisitContextAnnotations::default(),
            content_annotations: VisitContentAnnotations::default(),
            referring_visit_of_redirect_chain_start: 0,
            opener_visit_of_redirect_chain_start: 0,
            source: VisitSource::Synced,
        }
    }
}

impl AnnotatedVisit {
    /// `AnnotatedVisit(URLRow, VisitRow, VisitContextAnnotations,
    /// VisitContentAnnotations, VisitID, VisitID, VisitSource)`.
    pub fn new(
        url_row: URLRow,
        visit_row: VisitRow,
        context_annotations: VisitContextAnnotations,
        content_annotations: VisitContentAnnotations,
        referring_visit_of_redirect_chain_start: VisitId,
        opener_visit_of_redirect_chain_start: VisitId,
        source: VisitSource,
    ) -> Self {
        Self {
            url_row,
            visit_row,
            context_annotations,
            content_annotations,
            referring_visit_of_redirect_chain_start,
            opener_visit_of_redirect_chain_start,
            source,
        }
    }
}

/// `history::DuplicateClusterVisit`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DuplicateClusterVisit {
    pub visit_id: VisitId,
    pub url: GURL,
    pub visit_time: Time,
}

/// `history::ClusterVisit`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClusterVisit {
    pub annotated_visit: AnnotatedVisit,
    pub score: f32,
    pub interaction_state: InteractionState,
    pub matches_search_query: bool,
    pub duplicate_visits: Vec<DuplicateClusterVisit>,
    pub engagement_score: f32,
    pub url_for_deduping: GURL,
    pub normalized_url: GURL,
    pub url_for_display: Vec<u16>,
    pub title_match_positions: Vec<MatchPosition>,
    pub url_for_display_match_positions: Vec<MatchPosition>,
    pub image_url: GURL,
}

/// `ClusterVisit::InteractionState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InteractionState {
    #[default]
    Default = 0,
    Hidden = 1,
    Done = 2,
}

impl ClusterVisit {
    /// `ClusterVisit::InteractionStateToInt()`.
    pub fn interaction_state_to_int(state: InteractionState) -> i32 {
        state as i32
    }
}

/// `history::ClusterKeywordData`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClusterKeywordData {
    pub keyword_type: ClusterKeywordType,
    pub score: f32,
}

/// `ClusterKeywordData::ClusterKeywordType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClusterKeywordType {
    #[default]
    Unknown = 0,
    EntityCategory = 1,
    EntityAlias = 2,
    Entity = 3,
    SearchTerms = 4,
}

/// Tolerance for comparing two `ClusterKeywordData` scores, `kScoreEpsilon`.
const SCORE_EPSILON: f32 = 1e-8;

impl ClusterKeywordData {
    /// `ClusterKeywordData(ClusterKeywordType, float)`.
    pub fn new(keyword_type: ClusterKeywordType, score: f32) -> Self {
        Self {
            keyword_type,
            score,
        }
    }

    /// `ClusterKeywordData::ToString()`.
    pub fn to_string_form(&self) -> String {
        format!(
            "ClusterKeywordData{{{}, {:.6}}}",
            self.keyword_type as i32, self.score
        )
    }

    /// `MaybeUpdateKeywordType()`: keeps the greater of the two types.
    pub fn maybe_update_keyword_type(&mut self, other_type: ClusterKeywordType) {
        if self.keyword_type < other_type {
            self.keyword_type = other_type;
        }
    }
}

impl PartialEq for ClusterKeywordData {
    /// `operator==`: the same type, and scores within `SCORE_EPSILON`.
    fn eq(&self, data: &Self) -> bool {
        self.keyword_type == data.keyword_type && (self.score - data.score).abs() < SCORE_EPSILON
    }
}

impl std::fmt::Display for ClusterKeywordData {
    /// `operator<<`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_string_form())
    }
}

/// `history::Cluster`.
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    pub cluster_id: ClusterId,
    pub visits: Vec<ClusterVisit>,
    pub keyword_to_data_map: BTreeMap<Vec<u16>, ClusterKeywordData>,
    pub should_show_on_prominent_ui_surfaces: bool,
    pub label: Option<Vec<u16>>,
    pub raw_label: Option<Vec<u16>>,
    pub label_source: LabelSource,
    pub label_match_positions: Vec<MatchPosition>,
    pub related_searches: Vec<String>,
    pub search_match_score: f32,
    pub from_persistence: bool,
    pub triggerability_calculated: bool,
    pub originator_cache_guid: String,
    pub originator_cluster_id: ClusterId,
}

/// `Cluster::LabelSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelSource {
    #[default]
    Unknown,
    Search,
    ContentDerivedEntity,
    Hostname,
    UngroupedVisits,
}

impl Default for Cluster {
    /// `Cluster()`.
    fn default() -> Self {
        Self {
            cluster_id: ClusterId::default(),
            visits: Vec::new(),
            keyword_to_data_map: BTreeMap::new(),
            should_show_on_prominent_ui_surfaces: true,
            label: None,
            raw_label: None,
            label_source: LabelSource::Unknown,
            label_match_positions: Vec::new(),
            related_searches: Vec::new(),
            search_match_score: 0.0,
            from_persistence: false,
            triggerability_calculated: false,
            originator_cache_guid: String::new(),
            originator_cluster_id: ClusterId::default(),
        }
    }
}

impl Cluster {
    /// `Cluster(ClusterId, const std::vector<ClusterVisit>&, ...)`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cluster_id: ClusterId,
        visits: &[ClusterVisit],
        keyword_to_data_map: BTreeMap<Vec<u16>, ClusterKeywordData>,
        should_show_on_prominent_ui_surfaces: bool,
        label: Option<Vec<u16>>,
        raw_label: Option<Vec<u16>>,
        label_match_positions: Vec<MatchPosition>,
        related_searches: Vec<String>,
        search_match_score: f32,
    ) -> Self {
        Self {
            cluster_id,
            visits: visits.to_vec(),
            keyword_to_data_map,
            should_show_on_prominent_ui_surfaces,
            label,
            raw_label,
            label_match_positions,
            related_searches,
            search_match_score,
            ..Self::default()
        }
    }

    /// `GetMostRecentVisit()`: the first visit with the latest `visit_time`.
    /// It returns `None` for an empty list.
    pub fn get_most_recent_visit(&self) -> Option<&ClusterVisit> {
        let mut best: Option<&ClusterVisit> = None;
        for visit in &self.visits {
            let is_later = match best {
                None => true,
                Some(current) => {
                    visit.annotated_visit.visit_row.visit_time
                        > current.annotated_visit.visit_row.visit_time
                }
            };
            if is_later {
                best = Some(visit);
            }
        }
        best
    }

    /// `GetKeywords()`: the keywords, in sorted order.
    pub fn get_keywords(&self) -> Vec<Vec<u16>> {
        self.keyword_to_data_map.keys().cloned().collect()
    }
}

/// `history::VisitedURLInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VisitedURLInfo {
    pub url_row: URLRow,
    pub visit_row: VisitRow,
    pub response_code_category: VisitResponseCodeCategory,
    pub local_navigation_id: Option<i64>,
}

impl VisitedURLInfo {
    /// `VisitedURLInfo(URLRow, VisitRow, VisitResponseCodeCategory, optional)`.
    pub fn new(
        url_row: URLRow,
        visit_row: VisitRow,
        response_code_category: VisitResponseCodeCategory,
        local_navigation_id: Option<i64>,
    ) -> Self {
        Self {
            url_row,
            visit_row,
            response_code_category,
            local_navigation_id,
        }
    }
}

/// `history::HistoryAddPageArgs`.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryAddPageArgs {
    pub url: GURL,
    pub time: Time,
    pub context_id: ContextID,
    pub nav_entry_id: i32,
    pub local_navigation_id: Option<i64>,
    pub referrer: GURL,
    pub redirects: RedirectList,
    pub transition: PageTransition,
    pub hidden: bool,
    pub visit_source: VisitSource,
    pub response_code_category: VisitResponseCodeCategory,
    pub did_replace_entry: bool,
    pub consider_for_ntp_most_visited: bool,
    pub visit_context_ephemerality: VisitContextEphemerality,
    pub title: Option<Vec<u16>>,
    pub top_level_url: Option<GURL>,
    pub frame_url: Option<GURL>,
    pub opener: Option<Opener>,
    pub bookmark_id: Option<i64>,
    pub app_id: Option<String>,
    pub context_annotations: Option<OnVisitFields>,
    pub actor_task_id: Option<i32>,
}

impl Default for HistoryAddPageArgs {
    /// `HistoryAddPageArgs()`.
    fn default() -> Self {
        Self {
            url: GURL::default(),
            time: Time::default(),
            context_id: 0,
            nav_entry_id: 0,
            local_navigation_id: None,
            referrer: GURL::default(),
            redirects: RedirectList::new(),
            transition: PageTransition::LINK,
            hidden: false,
            visit_source: VisitSource::Browsed,
            response_code_category: VisitResponseCodeCategory::Not404,
            did_replace_entry: false,
            consider_for_ntp_most_visited: true,
            visit_context_ephemerality: VisitContextEphemerality::NotEphemeral,
            title: None,
            top_level_url: None,
            frame_url: None,
            opener: None,
            bookmark_id: None,
            app_id: None,
            context_annotations: None,
            actor_task_id: None,
        }
    }
}

impl HistoryAddPageArgs {
    /// `HistoryAddPageArgs(const GURL&, base::Time, ContextID, int, ...)`, with
    /// all the arguments of the C++ constructor.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        url: GURL,
        time: Time,
        context_id: ContextID,
        nav_entry_id: i32,
        local_navigation_id: Option<i64>,
        referrer: GURL,
        redirects: RedirectList,
        transition: PageTransition,
        hidden: bool,
        source: VisitSource,
        response_code_category: VisitResponseCodeCategory,
        did_replace_entry: bool,
        consider_for_ntp_most_visited: bool,
        visit_context_ephemerality: VisitContextEphemerality,
        title: Option<Vec<u16>>,
        top_level_url: Option<GURL>,
        frame_url: Option<GURL>,
        opener: Option<Opener>,
        bookmark_id: Option<i64>,
        app_id: Option<String>,
        context_annotations: Option<OnVisitFields>,
        actor_task_id: Option<i32>,
    ) -> Self {
        Self {
            url,
            time,
            context_id,
            nav_entry_id,
            local_navigation_id,
            referrer,
            redirects,
            transition,
            hidden,
            visit_source: source,
            response_code_category,
            did_replace_entry,
            consider_for_ntp_most_visited,
            visit_context_ephemerality,
            title,
            top_level_url,
            frame_url,
            opener,
            bookmark_id,
            app_id,
            context_annotations,
            actor_task_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL1: &str = "http://www.google.com/";
    const URL2: &str = "http://news.google.com/";

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    /// Checks that every result is listed in the index for its URL.
    fn check_history_result_consistency(result: &QueryResults) {
        for i in 0..result.size() {
            let found = result
                .matches_for_url(result[i].url())
                .is_some_and(|matches| matches.contains(&i));
            assert!(found, "The URL had no index referring to it.");
        }
    }

    /// Adds kURL1 twice and kURL2 once.
    fn add_simple_data(results: &mut QueryResults) {
        let now = Time::UNIX_EPOCH;
        let test_vector = vec![
            URLResult::new(url(URL1), now),
            URLResult::new(url(URL1), now),
            URLResult::new(url(URL2), now),
        ];
        results.set_url_results(test_vector);
        check_history_result_consistency(results);
    }

    #[test]
    fn delete_range() {
        let url1 = url(URL1);
        let url2 = url(URL2);
        let mut results = QueryResults::default();
        add_simple_data(&mut results);

        // Make sure the first URL is in there twice. The indices can be in
        // either order.
        let matches = results.matches_for_url(&url1).unwrap_or(&[]).to_vec();
        assert_eq!(matches.len(), 2);
        assert!((matches[0] == 0 && matches[1] == 1) || (matches[0] == 1 && matches[1] == 0));

        // Check the second one.
        let matches = results.matches_for_url(&url2).unwrap_or(&[]).to_vec();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0], 2);

        // Delete the first instance of the first URL.
        results.delete_range(0, 0);
        check_history_result_consistency(&results);

        // Check the two URLs.
        let matches = results.matches_for_url(&url1).unwrap_or(&[]).to_vec();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0], 0);
        let matches = results.matches_for_url(&url2).unwrap_or(&[]).to_vec();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0], 1);

        // Now delete everything and make sure it's deleted.
        results.delete_range(0, 1);
        assert_eq!(results.size(), 0);
        assert!(results.matches_for_url(&url1).is_none());
        assert!(results.matches_for_url(&url2).is_none());
    }

    /// A zone whose local days are all 25 hours long, from the origin.
    struct TwentyFiveHourDays;

    impl LocalTimeZone for TwentyFiveHourDays {
        fn local_midnight(&self, time: Time) -> Time {
            let day = TimeDelta::from_hours(25).in_micros();
            let since_origin = time.since_origin().in_micros();
            Time::from_origin(TimeDelta::from_micros(since_origin.div_euclid(day) * day))
        }
    }

    #[test]
    fn set_time_range_for_one_day_on_a_25_hour_day() {
        // 25h30m from the origin is 30 minutes into the second day. Adding one
        // day to the midnight would give 49h30m, which is still on that day.
        let time = Time::from_origin(TimeDelta::from_micros(
            TimeDelta::from_hours(25).in_micros() + 1_800_000_000,
        ));
        let mut args = ExpireHistoryArgs::default();
        args.set_time_range_for_one_day(time, &TwentyFiveHourDays);
        assert_eq!(
            args.begin_time,
            Time::from_origin(TimeDelta::from_hours(25))
        );
        assert_eq!(args.end_time, Time::from_origin(TimeDelta::from_hours(50)));
    }

    #[test]
    fn result_delete_url() {
        let url1 = url(URL1);
        let url2 = url(URL2);
        let mut results = QueryResults::default();
        add_simple_data(&mut results);

        // Delete the first URL.
        results.delete_url(&url1);
        check_history_result_consistency(&results);
        assert_eq!(results.size(), 1);

        // The first one should be gone, and the second one should be at [0].
        assert!(results.matches_for_url(&url1).is_none());
        let matches = results.matches_for_url(&url2).unwrap_or(&[]).to_vec();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0], 0);

        // Delete the second URL, there should be nothing left.
        results.delete_url(&url2);
        assert_eq!(results.size(), 0);
        assert!(results.matches_for_url(&url2).is_none());
    }

    #[test]
    fn deletion_time_range() {
        let invalid = DeletionTimeRange::invalid();
        assert!(!invalid.is_valid());
        assert!(!invalid.is_all_time());

        let now = Time::UNIX_EPOCH + TimeDelta::from_days(20_000);
        let some_hours = DeletionTimeRange::new(now - TimeDelta::from_hours(1), now);
        assert!(some_hours.is_valid());
        assert!(!some_hours.is_all_time());

        let all_time = DeletionTimeRange::all_time();
        assert!(all_time.is_valid());
        assert!(all_time.is_all_time());

        let another_all_time = DeletionTimeRange::new(Time::default(), Time::default());
        assert!(another_all_time.is_valid());
        assert!(another_all_time.is_all_time());
    }
}
