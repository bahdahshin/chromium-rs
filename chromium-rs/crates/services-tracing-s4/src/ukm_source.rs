// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/public/cpp/ukm_source.h` and `.cc`.
//!
//! `base::TimeTicks::Now()` is not a process-wide function in this port. The
//! caller gives the current time to the constructors instead. The Android
//! activity type state is kept per thread, where the C++ keeps one global.

use std::cell::Cell;

use chromium_base::time::TimeTicks;
use chromium_proto::third_party::metrics_proto::ukm::source::{
    AndroidActivityType, NavigationMetadata, SameOriginStatus, Source, SourceType,
    TruncationStatus, UrlInfo,
};
use services_metrics_s1::ukm_source_id::{
    get_source_id_type, SourceId, SourceIdType, Type, INVALID_SOURCE_ID,
};
use url_parse_s1::url_parse::{count_characters_before, ComponentType};
use url_parse_s1::GURL;

/// The longest URL that a source records, in bytes of its canonical spec.
const K_MAX_URL_LENGTH: usize = 2 * 1024;

thread_local! {
    /// `g_android_activity_type_state`. -1 is the unset state.
    static ANDROID_ACTIVITY_TYPE_STATE: Cell<i32> = const { Cell::new(-1) };
}

/// Where a URL was cut to fit in [`K_MAX_URL_LENGTH`] bytes.
fn get_truncation_status(url: &GURL) -> TruncationStatus {
    // Find out whether the URL was truncated within the query (keeping the
    // full path), within the path (keeping the URL without query), or within
    // the origin.
    let parsed = url.parsed_for_possibly_invalid_spec();
    let query_start = count_characters_before(parsed, ComponentType::Query, true);
    let path_start = count_characters_before(parsed, ComponentType::Path, true);
    let max = i64::try_from(K_MAX_URL_LENGTH).unwrap_or(i64::MAX);

    if url.has_query() && max >= i64::from(query_start) {
        TruncationStatus::TRUNCATED_AT_FULL_PATH
    } else if max > i64::from(path_start) {
        TruncationStatus::TRUNCATED_AT_URL_WITHOUT_QUERY
    } else {
        TruncationStatus::TRUNCATED_AT_ORIGIN
    }
}

/// `SetTruncatedURL`: fills in the URL of `url_info`, cut to the limit.
fn set_truncated_url(url: &GURL, url_info: &mut UrlInfo) {
    let spec = url.spec();
    if spec.len() <= K_MAX_URL_LENGTH {
        url_info.url = Some(spec_to_string(spec));
        url_info.truncation_status = Some(TruncationStatus::NOT_TRUNCATED);
        return;
    }

    // The spec is longer than the limit here, so the cut is in range.
    let cut = spec.get(..K_MAX_URL_LENGTH).unwrap_or(spec);
    url_info.url = Some(spec_to_string(cut));
    url_info.truncation_status = Some(get_truncation_status(url));
}

/// A canonical spec is ASCII, so the conversion is exact. Bytes that are not
/// UTF-8 would become U+FFFD, as a proto string must be UTF-8.
fn spec_to_string(spec: &[u8]) -> String {
    String::from_utf8_lossy(spec).into_owned()
}

/// `ToProtobufSourceType`.
fn to_protobuf_source_type(source_id_type: SourceIdType) -> SourceType {
    match source_id_type {
        Type::Default => SourceType::DEFAULT,
        Type::NavigationId => SourceType::NAVIGATION_ID,
        Type::AppId => SourceType::APP_ID,
        Type::HistoryId => SourceType::HISTORY_ID,
        Type::WebapkId => SourceType::WEBAPK_ID,
        Type::PaymentAppId => SourceType::PAYMENT_APP_ID,
        Type::DeprecatedDesktopWebAppId => SourceType::DESKTOP_WEB_APP_ID,
        Type::WorkerId => SourceType::WORKER_ID,
        Type::NoUrlId => SourceType::NO_URL_ID,
        Type::RedirectId => SourceType::REDIRECT_ID,
        Type::WebIdentityId => SourceType::WEB_IDENTITY_ID,
        Type::ChromeosWebsiteId => SourceType::CHROMEOS_WEBSITE_ID,
        Type::ExtensionId => SourceType::EXTENSION_ID,
        Type::NotificationId => SourceType::NOTIFICATION_ID,
        Type::CdmId => SourceType::CDM_ID,
        Type::IwaBundleId => SourceType::IWA_BUNDLE_ID,
    }
}

