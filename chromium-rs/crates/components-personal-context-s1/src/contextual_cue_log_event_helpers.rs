// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_insights/contextual_cue_log_event_helpers.{h,cc}`.
//!
//! The `events::ContextualCueLogEvent` and `events::CoarseSystemProfile`
//! messages are generated from the `.proto` files of the tree, but no crate
//! has the generated code. The functions that fill them take the fields they
//! set as traits. The version strings come from [`VersionInfo`], the version
//! trait of `components-feature-engagement-s1`, since the values of
//! `version_info` are set at build time.

use chromium_base::value::{Dict, Value};
use chromium_proto::components::optimization_guide::proto::features::common_quality_data::Tab;
use chromium_proto::components::optimization_guide::proto::features::contextual_cueing::ContextualCue;
use components_metrics_s3::version_utils::get_operating_system_name;
use url_parse_s1::GURL;

/// The fields of `events::CoarseSystemProfile` that the helpers set.
pub trait CoarseSystemProfileFields {
    fn set_chrome_version(&mut self, chrome_version: String);
    fn set_milestone(&mut self, milestone: String);
    fn set_platform(&mut self, platform: String);
}

/// The fields of `events::ContextualCueLogEvent::PageInfo` that the helpers set.
pub trait PageInfoFields {
    fn set_url(&mut self, url: String);
    fn set_title(&mut self, title: String);
    fn set_hostname(&mut self, hostname: String);
}

/// The fields of `events::ContextualCueLogEvent::CueDetails` that the helpers
/// set.
pub trait CueDetailsFields {
    fn set_cuj_type(&mut self, cuj_type: String);
    fn set_suggestion_text(&mut self, suggestion_text: String);
    fn set_promoted_feature(&mut self, promoted_feature: String);
    fn set_button_text(&mut self, button_text: String);
    fn set_prompt(&mut self, prompt: String);
}

/// `version_info::GetVersionNumber()` and `version_info::GetMajorVersionNumber()`.
pub use components_feature_engagement_s1::version_info_with_user_agent::BaseVersionInfo as VersionInfo;

/// `SerializeCollectionToPageInfoJson`: a JSON list with a `{"url", "title"}`
/// object for each item that `extractor` gives a pair for. The list is `"[]"`
/// when nothing is given, as when the writer fails.
pub fn serialize_collection_to_page_info_json<T>(
    list: &[T],
    extractor: impl Fn(&T) -> Option<(String, String)>,
) -> String {
    let mut value_list = Vec::new();
    for item in list {
        if let Some((url, title)) = extractor(item) {
            let mut dict = Dict::new();
            dict.insert("url".to_owned(), Value::String(url));
            dict.insert("title".to_owned(), Value::String(title));
            value_list.push(Value::Dict(dict));
        }
    }
    Value::List(value_list).to_json()
}

/// `ExtractFromProtoTab`: the URL and the title of a tab. Both are empty when
/// the tab does not have them.
pub fn extract_from_proto_tab(tab: &Tab) -> Option<(String, String)> {
    Some((
        tab.url.clone().unwrap_or_default(),
        tab.title.clone().unwrap_or_default(),
    ))
}

/// `PopulateCommonSystemProfile`: the version, the milestone and the operating
/// system name. The name is `"CrOS"` when `is_chromeos` is true, as
/// `metrics::GetOperatingSystemName()` gives on ChromeOS, and `"Linux"` otherwise.
pub fn populate_common_system_profile(
    version_info: &dyn VersionInfo,
    is_chromeos: bool,
    system_profile: &mut dyn CoarseSystemProfileFields,
) {
    system_profile.set_chrome_version(version_info.version_number());
    system_profile.set_milestone(version_info.major_version_number());
    system_profile.set_platform(get_operating_system_name(is_chromeos));
}

/// `PopulateActivePage`: the URL, the title and the host of the active page.
/// The host is the host component of `url`, which is empty for URLs that have
/// none.
pub fn populate_active_page(url: &GURL, title: &str, active_page: &mut dyn PageInfoFields) {
    active_page.set_url(String::from_utf8_lossy(url.spec()).into_owned());
    active_page.set_title(title.to_owned());
    active_page.set_hostname(String::from_utf8_lossy(url.host()).into_owned());
}

/// `PopulateCueDetails`. The prompt is set only when the cue has a Gemini in
/// Chrome surface.
pub fn populate_cue_details(
    cue: &ContextualCue,
    cuj: &str,
    promoted_feature: &str,
    cue_details: &mut dyn CueDetailsFields,
) {
    cue_details.set_cuj_type(cuj.to_owned());
    cue_details.set_suggestion_text(
        cue.anchored_message_cue()
            .anchored_message_text()
            .to_owned(),
    );
    cue_details.set_promoted_feature(promoted_feature.to_owned());
    cue_details.set_button_text(cue.anchored_message_cue().action_text().to_owned());
    if cue.has_gemini_in_chrome_surface() {
        cue_details.set_prompt(cue.gemini_in_chrome_surface().prompt().to_owned());
    }
}
