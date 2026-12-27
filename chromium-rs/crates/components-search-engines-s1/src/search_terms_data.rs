// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `SearchTermsData`, from `components/search_engines/search_terms_data.h` and
//! `.cc`.
//!
//! The C++ class has virtual methods that have defaults. Here it is a trait
//! with default methods, so an implementation overrides only the ones it needs.
//! The C++ snapshot class is [`SearchTermsDataSnapshot`], and the static
//! `MakeSnapshot` is [`make_snapshot`].
//!
//! Desktop behaviour is ported. The `#else` branch of
//! `GoogleBaseSearchByImageURLValue` (iOS and Android) is not used, and is
//! described in the function's documentation.

use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

use components_regional_capabilities_s1::google_util::GOOGLE_HOMEPAGE_URL;

/// `lens::kHomepageURLForLens` from `components/lens/lens_url_utils.h`. The
/// lens crate is not ported, so the value is copied from that header.
pub const HOMEPAGE_URL_FOR_LENS: &str = "https://lens.google.com/v3/";

/// `SearchTermsData::RequestSource`: the known search or suggest request
/// sources. These values are not persisted or used in histograms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestSource {
    /// Omnibox or the NTP realbox. The default.
    #[default]
    Searchbox,
    /// Chrome OS app list searchbox.
    CrosAppList,
    /// NTP modules.
    NtpModule,
    /// Lens Overlay searchboxes.
    LensOverlay,
    /// AIM Composebox's (e.g. NTP, omnibox, & lens side panel).
    Composebox,
    /// Suggestions retrieval for action chips in NTP.
    NtpActionChips,
}

/// `SearchTermsData`: the data needed by `TemplateURLRef::ReplaceSearchTerms`.
/// Every method has the default of the C++ class. Override what the
/// application knows, such as the locale.
pub trait SearchTermsData {
    /// `GoogleBaseURLValue()`: the value for replacements of type
    /// `GOOGLE_BASE_URL`. The default is the Google homepage.
    fn google_base_url_value(&self) -> String {
        GOOGLE_HOMEPAGE_URL.to_string()
    }

    /// `GoogleBaseSearchByImageURLValue()`: the value for
    /// `GOOGLE_BASE_SEARCH_BY_IMAGE_URL`. This is the branch that is not
    /// `IS_IOS` or `IS_ANDROID`, which points at the Lens homepage. The other
    /// branch, for iOS and Android, is not ported.
    fn google_base_search_by_image_url_value(&self) -> String {
        HOMEPAGE_URL_FOR_LENS.to_string()
    }

    /// `GoogleBaseSuggestURLValue()`: the value for the `GOOGLE_BASE_SUGGEST_URL`
    /// term. It is the base URL with its path replaced by `/complete/`.
    fn google_base_suggest_url_value(&self) -> String {
        let base_url = gurl_from_str(&self.google_base_url_value());
        convert_base_url_to_suggest_url(&base_url)
    }

    /// `GetApplicationLocale()`: the locale of the application. The default is
    /// `"en"`, and an override should return the real locale.
    fn get_application_locale(&self) -> String {
        "en".to_string()
    }

    /// `GetRlzParameterValue(from_app_list)`: the value for the Chrome Omnibox
    /// rlz. The default is empty.
    fn get_rlz_parameter_value(&self, from_app_list: bool) -> Vec<u16> {
        let _ = from_app_list;
        Vec::new()
    }

    /// `GetSearchClient()`: the optional client parameter of Google search
    /// requests. The default is empty.
    fn get_search_client(&self) -> String {
        String::new()
    }

    /// `GoogleImageSearchSource()`: the value for `GOOGLE_IMAGE_SEARCH_SOURCE`.
    /// The default is empty.
    fn google_image_search_source(&self) -> String {
        String::new()
    }

    /// `GetYandexReferralID()`: the referral ID for Yandex searches from the
    /// omnibox. The default is empty, which means not supported.
    fn get_yandex_referral_id(&self) -> String {
        String::new()
    }

    /// `GetMailRUReferralID()`: the referral ID for @MAIL.RU searches from the
    /// omnibox. The default is empty, which means not supported.
    fn get_mail_ru_referral_id(&self) -> String {
        String::new()
    }

    /// `EstimateMemoryUsage()`: the estimate of the dynamic memory use. The
    /// default is 0.
    fn estimate_memory_usage(&self) -> usize {
        0
    }
}