/// `ToProtobufActivityType`. The C++ hits `NOTREACHED` for a value that is not
/// listed. This port returns `None` for it, and the proto field is then not
/// set.
fn to_protobuf_activity_type(activity_type: i32) -> Option<AndroidActivityType> {
    match activity_type {
        0 => Some(AndroidActivityType::TABBED),
        1 => Some(AndroidActivityType::CUSTOM_TAB),
        2 => Some(AndroidActivityType::TRUSTED_WEB_ACTIVITY),
        3 => Some(AndroidActivityType::WEB_APP),
        4 => Some(AndroidActivityType::WEB_APK),
        5 => Some(AndroidActivityType::PRE_FIRST_TAB),
        6 => Some(AndroidActivityType::AUTH_TAB),
        7 => Some(AndroidActivityType::DEV_TOOLS),
        _ => None,
    }
}

/// `UkmSource::NavigationData::SourceSameOriginStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceSameOriginStatus {
    #[default]
    Unset,
    SameOrigin,
    CrossOrigin,
}

/// `UkmSource::NavigationData`: extra data about a source, mostly set for
/// navigation sources.
///
/// If you add a member, also update [`NavigationData::copy_with_sanitized_urls`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavigationData {
    /// The URLs of this source's navigation. There is always at least one for
    /// a navigation. For other sources it is exactly one, or none when the
    /// source was made with an empty URL.
    pub urls: Vec<GURL>,
    /// Set only for a source that is a blink Document. It is a copy of the
    /// `urls` of the navigation source that created the main frame.
    pub resolved_urls: Vec<GURL>,
    /// The previous source ID for this tab.
    pub previous_source_id: SourceId,
    /// The source ID of the previous same-document navigation, or invalid if
    /// the previous commit was not one.
    pub previous_same_document_source_id: SourceId,
    /// The source ID of the source which opened this tab. It is invalid for
    /// all but the first navigation in the tab.
    pub opener_source_id: SourceId,
    /// A unique identifier for the tab. Tab IDs increase over time within a
    /// session. Zero means unset.
    pub tab_id: i64,
    /// Whether this is a same-document navigation, such as a fragment
    /// navigation or a `pushState`.
    pub is_same_document_navigation: bool,
    /// Whether this navigation has the same origin as the previous document.
    pub same_origin_status: SourceSameOriginStatus,
    /// Whether the renderer started this navigation.
    pub is_renderer_initiated: bool,
    /// Whether the navigation committed an error page.
    pub is_error_page: bool,
    /// The start of the navigation, relative to the start of the session.
    pub navigation_time: Option<TimeTicks>,
}

impl NavigationData {
    /// `CopyWithSanitizedUrls`: a copy with `urls` replaced by
    /// `sanitized_urls`.
    pub fn copy_with_sanitized_urls(&self, sanitized_urls: Vec<GURL>) -> NavigationData {
        debug_assert!(!sanitized_urls.is_empty());
        debug_assert!(sanitized_urls.last().is_some_and(|url| !url.is_empty()));
        debug_assert!(sanitized_urls.first().is_some_and(|url| !url.is_empty()));

        NavigationData {
            urls: sanitized_urls,
            ..self.clone()
        }
    }
}

/// `ukm::UkmSource`: a source that UKM entries are recorded for.
#[derive(Clone, Debug, PartialEq)]
pub struct UkmSource {
    id: SourceId,
    type_: SourceIdType,
    navigation_data: NavigationData,
    // The type of the visible activity when the metric was collected. -1 is
    // unset.
    android_activity_type_state: i32,
    // When this object was created.
    creation_time: TimeTicks,
}

impl UkmSource {
    /// `UkmSource(SourceId, const GURL&)`. `now` is the creation time.
    pub fn new(id: SourceId, url: &GURL, now: TimeTicks) -> UkmSource {
        let mut navigation_data = NavigationData::default();
        if !url.is_empty() {
            navigation_data.urls = vec![url.clone()];
        }
        UkmSource {
            id,
            type_: get_source_id_type(id),
            navigation_data,
            android_activity_type_state: ANDROID_ACTIVITY_TYPE_STATE.with(Cell::get),
            creation_time: now,
        }
    }

    /// `UkmSource(SourceId, const NavigationData&)`. `now` is the creation
    /// time. The source must be a navigation source.
    pub fn from_navigation_data(
        id: SourceId,
        navigation_data: NavigationData,
        now: TimeTicks,
    ) -> UkmSource {
        let type_ = get_source_id_type(id);
        debug_assert!(type_ == Type::NavigationId);
        UkmSource {
            id,
            type_,
            navigation_data,
            android_activity_type_state: ANDROID_ACTIVITY_TYPE_STATE.with(Cell::get),
            creation_time: now,
        }
    }

    /// `UkmSource::id`.
    pub fn id(&self) -> SourceId {
        self.id
    }

    /// `UkmSource::url`: the last URL, or the empty URL.
    pub fn url(&self) -> &GURL {
        self.navigation_data
            .urls
            .last()
            .unwrap_or_else(|| GURL::empty_gurl())
    }

