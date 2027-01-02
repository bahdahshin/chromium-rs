// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/visited_url_ranking/public/url_visit.h` and `.cc`.
//!
//! The nested C++ types get top-level names: `URLVisit::Source` is
//! [`URLVisitSource`], `URLVisitAggregate::Tab` is [`URLVisitAggregateTab`],
//! `URLVisitAggregate::TabData` is [`URLVisitAggregateTabData`],
//! `URLVisitAggregate::HistoryData` is [`URLVisitAggregateHistoryData`], and
//! `URLVisitAggregate::URLType` is [`URLType`].

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::time::{Time, TimeDelta};
use components_history_s2::history_types::AnnotatedVisit;
use components_segmentation_platform_s1::public::trigger::TrainingRequestId;
use components_sync_device_info_s1::device_info::FormFactor;
use url_s2::gurl::GURL;

use crate::decoration::Decoration;
use crate::tab_metadata::TabMetadata;

/// `visited_url_ranking::Fetcher`: the sources of URL visit data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fetcher {
    TabModel = 0,
    Session = 1,
    History = 2,
}

/// `URLVisit::Source`: whether visit data came from this device or a remote
/// one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum URLVisitSource {
    #[default]
    NotApplicable = 0,
    Local = 1,
    Foreign = 2,
}

/// `URLVisit`: URL visit associated data.
#[derive(Clone, Debug, PartialEq)]
pub struct URLVisit {
    /// The page URL associated with the data.
    pub url: GURL,
    /// The page title of the URL.
    pub title: Vec<u16>,
    /// Timestamp for when the URL was last modified (e.g.: When a page reloads
    /// or there is a favicon change).
    pub last_modified: Time,
    /// The device form factor in which the visit took place.
    pub device_type: FormFactor,
    /// The source from which the visit originated (i.e. local or remote).
    pub source: URLVisitSource,
    /// The visit's user visible client name, if applicable. Only set for remote
    /// sources.
    pub client_name: Option<String>,
}

impl URLVisit {
    /// `URLVisit(url, title, last_modified, device_type, source, client_name)`.
    pub fn new(
        url: GURL,
        title: Vec<u16>,
        last_modified: Time,
        device_type: FormFactor,
        source: URLVisitSource,
        client_name: Option<String>,
    ) -> Self {
        Self {
            url,
            title,
            last_modified,
            device_type,
            source,
            client_name,
        }
    }
}

/// `URLVisitAggregate::URLType`. Values are never renumbered or reused.
///
/// `kCCTVisit` is only set for Android in the C++ `kAllResultTypes`, but
/// [`URLVisitAggregate::get_url_types`] sets it whenever the history data has
/// an app ID, as the C++ does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum URLType {
    Unknown = 0,
    /// The visit has an active local tab.
    ActiveLocalTab = 1,
    /// The visit has an active remote tab, based on the latest sync.
    ActiveRemoteTab = 2,
    /// The visit is recorded in history, is not from remote client.
    LocalVisit = 3,
    /// The visit is recorded in history, is from a remote client.
    RemoteVisit = 4,
    /// The visit is local and registered with app ID from an Android CCT
    /// (Android only).
    CCTVisit = 5,
}

/// `URLVisitAggregate::URLTypeSet`: `base::EnumSet<URLType>`.
pub type URLTypeSet = BTreeSet<URLType>;

/// `URLVisitAggregate::kAllResultTypes` on Linux and ChromeOS. On Android the
/// set also has [`URLType::CCTVisit`].
pub fn all_result_types() -> URLTypeSet {
    [
        URLType::ActiveLocalTab,
        URLType::ActiveRemoteTab,
        URLType::LocalVisit,
        URLType::RemoteVisit,
    ]
    .into_iter()
    .collect()
}

/// `URLVisitAggregate::Tab`: tab data associated with a given URL visit.
#[derive(Clone, Debug, PartialEq)]
pub struct URLVisitAggregateTab {
    /// A unique tab identifier.
    pub id: i32,
    /// Associated URL visit data.
    pub visit: URLVisit,
    /// The tab's unique session tag, if applicable.
    pub session_tag: Option<String>,
    /// The tab's user visible session name, if applicable.
    pub session_name: Option<String>,
    /// Metadata about the tab.
    pub tab_metadata: TabMetadata,
}