/// `SearchTermsData` itself, with the default of each method. Calling
/// `SearchTermsData::GoogleBaseURLValue()` in C++ is `DefaultSearchTermsData`
/// in Rust.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultSearchTermsData;

impl SearchTermsData for DefaultSearchTermsData {}

/// Builds a GURL from text, as `GURL(text)` does. Parsing needs the URL
/// parser, which is `url-parse-s1`.
fn gurl_from_str(text: &str) -> GURL {
    url_parse_s1::gurl(text)
}

/// `SearchTermsData::ConvertBaseURLToSuggestURL()`: the suggest URL for
/// `base_url`. It replaces the path with `/complete/` and clears the query and
/// the ref. `base_url` must be valid.
///
/// The result is a URL specification. Those are ASCII, so the text is exact.
pub fn convert_base_url_to_suggest_url(base_url: &GURL) -> String {
    debug_assert!(base_url.is_valid());
    let mut repl: Replacements<'_, u8> =
        Replacements::new(base_url.spec(), base_url.parsed_for_possibly_invalid_spec());
    // Replace any existing path with "/complete/".
    repl.set_path_str(b"/complete/");
    // Clear the query and ref.
    repl.clear_query();
    repl.clear_ref();
    let converted = base_url.replace_components(&Url::default(), &repl);
    String::from_utf8(converted.spec().to_vec()).unwrap_or_default()
}

/// `SearchTermsDataSnapshot`: a copy of the answers of another
/// [`SearchTermsData`]. Its values can be used on any thread once it is built.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchTermsDataSnapshot {
    google_base_url_value: String,
    google_base_suggest_url_value: String,
    application_locale: String,
    rlz_parameter_value: Vec<u16>,
    search_client: String,
    google_image_search_source: String,
}

impl SearchTermsDataSnapshot {
    /// `SearchTermsDataSnapshot(const SearchTermsData*)`. A `None` original
    /// gives empty values, as the C++ constructor does for a null pointer.
    pub fn new(search_terms_data: Option<&dyn SearchTermsData>) -> Self {
        let Some(data) = search_terms_data else {
            return Self::default();
        };
        Self {
            google_base_url_value: data.google_base_url_value(),
            google_base_suggest_url_value: data.google_base_suggest_url_value(),
            application_locale: data.get_application_locale(),
            rlz_parameter_value: data.get_rlz_parameter_value(false),
            search_client: data.get_search_client(),
            google_image_search_source: data.google_image_search_source(),
        }
    }
}

impl SearchTermsData for SearchTermsDataSnapshot {
    fn google_base_url_value(&self) -> String {
        self.google_base_url_value.clone()
    }

    fn google_base_suggest_url_value(&self) -> String {
        self.google_base_suggest_url_value.clone()
    }

    fn get_application_locale(&self) -> String {
        self.application_locale.clone()
    }

    fn get_rlz_parameter_value(&self, _from_app_list: bool) -> Vec<u16> {
        self.rlz_parameter_value.clone()
    }

    fn get_search_client(&self) -> String {
        self.search_client.clone()
    }

    fn google_image_search_source(&self) -> String {
        self.google_image_search_source.clone()
    }

    /// `SearchTermsDataSnapshot::EstimateMemoryUsage()`. It sums the six
    /// copied values. The capacities are Rust capacities, not those of C++.
    fn estimate_memory_usage(&self) -> usize {
        let mut res = 0;
        res += estimate_string_bytes(self.google_base_url_value.capacity());
        res += estimate_string_bytes(self.google_base_suggest_url_value.capacity());
        res += estimate_string_bytes(self.application_locale.capacity());
        res += estimate_u16_bytes(self.rlz_parameter_value.capacity());
        res += estimate_string_bytes(self.search_client.capacity());
        res += estimate_string_bytes(self.google_image_search_source.capacity());
        res
    }
}

/// `EstimateMemoryUsage(const std::string&)` for a string with `capacity`:
/// `(capacity + 1) * sizeof(char)`.
fn estimate_string_bytes(capacity: usize) -> usize {
    capacity.saturating_add(1)
}

/// `EstimateMemoryUsage(const std::u16string&)`: `(capacity + 1) *
/// sizeof(char16_t)`. The capacity is in units of `char16_t`.
fn estimate_u16_bytes(capacity: usize) -> usize {
    capacity.saturating_add(1).saturating_mul(2)
}