    /// `UkmSource::resolved_urls`.
    pub fn resolved_urls(&self) -> &[GURL] {
        &self.navigation_data.resolved_urls
    }

    /// `UkmSource::urls`.
    pub fn urls(&self) -> &[GURL] {
        &self.navigation_data.urls
    }

    /// `UkmSource::navigation_data`.
    pub fn navigation_data(&self) -> &NavigationData {
        &self.navigation_data
    }

    /// `UkmSource::creation_time`. It is for internal use only.
    pub fn creation_time(&self) -> TimeTicks {
        self.creation_time
    }

    /// `UkmSource::UpdateUrl`: replaces the URL of a source that has one.
    pub fn update_url(&mut self, new_url: &GURL) {
        debug_assert!(!new_url.is_empty());
        debug_assert_eq!(1, self.navigation_data.urls.len());
        if self.url() == new_url {
            return;
        }
        self.navigation_data.urls = vec![new_url.clone()];
    }

    /// `UkmSource::set_resolved_urls`.
    pub fn set_resolved_urls(&mut self, urls: &[GURL]) {
        self.navigation_data.resolved_urls = urls.to_vec();
    }

    /// `UkmSource::PopulateProto`: writes the members into `proto_source`,
    /// which must have no ID and no type yet.
    pub fn populate_proto(&self, proto_source: &mut Source) {
        debug_assert!(proto_source.id.is_none());
        debug_assert!(proto_source.r#type.is_none());

        proto_source.id = Some(self.id);
        proto_source.r#type = Some(to_protobuf_source_type(self.type_));
        for url in self.urls() {
            if !url.is_empty() {
                let mut url_info = UrlInfo::default();
                set_truncated_url(url, &mut url_info);
                proto_source.urls.push(url_info);
            }
        }

        // -1 is the unset state. Android activity type values start at 0.
        if self.android_activity_type_state != -1 {
            if let Some(activity_type) = to_protobuf_activity_type(self.android_activity_type_state)
            {
                proto_source.android_activity_type = Some(activity_type);
            }
        }

        let data = &self.navigation_data;
        if data.previous_source_id != INVALID_SOURCE_ID {
            proto_source.previous_source_id = Some(data.previous_source_id);
        }
        if data.previous_same_document_source_id != INVALID_SOURCE_ID {
            proto_source.previous_same_document_source_id =
                Some(data.previous_same_document_source_id);
        }
        if data.opener_source_id != INVALID_SOURCE_ID {
            proto_source.opener_source_id = Some(data.opener_source_id);
        }
        // Tab IDs are greater than 0, so 0 means unset.
        if data.tab_id != 0 {
            proto_source.tab_id = Some(data.tab_id);
        }
        if data.is_same_document_navigation {
            proto_source.is_same_document_navigation = Some(true);
        }

        let status = match data.same_origin_status {
            SourceSameOriginStatus::SameOrigin => SameOriginStatus::SAME_ORIGIN,
            SourceSameOriginStatus::CrossOrigin => SameOriginStatus::CROSS_ORIGIN,
            SourceSameOriginStatus::Unset => SameOriginStatus::SAME_ORIGIN_STATUS_UNSET,
        };
        let metadata: &mut NavigationMetadata = proto_source
            .navigation_metadata
            .get_or_insert_with(Default::default);
        metadata.same_origin_status = Some(status);
        metadata.is_renderer_initiated = Some(data.is_renderer_initiated);
        metadata.is_error_page = Some(data.is_error_page);

        if let Some(navigation_time) = data.navigation_time {
            proto_source.navigation_time_msec = Some(navigation_time.since_origin().in_millis());
        }

        for url in &data.resolved_urls {
            if !url.is_empty() {
                let mut url_info = UrlInfo::default();
                set_truncated_url(url, &mut url_info);
                proto_source.resolved_urls.push(url_info);
            }
        }
    }

    /// `UkmSource::SetAndroidActivityTypeState`. The state is per thread, and
    /// the sources made on this thread after the call see it.
    pub fn set_android_activity_type_state(activity_type: i32) {
        ANDROID_ACTIVITY_TYPE_STATE.with(|state| state.set(activity_type));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use services_metrics_s1::ukm_source_id::convert_to_source_id;
    use url_parse_s1::gurl;

    fn navigation_id(value: i64) -> SourceId {
        convert_to_source_id(value, Type::NavigationId)
    }

    fn now() -> TimeTicks {
        TimeTicks::default() + TimeDelta::from_secs(100)
    }

    #[test]
    fn empty_url_gives_no_urls() {
        let source = UkmSource::new(
            convert_to_source_id(1, Type::Default),
            &GURL::default(),
            now(),
        );
        assert!(source.urls().is_empty());
        assert!(source.url().is_empty());
    }

    #[test]
    fn url_is_the_last_url() {
        let url = gurl("https://example.com/a");
        let source = UkmSource::new(navigation_id(2), &url, now());
        assert_eq!(&url, source.url());
        assert_eq!(std::slice::from_ref(&url), source.urls());
        assert_eq!(now(), source.creation_time());
        assert_eq!(navigation_id(2), source.id());
    }

    #[test]
    fn update_url_with_the_same_url_keeps_it() {
        let url = gurl("https://example.com/");
        let mut source = UkmSource::new(navigation_id(3), &url, now());
        source.update_url(&url);
        assert_eq!(std::slice::from_ref(&url), source.urls());
        let other = gurl("https://example.org/");
        source.update_url(&other);
        assert_eq!(std::slice::from_ref(&other), source.urls());
    }

    #[test]
    fn populate_proto_writes_the_navigation_fields() {
        let url = gurl("https://example.com/");
        let data = NavigationData {
            urls: vec![url.clone()],
            previous_source_id: navigation_id(9),
            tab_id: 4,
            is_same_document_navigation: true,
            same_origin_status: SourceSameOriginStatus::CrossOrigin,
            is_renderer_initiated: true,
            navigation_time: Some(TimeTicks::default() + TimeDelta::from_millis(1500)),
            ..NavigationData::default()
        };
        let source = UkmSource::from_navigation_data(navigation_id(7), data, now());
        let mut proto = Source::default();
        source.populate_proto(&mut proto);

        assert_eq!(Some(navigation_id(7)), proto.id);
        assert_eq!(Some(SourceType::NAVIGATION_ID), proto.r#type);
        assert_eq!(1, proto.urls.len());
        assert_eq!(Some("https://example.com/".to_string()), proto.urls[0].url);
        assert_eq!(
            Some(TruncationStatus::NOT_TRUNCATED),
            proto.urls[0].truncation_status
        );
        assert_eq!(Some(navigation_id(9)), proto.previous_source_id);
        assert_eq!(None, proto.opener_source_id);
        assert_eq!(Some(4), proto.tab_id);
        assert_eq!(Some(true), proto.is_same_document_navigation);
        assert_eq!(Some(1500), proto.navigation_time_msec);
        let metadata = proto.navigation_metadata.unwrap_or_default();
        assert_eq!(
            Some(SameOriginStatus::CROSS_ORIGIN),
            metadata.same_origin_status
        );
        assert_eq!(Some(true), metadata.is_renderer_initiated);
        assert_eq!(Some(false), metadata.is_error_page);
    }

    #[test]
    fn long_url_without_query_is_cut_at_the_path() {
        let long = format!("https://example.com/{}", "a".repeat(3000));
        let source = UkmSource::new(navigation_id(5), &gurl(&long), now());
        let mut proto = Source::default();
        source.populate_proto(&mut proto);
        let info = &proto.urls[0];
        assert_eq!(Some(K_MAX_URL_LENGTH), info.url.as_ref().map(String::len));
        assert_eq!(
            Some(TruncationStatus::TRUNCATED_AT_URL_WITHOUT_QUERY),
            info.truncation_status
        );
    }

    #[test]
    fn long_url_with_query_keeps_the_full_path() {
        let long = format!("https://example.com/p?{}", "q".repeat(3000));
        let source = UkmSource::new(navigation_id(6), &gurl(&long), now());
        let mut proto = Source::default();
        source.populate_proto(&mut proto);
        let info = &proto.urls[0];
        assert_eq!(Some(K_MAX_URL_LENGTH), info.url.as_ref().map(String::len));
        assert_eq!(
            Some(TruncationStatus::TRUNCATED_AT_FULL_PATH),
            info.truncation_status
        );
    }

    #[test]
    fn android_activity_type_is_read_when_the_source_is_made() {
        UkmSource::set_android_activity_type_state(3);
        let source = UkmSource::new(navigation_id(8), &GURL::default(), now());
        UkmSource::set_android_activity_type_state(-1);
        let mut proto = Source::default();
        source.populate_proto(&mut proto);
        assert_eq!(
            Some(AndroidActivityType::WEB_APP),
            proto.android_activity_type
        );

        let mut unset = Source::default();
        UkmSource::new(navigation_id(8), &GURL::default(), now()).populate_proto(&mut unset);
        assert_eq!(None, unset.android_activity_type);
    }

    #[test]
    fn copy_with_sanitized_urls_replaces_only_the_urls() {
        let data = NavigationData {
            urls: vec![gurl("https://a.example/")],
            tab_id: 11,
            ..NavigationData::default()
        };
        let sanitized = data.copy_with_sanitized_urls(vec![gurl("https://b.example/")]);
        assert_eq!(vec![gurl("https://b.example/")], sanitized.urls);
        assert_eq!(11, sanitized.tab_id);
    }
}