impl URLVisitAggregateTab {
    /// `Tab(id, visit, session_tag, session_name)`.
    pub fn new(
        id: i32,
        visit: URLVisit,
        session_tag: Option<String>,
        session_name: Option<String>,
    ) -> Self {
        Self {
            id,
            visit,
            session_tag,
            session_name,
            tab_metadata: TabMetadata::default(),
        }
    }
}

/// `URLVisitAggregate::TabData`: aggregate tab data for a URL visit in a time
/// period.
#[derive(Clone, Debug, PartialEq)]
pub struct URLVisitAggregateTabData {
    /// The last active tab associated with a given URL visit.
    pub last_active_tab: URLVisitAggregateTab,
    /// Timestamp for when a tab associated with the given URL visit was last
    /// activated.
    pub last_active: Time,
    /// Whether there is a tab for the given URL visit that is pinned.
    pub pinned: bool,
    /// Whether there is a tab for the given URL visit that is part of a group.
    pub in_group: bool,
    /// The number of opened tabs for the given URL visit aggregate in a time
    /// period.
    pub tab_count: usize,
    /// The number of times this tab was switched to in the recent browsing
    /// session. Recency can be defined as current foreground session or last 10
    /// mins.
    pub recent_fg_count: u32,
}

impl URLVisitAggregateTabData {
    /// `TabData(last_active_tab)`.
    pub fn new(last_active_tab: URLVisitAggregateTab) -> Self {
        Self {
            last_active_tab,
            last_active: Time::default(),
            pinned: false,
            in_group: false,
            tab_count: 1,
            recent_fg_count: 0,
        }
    }
}

/// `URLVisitAggregate::HistoryData`: history data for a URL visit in a time
/// period. It is not `Clone`, as in the C++.
#[derive(Debug, PartialEq)]
pub struct URLVisitAggregateHistoryData {
    /// The last annotated visit associated with the given URL visit in a given
    /// time period.
    pub last_visited: AnnotatedVisit,
    /// Associated URL visit data.
    pub visit: URLVisit,
    /// The last `app_id` value if any for any of the visits associated with
    /// the URL visit aggregate.
    pub last_app_id: Option<String>,
    /// Whether any of the annotated visits for the given URL visit aggregate are
    /// part of a cluster.
    pub in_cluster: bool,
    /// The total duration in the foreground for all visits associated with the
    /// aggregate in a time period.
    pub total_foreground_duration: TimeDelta,
    /// The number of history visits associated with the URL visit aggregate in a
    /// time period.
    pub visit_count: usize,
    /// The number of history visits that took place on the same time group as
    /// the current visit. See `url_visit_util.h|cc` for details on the
    /// definition of a time group.
    pub same_time_group_visit_count: usize,
    /// The number of history visits that took place on the same day group as the
    /// current visit. See `url_visit_util.h|cc` for details on the definition of
    /// a day group.
    pub same_day_group_visit_count: usize,
}

impl URLVisitAggregateHistoryData {
    /// `HistoryData(annotated_visit, client_name, device_type)`.
    pub fn new(
        annotated_visit: AnnotatedVisit,
        client_name: Option<String>,
        device_type: FormFactor,
    ) -> Self {
        let visit = URLVisit::new(
            annotated_visit.url_row.url().clone(),
            annotated_visit.url_row.title().to_vec(),
            annotated_visit.visit_row.visit_time,
            device_type,
            if annotated_visit.visit_row.originator_cache_guid.is_empty() {
                URLVisitSource::Local
            } else {
                URLVisitSource::Foreign
            },
            client_name,
        );
        let mut data = Self {
            visit,
            last_app_id: None,
            in_cluster: false,
            total_foreground_duration: TimeDelta::from_secs(0),
            visit_count: 1,
            same_time_group_visit_count: 0,
            same_day_group_visit_count: 0,
            last_visited: annotated_visit,
        };
        let foreground = data
            .last_visited
            .context_annotations
            .total_foreground_duration;
        if foreground.in_millis() > 0 {
            data.total_foreground_duration = foreground;
        }
        if let Some(app_id) = &data.last_visited.visit_row.app_id {
            data.last_app_id = Some(app_id.clone());
        }
        data
    }
}

