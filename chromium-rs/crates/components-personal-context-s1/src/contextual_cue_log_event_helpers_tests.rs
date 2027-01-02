// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `contextual_cue_log_event_helpers`, ported from
//! `contextual_cue_log_event_helpers_unittest.cc`. The ten plain tests are
//! written out. The host test, which is a parameterized test in C++, has one
//! test for each of its twelve cases.

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::Tab;
use chromium_proto::components::optimization_guide::proto::features::contextual_cueing::{
    AnchoredMessageCue, ContextualCue, ContextualCue_FulfillmentSurfaceOneof,
    ContextualCue_TreatmentOneof, GeminiInChromeSurface,
};
use components_metrics_s3::version_utils::get_operating_system_name;
use url_parse_s1::gurl;

use crate::contextual_cue_log_event_helpers::{
    extract_from_proto_tab, populate_active_page, populate_common_system_profile,
    populate_cue_details, serialize_collection_to_page_info_json, CoarseSystemProfileFields,
    CueDetailsFields, PageInfoFields, VersionInfo,
};

/// `events::ContextualCueLogEvent::PageInfo` as the tests read it.
#[derive(Clone, Debug, Default, PartialEq)]
struct TestPageInfo {
    url: String,
    title: String,
    hostname: String,
}

impl PageInfoFields for TestPageInfo {
    fn set_url(&mut self, url: String) {
        self.url = url;
    }
    fn set_title(&mut self, title: String) {
        self.title = title;
    }
    fn set_hostname(&mut self, hostname: String) {
        self.hostname = hostname;
    }
}

/// `events::CoarseSystemProfile` as the tests read it. The fields that the
/// helpers do not set stay empty.
#[derive(Clone, Debug, Default, PartialEq)]
struct TestCoarseSystemProfile {
    chrome_version: String,
    milestone: String,
    platform: String,
    chrome_channel: String,
    language: String,
    country: String,
}

impl CoarseSystemProfileFields for TestCoarseSystemProfile {
    fn set_chrome_version(&mut self, chrome_version: String) {
        self.chrome_version = chrome_version;
    }
    fn set_milestone(&mut self, milestone: String) {
        self.milestone = milestone;
    }
    fn set_platform(&mut self, platform: String) {
        self.platform = platform;
    }
}

/// `events::ContextualCueLogEvent::CueDetails` as the tests read it.
#[derive(Clone, Debug, Default, PartialEq)]
struct TestCueDetails {
    cuj_type: String,
    suggestion_text: String,
    promoted_feature: String,
    button_text: String,
    prompt: String,
}

impl CueDetailsFields for TestCueDetails {
    fn set_cuj_type(&mut self, cuj_type: String) {
        self.cuj_type = cuj_type;
    }
    fn set_suggestion_text(&mut self, suggestion_text: String) {
        self.suggestion_text = suggestion_text;
    }
    fn set_promoted_feature(&mut self, promoted_feature: String) {
        self.promoted_feature = promoted_feature;
    }
    fn set_button_text(&mut self, button_text: String) {
        self.button_text = button_text;
    }
    fn set_prompt(&mut self, prompt: String) {
        self.prompt = prompt;
    }
}

/// The version of the tests. The C++ tests compare with `version_info`.
struct FakeVersionInfo;

impl VersionInfo for FakeVersionInfo {
    fn version_number(&self) -> String {
        "120.0.6099.71".to_owned()
    }
    fn major_version_number(&self) -> String {
        "120".to_owned()
    }
}

/// `ExtractFromPageInfo` of the tests.
fn extract_from_page_info(page_info: &TestPageInfo) -> Option<(String, String)> {
    Some((page_info.url.clone(), page_info.title.clone()))
}

fn page_info(url: &str, title: &str) -> TestPageInfo {
    TestPageInfo {
        url: url.to_owned(),
        title: title.to_owned(),
        hostname: String::new(),
    }
}

fn tab(url: &str, title: &str) -> Tab {
    Tab {
        url: Some(url.to_owned()),
        title: Some(title.to_owned()),
        ..Default::default()
    }
}