/// `SearchTermsData::MakeSnapshot(const SearchTermsData*)`: a snapshot of
/// `original_data`, which may be `None`.
pub fn make_snapshot(original_data: Option<&dyn SearchTermsData>) -> Box<dyn SearchTermsData> {
    Box::new(SearchTermsDataSnapshot::new(original_data))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A search terms data that overrides the locale, the base URL, and the
    /// rlz value, which the C++ tests override in the same way.
    struct TestData {
        base: &'static str,
    }

    impl SearchTermsData for TestData {
        fn google_base_url_value(&self) -> String {
            self.base.to_string()
        }

        fn get_application_locale(&self) -> String {
            "de".to_string()
        }

        fn get_rlz_parameter_value(&self, from_app_list: bool) -> Vec<u16> {
            if from_app_list {
                "app".encode_utf16().collect()
            } else {
                "omni".encode_utf16().collect()
            }
        }
    }

    #[test]
    fn defaults_match_cpp() {
        let data = DefaultSearchTermsData;
        assert_eq!(data.google_base_url_value(), "https://www.google.com/");
        assert_eq!(
            data.google_base_search_by_image_url_value(),
            "https://lens.google.com/v3/"
        );
        assert_eq!(
            data.google_base_suggest_url_value(),
            "https://www.google.com/complete/"
        );
        assert_eq!(data.get_application_locale(), "en");
        assert!(data.get_rlz_parameter_value(false).is_empty());
        assert_eq!(data.get_search_client(), "");
        assert_eq!(data.google_image_search_source(), "");
        assert_eq!(data.get_yandex_referral_id(), "");
        assert_eq!(data.get_mail_ru_referral_id(), "");
        assert_eq!(data.estimate_memory_usage(), 0);
    }

    #[test]
    fn suggest_url_drops_path_query_and_ref() {
        let data = TestData {
            base: "https://example.test/search?q=x#frag",
        };
        assert_eq!(
            data.google_base_suggest_url_value(),
            "https://example.test/complete/"
        );
    }

    #[test]
    fn convert_base_url_keeps_scheme_and_host() {
        let base = url_parse_s1::gurl("http://a.test:8080/x?y#z");
        assert_eq!(
            convert_base_url_to_suggest_url(&base),
            "http://a.test:8080/complete/"
        );
    }

    #[test]
    fn snapshot_copies_all_values() {
        let data = TestData {
            base: "https://example.test/",
        };
        let snapshot = SearchTermsDataSnapshot::new(Some(&data));
        assert_eq!(snapshot.google_base_url_value(), "https://example.test/");
        assert_eq!(
            snapshot.google_base_suggest_url_value(),
            "https://example.test/complete/"
        );
        assert_eq!(snapshot.get_application_locale(), "de");
        // The snapshot keeps the value for `from_app_list == false`.
        assert_eq!(
            snapshot.get_rlz_parameter_value(true),
            "omni".encode_utf16().collect::<Vec<u16>>()
        );
        assert_eq!(snapshot.get_search_client(), "");
        assert_eq!(snapshot.google_image_search_source(), "");
    }

    #[test]
    fn snapshot_of_null_is_empty() {
        let snapshot = SearchTermsDataSnapshot::new(None);
        assert_eq!(snapshot, SearchTermsDataSnapshot::default());
        assert_eq!(snapshot.google_base_url_value(), "");
    }

    #[test]
    fn make_snapshot_returns_a_copy() {
        let data = TestData {
            base: "https://example.test/",
        };
        let copy = make_snapshot(Some(&data));
        assert_eq!(copy.get_application_locale(), "de");
        assert_eq!(copy.google_base_url_value(), "https://example.test/");
    }

    #[test]
    fn estimate_of_snapshot_uses_six_values() {
        let snapshot = SearchTermsDataSnapshot {
            application_locale: String::with_capacity(4),
            rlz_parameter_value: Vec::with_capacity(3),
            ..Default::default()
        };
        let expected = estimate_string_bytes(snapshot.google_base_url_value.capacity())
            + estimate_string_bytes(snapshot.google_base_suggest_url_value.capacity())
            + estimate_string_bytes(snapshot.application_locale.capacity())
            + estimate_u16_bytes(snapshot.rlz_parameter_value.capacity())
            + estimate_string_bytes(snapshot.search_client.capacity())
            + estimate_string_bytes(snapshot.google_image_search_source.capacity());
        assert_eq!(snapshot.estimate_memory_usage(), expected);
    }
}