/// The data that one fetcher gave for a URL visit aggregate:
/// `URLVisitAggregate::URLVisitVariant`.
#[derive(Debug, PartialEq)]
pub enum URLVisitVariant {
    TabData(Box<URLVisitAggregateTabData>),
    HistoryData(Box<URLVisitAggregateHistoryData>),
}

/// `URLVisitAggregate`: a wrapper data type that encompasses URL visit related
/// data from various sources.
#[derive(Debug)]
pub struct URLVisitAggregate {
    /// A unique identifier that maps to a collection of associated URL visits.
    /// Computed via a merging and deduplication strategy and used to record
    /// events associated with the URL visit aggregate.
    pub url_key: String,
    /// An ID used to collect metrics associated with the aggregate visit for
    /// model training purposes. See `VisitedURLRankingService::RecordAction` for
    /// more details.
    pub request_id: TrainingRequestId,
    /// A map of aggregate tab related characteristics associated with the visit
    /// as provided by a given source.
    pub fetcher_data_map: BTreeMap<Fetcher, URLVisitVariant>,
    /// Whether the visit is bookmarked or not.
    pub bookmarked: bool,
    /// The number of times the visits associated with the aggregate where on the
    /// foreground.
    pub num_times_active: usize,
    /// A map of additional metrics signals intended only for ML use.
    pub metrics_signals: BTreeMap<String, f32>,
    /// A score associated with the aggregate, if any.
    pub score: Option<f32>,
    /// The matching decorations for a URL visit aggregate. One of these will be
    /// selected to display on various UI surfaces.
    pub decorations: Vec<Decoration>,
}

impl URLVisitAggregate {
    /// `URLVisitAggregate(key)`. The C++ checks that the key is not empty.
    pub fn new(url_key: String) -> Self {
        debug_assert!(!url_key.is_empty());
        Self {
            url_key,
            request_id: TrainingRequestId::default(),
            fetcher_data_map: BTreeMap::new(),
            bookmarked: false,
            num_times_active: 0,
            metrics_signals: BTreeMap::new(),
            score: None,
            decorations: Vec::new(),
        }
    }

    /// `GetAssociatedTitles`: the titles of the data of every fetcher, each
    /// once, in order.
    pub fn get_associated_titles(&self) -> BTreeSet<&[u16]> {
        let mut titles = BTreeSet::new();
        for variant in self.fetcher_data_map.values() {
            match variant {
                URLVisitVariant::TabData(tab_data) => {
                    titles.insert(tab_data.last_active_tab.visit.title.as_slice());
                }
                URLVisitVariant::HistoryData(history_data) => {
                    titles.insert(history_data.last_visited.url_row.title());
                }
            }
        }
        titles
    }

    /// `GetAssociatedURLs`: the URL of the data of every fetcher, in the order
    /// of the fetchers. The C++ orders the pointers by address, which is not a
    /// property that the Rust has.
    pub fn get_associated_urls(&self) -> Vec<&GURL> {
        let mut urls = Vec::new();
        for variant in self.fetcher_data_map.values() {
            match variant {
                URLVisitVariant::TabData(tab_data) => {
                    urls.push(&tab_data.last_active_tab.visit.url)
                }
                URLVisitVariant::HistoryData(history_data) => {
                    urls.push(history_data.last_visited.url_row.url());
                }
            }
        }
        urls
    }