#[test]
fn serialize_empty_list() {
    let empty_list: Vec<TestPageInfo> = Vec::new();
    assert_eq!(
        serialize_collection_to_page_info_json(&empty_list, extract_from_page_info),
        "[]"
    );
}

#[test]
fn serialize_one_item_list() {
    let list = vec![page_info("http://url1.com", "Title 1")];
    assert_eq!(
        serialize_collection_to_page_info_json(&list, extract_from_page_info),
        "[{\"title\":\"Title 1\",\"url\":\"http://url1.com\"}]"
    );
}

#[test]
fn serialize_multiple_items_list() {
    let list = vec![
        page_info("http://url1.com", "Title 1"),
        page_info("http://url2.com", "Title 2"),
        page_info("http://url3.com", "Title 3"),
    ];
    assert_eq!(
        serialize_collection_to_page_info_json(&list, extract_from_page_info),
        "[{\"title\":\"Title 1\",\"url\":\"http://url1.com\"},\
         {\"title\":\"Title 2\",\"url\":\"http://url2.com\"},\
         {\"title\":\"Title 3\",\"url\":\"http://url3.com\"}]"
    );
}

#[test]
fn serialize_special_characters_list() {
    let list = vec![
        page_info("http://url1.com/a,b", "Title 1, with comma"),
        page_info("http://url2.com/\"quotes\"", "Title 2 \"with quotes\""),
        page_info("http://url3.com/newline", "Title 3\nwith newline"),
    ];
    assert_eq!(
        serialize_collection_to_page_info_json(&list, extract_from_page_info),
        "[{\"title\":\"Title 1, with comma\",\"url\":\"http://url1.com/a,b\"},\
         {\"title\":\"Title 2 \\\"with quotes\\\"\",\"url\":\"http://url2.com/\\\"quotes\\\"\"},\
         {\"title\":\"Title 3\\nwith newline\",\"url\":\"http://url3.com/newline\"}]"
    );
}

#[test]
fn extract_from_proto_tab_empty_tab() {
    // An empty proto tab has empty strings for URL and Title. The extractor
    // returns them, and they are serialized.
    let background_tabs = vec![Tab::default()];
    assert_eq!(
        serialize_collection_to_page_info_json(&background_tabs, extract_from_proto_tab),
        "[{\"title\":\"\",\"url\":\"\"}]"
    );
}

#[test]
fn extract_from_proto_tab_populated_tabs() {
    let background_tabs = vec![
        tab("https://bg.com", "Bg Title"),
        tab("https://other.com/", "Other Title"),
    ];
    assert_eq!(
        serialize_collection_to_page_info_json(&background_tabs, extract_from_proto_tab),
        "[{\"title\":\"Bg Title\",\"url\":\"https://bg.com\"},\
         {\"title\":\"Other Title\",\"url\":\"https://other.com/\"}]"
    );
}

#[test]
fn test_populate_common_system_profile() {
    let version_info = FakeVersionInfo;

    let mut linux_profile = TestCoarseSystemProfile::default();
    populate_common_system_profile(&version_info, false, &mut linux_profile);
    assert_eq!(linux_profile.chrome_version, version_info.version_number());
    assert_eq!(linux_profile.milestone, version_info.major_version_number());
    assert_eq!(linux_profile.platform, "Linux");
    assert!(!linux_profile.chrome_version.is_empty());
    assert!(!linux_profile.milestone.is_empty());
    assert!(linux_profile.chrome_channel.is_empty());
    assert!(linux_profile.language.is_empty());
    assert!(linux_profile.country.is_empty());

    // On ChromeOS, metrics::GetOperatingSystemName() gives "CrOS".
    let mut chromeos_profile = TestCoarseSystemProfile::default();
    populate_common_system_profile(&version_info, true, &mut chromeos_profile);
    assert_eq!(chromeos_profile.platform, "CrOS");
    assert_eq!(chromeos_profile.platform, get_operating_system_name(true));
}

#[test]
fn test_populate_active_page() {
    let mut active_page = TestPageInfo::default();
    populate_active_page(
        &gurl("https://active.com"),
        "Active Title",
        &mut active_page,
    );
    assert_eq!(active_page.url, "https://active.com/");
    assert_eq!(active_page.title, "Active Title");
    assert_eq!(active_page.hostname, "active.com");
}

/// Checks that `PopulateActivePage` gives `expected_host` for `url`.
fn check_host(url: &str, expected_host: &str) {
    let mut active_page = TestPageInfo::default();
    populate_active_page(&gurl(url), "Active Title", &mut active_page);
    assert_eq!(active_page.hostname, expected_host, "for {url}");
}

/// One test for each case of `kHostTestCases`, named as in C++.
macro_rules! host_case {
    ($name:ident, $url:expr, $expected:expr) => {
        #[test]
        fn $name() {
            check_host($url, $expected);
        }
    };
}

host_case!(
    populate_active_page_populates_host_bare_domain,
    "https://active.com/",
    "active.com"
);
host_case!(
    populate_active_page_populates_host_subdomain,
    "https://www.active.com/",
    "www.active.com"
);
host_case!(
    populate_active_page_populates_host_nested_subdomains,
    "https://www.foo.bar.active.com/",
    "www.foo.bar.active.com"
);
host_case!(
    populate_active_page_populates_host_multi_level_public_suffix,
    "https://a.b.co.uk/",
    "a.b.co.uk"
);
host_case!(
    populate_active_page_populates_host_private_registry,
    "https://myblog.blogspot.com/",
    "myblog.blogspot.com"
);
host_case!(
    populate_active_page_populates_host_port_path_query_fragment,
    "https://www.active.com:8080/a/b?q=1#frag",
    "www.active.com"
);
host_case!(
    populate_active_page_populates_host_userinfo,
    "https://user:pass@www.active.com/",
    "www.active.com"
);
host_case!(
    populate_active_page_populates_host_uppercase,
    "https://WWW.Active.COM/",
    "www.active.com"
);
host_case!(
    populate_active_page_populates_host_ip_address,
    "http://192.168.0.1/",
    "192.168.0.1"
);
host_case!(
    populate_active_page_populates_host_single_component_host,
    "http://localhost:3000/",
    "localhost"
);
host_case!(
    populate_active_page_populates_host_file_url,
    "file:///tmp/bar.html",
    ""
);
host_case!(
    populate_active_page_populates_host_about_blank,
    "about:blank",
    ""
);

/// A `ContextualCue` with an anchored message cue and, if `prompt` is given,
/// a Gemini in Chrome surface.
fn cue_with_message(text: &str, action: &str, prompt: Option<&str>) -> ContextualCue {
    ContextualCue {
        treatment: Some(ContextualCue_TreatmentOneof::AnchoredMessageCue(
            AnchoredMessageCue {
                anchored_message_text: Some(text.to_owned()),
                action_text: Some(action.to_owned()),
                ..Default::default()
            },
        )),
        fulfillment_surface: prompt.map(|prompt| {
            ContextualCue_FulfillmentSurfaceOneof::GeminiInChromeSurface(GeminiInChromeSurface {
                prompt: Some(prompt.to_owned()),
                ..Default::default()
            })
        }),
        ..Default::default()
    }
}

#[test]
fn test_populate_cue_details() {
    let cue = cue_with_message("Compare", "Compare prices", Some("Compare these products"));
    let mut cue_details = TestCueDetails::default();

    populate_cue_details(&cue, "SHOPPING_COMPARE", "Glic", &mut cue_details);

    assert_eq!(cue_details.cuj_type, "SHOPPING_COMPARE");
    assert_eq!(cue_details.suggestion_text, "Compare");
    assert_eq!(cue_details.button_text, "Compare prices");
    assert_eq!(cue_details.prompt, "Compare these products");
    assert_eq!(cue_details.promoted_feature, "Glic");
}

#[test]
fn test_populate_cue_details_no_gemini_surface() {
    let cue = cue_with_message("Compare", "Compare prices", None);
    let mut cue_details = TestCueDetails::default();

    populate_cue_details(&cue, "SHOPPING_COMPARE", "Glic", &mut cue_details);

    assert_eq!(cue_details.suggestion_text, "Compare");
    assert!(cue_details.prompt.is_empty());
}