    /// `GetLastVisitTime`: the latest of the times of the fetchers. A tab
    /// fetcher gives the time that the tab was last active, and the history
    /// fetcher gives the visit time. When no fetcher has data, the Rust gives
    /// the null time. A fetcher whose data is of the other kind is skipped.
    pub fn get_last_visit_time(&self) -> Time {
        let mut last_visit_time: Option<Time> = None;
        for (fetcher, variant) in &self.fetcher_data_map {
            let candidate = match (fetcher, variant) {
                (Fetcher::TabModel | Fetcher::Session, URLVisitVariant::TabData(tab_data)) => {
                    tab_data.last_active
                }
                (Fetcher::History, URLVisitVariant::HistoryData(history_data)) => {
                    history_data.last_visited.visit_row.visit_time
                }
                _ => continue,
            };
            // The C++ compares optionals that always hold a value, so the
            // candidate is stored when there is no earlier time or when it is
            // later.
            if last_visit_time.is_none_or(|last| last < candidate) {
                last_visit_time = Some(candidate);
            }
        }
        last_visit_time.unwrap_or_default()
    }

    /// `GetURLTypes`: the types of every fetcher's data.
    pub fn get_url_types(&self) -> URLTypeSet {
        let mut types = URLTypeSet::new();
        for variant in self.fetcher_data_map.values() {
            match variant {
                URLVisitVariant::TabData(tab_data) => {
                    if tab_data.last_active_tab.session_name.is_some() {
                        types.insert(URLType::ActiveRemoteTab);
                    } else {
                        types.insert(URLType::ActiveLocalTab);
                    }
                }
                URLVisitVariant::HistoryData(history_data) => {
                    if history_data.last_app_id.is_some() {
                        types.insert(URLType::CCTVisit);
                    }
                    if history_data
                        .last_visited
                        .visit_row
                        .originator_cache_guid
                        .is_empty()
                    {
                        types.insert(URLType::LocalVisit);
                    } else {
                        types.insert(URLType::RemoteVisit);
                    }
                }
            }
        }
        types
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(seconds: i64) -> Time {
        Time::from_time_t(seconds)
    }

    fn url() -> GURL {
        url_parse_s1::gurl("https://example.com/")
    }

    fn visit(title: &str) -> URLVisit {
        URLVisit::new(
            url(),
            title.encode_utf16().collect(),
            time(100),
            FormFactor::Desktop,
            URLVisitSource::Local,
            None,
        )
    }

    fn tab_data(last_active: i64, session_name: Option<&str>) -> URLVisitAggregateTabData {
        let tab = URLVisitAggregateTab::new(1, visit("tab"), None, session_name.map(str::to_owned));
        let mut data = URLVisitAggregateTabData::new(tab);
        data.last_active = time(last_active);
        data
    }

    fn history_data(visit_time: i64, originator: &str) -> URLVisitAggregateHistoryData {
        let mut annotated = AnnotatedVisit::default();
        annotated.visit_row.visit_time = time(visit_time);
        annotated.visit_row.originator_cache_guid = originator.to_owned();
        URLVisitAggregateHistoryData::new(annotated, None, FormFactor::Phone)
    }

    #[test]
    fn url_visit_keeps_its_fields() {
        let visit = URLVisit::new(
            url(),
            vec![0x41],
            time(5),
            FormFactor::Tablet,
            URLVisitSource::Foreign,
            Some("client".to_owned()),
        );
        assert_eq!(vec![0x41], visit.title);
        assert_eq!(time(5), visit.last_modified);
        assert_eq!(FormFactor::Tablet, visit.device_type);
        assert_eq!(URLVisitSource::Foreign, visit.source);
        assert_eq!(Some("client".to_owned()), visit.client_name);
    }

    #[test]
    fn enum_values_match_cpp() {
        assert_eq!(Fetcher::TabModel as i32, 0);
        assert_eq!(Fetcher::Session as i32, 1);
        assert_eq!(Fetcher::History as i32, 2);
        assert_eq!(URLVisitSource::NotApplicable as i32, 0);
        assert_eq!(URLVisitSource::Local as i32, 1);
        assert_eq!(URLVisitSource::Foreign as i32, 2);
        assert_eq!(URLType::Unknown as i32, 0);
        assert_eq!(URLType::ActiveLocalTab as i32, 1);
        assert_eq!(URLType::ActiveRemoteTab as i32, 2);
        assert_eq!(URLType::LocalVisit as i32, 3);
        assert_eq!(URLType::RemoteVisit as i32, 4);
        assert_eq!(URLType::CCTVisit as i32, 5);
    }

    #[test]
    fn all_result_types_is_the_linux_set() {
        let types = all_result_types();
        assert_eq!(4, types.len());
        assert!(!types.contains(&URLType::CCTVisit));
    }

    #[test]
    fn tab_data_defaults() {
        let data =
            URLVisitAggregateTabData::new(URLVisitAggregateTab::new(7, visit("t"), None, None));
        assert_eq!(7, data.last_active_tab.id);
        assert_eq!(Time::default(), data.last_active);
        assert!(!data.pinned);
        assert!(!data.in_group);
        assert_eq!(1, data.tab_count);
        assert_eq!(0, data.recent_fg_count);
    }

    #[test]
    fn history_data_takes_source_and_durations_from_the_visit() {
        let mut annotated = AnnotatedVisit::default();
        annotated.visit_row.visit_time = time(40);
        annotated.visit_row.app_id = Some("app".to_owned());
        annotated.context_annotations.total_foreground_duration = TimeDelta::from_secs(3);
        let data = URLVisitAggregateHistoryData::new(
            annotated,
            Some("remote".to_owned()),
            FormFactor::Desktop,
        );
        assert_eq!(URLVisitSource::Local, data.visit.source);
        assert_eq!(time(40), data.visit.last_modified);
        assert_eq!(Some("remote".to_owned()), data.visit.client_name);
        assert_eq!(Some("app".to_owned()), data.last_app_id);
        assert_eq!(TimeDelta::from_secs(3), data.total_foreground_duration);
        assert_eq!(1, data.visit_count);
    }

    #[test]
    fn history_data_with_originator_is_foreign() {
        let data = history_data(10, "remote-guid");
        assert_eq!(URLVisitSource::Foreign, data.visit.source);
        assert_eq!(None, data.last_app_id);
        assert_eq!(TimeDelta::from_secs(0), data.total_foreground_duration);
    }

    #[test]
    fn last_visit_time_is_the_latest_fetcher_time() {
        let mut aggregate = URLVisitAggregate::new("key".to_owned());
        aggregate.fetcher_data_map.insert(
            Fetcher::TabModel,
            URLVisitVariant::TabData(Box::new(tab_data(50, None))),
        );
        aggregate.fetcher_data_map.insert(
            Fetcher::History,
            URLVisitVariant::HistoryData(Box::new(history_data(70, ""))),
        );
        assert_eq!(time(70), aggregate.get_last_visit_time());
    }

    #[test]
    fn last_visit_time_without_data_is_null() {
        let aggregate = URLVisitAggregate::new("key".to_owned());
        assert_eq!(Time::default(), aggregate.get_last_visit_time());
    }

    #[test]
    fn url_types_follow_fetcher_data() {
        let mut aggregate = URLVisitAggregate::new("key".to_owned());
        aggregate.fetcher_data_map.insert(
            Fetcher::TabModel,
            URLVisitVariant::TabData(Box::new(tab_data(1, Some("session")))),
        );
        aggregate.fetcher_data_map.insert(
            Fetcher::History,
            URLVisitVariant::HistoryData(Box::new(history_data(2, "guid"))),
        );
        let types = aggregate.get_url_types();
        assert_eq!(
            BTreeSet::from([URLType::ActiveRemoteTab, URLType::RemoteVisit]),
            types
        );
    }

    #[test]
    fn titles_and_urls_come_from_each_fetcher() {
        let mut aggregate = URLVisitAggregate::new("key".to_owned());
        aggregate.fetcher_data_map.insert(
            Fetcher::TabModel,
            URLVisitVariant::TabData(Box::new(tab_data(1, None))),
        );
        let titles = aggregate.get_associated_titles();
        assert_eq!(1, titles.len());
        assert_eq!(aggregate.get_associated_urls().len(), 1);
    }
}
