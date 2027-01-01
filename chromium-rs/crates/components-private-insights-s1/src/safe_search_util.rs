// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! SafeSearch and YouTube Restricted Mode helpers, from
//! `components/safe_search_api/safe_search_util.h` and `.cc`.
//!
//! The Google URL checks read the environment of
//! `components_regional_capabilities_s1::google_util`, which the C++ reads from
//! its globals (the feature list, the command line, the suffix list).

use components_regional_capabilities_s1::google_util::{
    is_google_domain_url, is_google_home_page_url, is_google_search_url, is_youtube_domain_url,
    GoogleEnv, PortPermission, SubdomainPermission,
};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// Parameters that are appended to force SafeSearch.
pub const SAFE_SEARCH_SAFE_PARAMETER: &str = "safe=active";
pub const SAFE_SEARCH_SSUI_PARAMETER: &str = "ssui=on";

/// Headers set for restricted YouTube.
pub const YOUTUBE_RESTRICT_HEADER_NAME: &str = "YouTube-Restrict";
pub const YOUTUBE_RESTRICT_HEADER_VALUE_MODERATE: &str = "Moderate";
pub const YOUTUBE_RESTRICT_HEADER_VALUE_STRICT: &str = "Strict";

/// Header set when restricting allowed domains for apps.
pub const GOOGLE_APPS_ALLOWED_DOMAINS: &str = "X-GoogApps-Allowed-Domains";

/// Values for YouTube Restricted Mode. The values must coincide with the
/// `ForceYouTubeRestrict` policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YouTubeRestrictMode {
    /// Do not restrict YouTube content. YouTube might still restrict content
    /// based on its user settings.
    Off = 0,
    /// Enforce at least a moderately strict content filter for YouTube.
    Moderate = 1,
    /// Enforce a strict content filter for YouTube.
    Strict = 2,
    /// The enum counter. It is not a mode.
    Count = 3,
}

/// Returns whether a URL parameter, `first_parameter` (e.g. `foo=bar`), has
/// the same key as `second_parameter` (e.g. `foo=baz`). Both parameters must
/// be in `key=value` form.
fn has_same_parameter_key(first_parameter: &[u8], second_parameter: &[u8]) -> bool {
    // The prefix for "foo=bar" is "foo=". Without a "=", the prefix is empty,
    // as `substr(0, npos + 1)` gives in C++.
    let prefix_len = second_parameter
        .iter()
        .position(|&byte| byte == b'=')
        .map_or(0, |position| position + 1);
    let prefix = &second_parameter[..prefix_len];
    first_parameter.len() >= prefix.len()
        && first_parameter[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// The six characters that `TRIM_WHITESPACE` removes from a `std::string`.
fn trim_ascii_whitespace_bytes(text: &[u8]) -> &[u8] {
    let is_trimmed = |byte: &u8| matches!(*byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r');
    let start = text
        .iter()
        .position(|byte| !is_trimmed(byte))
        .unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|byte| !is_trimmed(byte))
        .map_or(start, |position| position + 1);
    &text[start..end.max(start)]
}

/// Examines the query string, and adds the parameters that force SafeSearch to
/// be active. Returns the query with the parameters, in their place.
fn add_safe_search_parameters(query: &[u8]) -> Vec<u8> {
    let safe_parameter = SAFE_SEARCH_SAFE_PARAMETER.as_bytes();
    let ssui_parameter = SAFE_SEARCH_SSUI_PARAMETER.as_bytes();

    // `SplitStringPiece` of an empty string gives no pieces.
    let pieces: Vec<&[u8]> = if query.is_empty() {
        Vec::new()
    } else {
        query.split(|&byte| byte == b'&').collect()
    };
    let mut new_parameters: Vec<&[u8]> = Vec::new();
    for param in pieces {
        let param = trim_ascii_whitespace_bytes(param);
        if !has_same_parameter_key(param, safe_parameter)
            && !has_same_parameter_key(param, ssui_parameter)
        {
            new_parameters.push(param);
        }
    }

    new_parameters.push(safe_parameter);
    new_parameters.push(ssui_parameter);
    new_parameters.join(&b'&')
}

/// `IsSafeSearchSettingUrl`: true for `/safesearch` on a Google domain.
fn is_safe_search_setting_url(env: &GoogleEnv, url: &GURL) -> bool {
    if !is_google_domain_url(
        env,
        url,
        SubdomainPermission::AllowSubdomain,
        PortPermission::DisallowNonStandardPorts,
    ) {
        return false;
    }

    url.path() == b"/safesearch"
}

/// If `url` is a url to Google Web Search, enforces that the SafeSearch query
/// parameters are set to active. Sets `new_url` to a copy of the request url,
/// in which the query part has the new values of the parameters. `new_url` is
/// not changed if the query already has them.
pub fn force_google_safe_search(env: &GoogleEnv, url: &GURL, new_url: &mut GURL) {
    if !is_google_search_url(env, url)
        && !is_google_home_page_url(env, url)
        && !is_safe_search_setting_url(env, url)
    {
        return;
    }

    let query = url.get_query();
    let new_query = add_safe_search_parameters(&query);
    if query == new_query {
        return;
    }

    let mut replacements = Replacements::<u8>::default();
    replacements.set_query_str(&new_query);
    *new_url = url.replace_components(&env.url.url(), &replacements);
}

/// Does nothing if `url` is not a url to YouTube. Otherwise, enforces a minimum
/// YouTube Restrict mode by setting the YouTube Restrict header. For a YouTube
/// url, `mode` must be [`YouTubeRestrictMode::Moderate`] or
/// [`YouTubeRestrictMode::Strict`]: for [`YouTubeRestrictMode::Off`] and
/// [`YouTubeRestrictMode::Count`] the function panics, as the C++ `NOTREACHED()`
/// does.
pub fn force_youtube_restrict(
    env: &GoogleEnv,
    url: &GURL,
    headers: &mut HttpRequestHeaders,
    mode: YouTubeRestrictMode,
) {
    if !is_youtube_domain_url(
        env,
        url,
        SubdomainPermission::AllowSubdomain,
        PortPermission::DisallowNonStandardPorts,
    ) {
        return;
    }

    let value = match mode {
        // `case YOUTUBE_RESTRICT_OFF: case YOUTUBE_RESTRICT_COUNT: NOTREACHED();`
        YouTubeRestrictMode::Off | YouTubeRestrictMode::Count => {
            unreachable!("NOTREACHED: YouTube Restrict mode {mode:?} is not a minimum mode")
        }
        YouTubeRestrictMode::Moderate => YOUTUBE_RESTRICT_HEADER_VALUE_MODERATE,
        YouTubeRestrictMode::Strict => YOUTUBE_RESTRICT_HEADER_VALUE_STRICT,
    };
    headers.set_header(YOUTUBE_RESTRICT_HEADER_NAME.as_bytes(), value.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::command_line::CommandLine;
    use chromium_base::feature::FeatureList;
    use components_regional_capabilities_s1::url_env::UrlEnv;
    use components_url_formatter_s1::url_fixer::FixupEnv;
    use net_base_s1::registry_controlled_domain::{
        get_domain_and_registry_for_host, PrivateRegistryFilter, RuleList,
    };
    use third_party_api::icu::Idna;
    use url_parse_s1::gurl;

    /// An IDNA support that accepts no name outside ASCII.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    static NO_IDNA: NoIdna = NoIdna;

    /// The public suffix list that the tests need.
    fn test_suffixes() -> RuleList {
        RuleList::new(&["com", "ca", "de", "ro", "nl", "ai"], &["blogspot.com"])
    }

    /// The platform calls of `FixupURL` for the tests: there is no home
    /// directory and no file.
    struct TestFixupEnv {
        suffixes: RuleList,
    }

    impl FixupEnv for TestFixupEnv {
        fn home_directory(&self) -> Option<String> {
            None
        }
        fn make_absolute_file_path(&self, _base_dir: Option<&str>, _path: &str) -> Option<String> {
            None
        }
        fn path_exists(&self, _path: &str) -> bool {
            false
        }
        fn file_path_to_url(&self, _path: &str) -> Option<String> {
            None
        }
        fn host_has_registry_controlled_domain(&self, host: &str) -> bool {
            !get_domain_and_registry_for_host(
                &NO_IDNA,
                &self.suffixes,
                host,
                PrivateRegistryFilter::IncludePrivateRegistries,
            )
            .is_empty()
        }
    }

    /// The state that the Google helpers read, for one test.
    struct Fixture {
        suffixes: RuleList,
        features: FeatureList,
        command_line: CommandLine,
        fixup: TestFixupEnv,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                suffixes: test_suffixes(),
                features: FeatureList::default(),
                command_line: CommandLine::from_argv(["chrome"]),
                fixup: TestFixupEnv {
                    suffixes: test_suffixes(),
                },
            }
        }

        fn env(&self) -> GoogleEnv<'_> {
            GoogleEnv {
                url: UrlEnv::new(&NO_IDNA, &self.suffixes),
                features: &self.features,
                command_line: &self.command_line,
                fixup: &self.fixup,
            }
        }
    }

    /// Makes the request to `url_string` and checks that the query of the
    /// final URL is `expected_query_parameters`.
    fn check_added_parameters(
        fixture: &Fixture,
        url_string: &str,
        expected_query_parameters: &str,
    ) {
        let env = fixture.env();
        let mut result = gurl(url_string);
        force_google_safe_search(&env, &gurl(url_string), &mut result);
        assert_eq!(
            expected_query_parameters.as_bytes(),
            result.get_query().as_slice(),
            "url: {url_string}"
        );
    }

    #[test]
    fn add_google_safe_search_params() {
        let fixture = Fixture::new();
        let safe = SAFE_SEARCH_SAFE_PARAMETER;
        let ssui = SAFE_SEARCH_SSUI_PARAMETER;
        let both = format!("{safe}&{ssui}");

        // Test the home page.
        check_added_parameters(&fixture, "http://google.com/", &both);
        // Test the search home page.
        check_added_parameters(&fixture, "http://google.com/webhp", &both);
        // Test different valid search pages with parameters.
        check_added_parameters(
            &fixture,
            "http://google.com/search?q=google",
            &format!("q=google&{both}"),
        );
        check_added_parameters(
            &fixture,
            "http://google.com/?q=google",
            &format!("q=google&{both}"),
        );
        check_added_parameters(
            &fixture,
            "http://google.com/webhp?q=google",
            &format!("q=google&{both}"),
        );
        // Test the valid pages with safe set to off.
        check_added_parameters(
            &fixture,
            "http://google.com/search?q=google&safe=off",
            &format!("q=google&{both}"),
        );
        check_added_parameters(
            &fixture,
            "http://google.com/?q=google&safe=off",
            &format!("q=google&{both}"),
        );
        check_added_parameters(
            &fixture,
            "http://google.com/webhp?q=google&safe=off",
            &format!("q=google&{both}"),
        );
        check_added_parameters(
            &fixture,
            "http://google.com/webhp?q=google&%73afe=off",
            &format!("q=google&%73afe=off&{both}"),
        );
        // Test search pages with percent-encoded query parameters.
        check_added_parameters(
            &fixture,
            "http://google.com/search?%71=google",
            &format!("%71=google&{both}"),
        );
        check_added_parameters(
            &fixture,
            "http://google.com/search?%51=google",
            &format!("%51=google&{both}"),
        );
        check_added_parameters(
            &fixture,
            "http://google.com/search?as%5Fq=google",
            &format!("as%5Fq=google&{both}"),
        );
        // Test the home page, different TLDs.
        check_added_parameters(&fixture, "http://google.de/", &both);
        check_added_parameters(&fixture, "http://google.ro/", &both);
        check_added_parameters(&fixture, "http://google.nl/", &both);
        // Test the search home page, different TLD.
        check_added_parameters(&fixture, "http://google.de/webhp", &both);
        // Test the search page with parameters, different TLD.
        check_added_parameters(
            &fixture,
            "http://google.de/search?q=google",
            &format!("q=google&{both}"),
        );
        // Test the home page with parameters, different TLD.
        check_added_parameters(
            &fixture,
            "http://google.de/?q=google",
            &format!("q=google&{both}"),
        );
        // Test the search page with the parameters set.
        check_added_parameters(
            &fixture,
            &format!("http://google.de/?q=google&{both}"),
            &format!("q=google&{both}"),
        );
        // Test some possibly tricky combinations.
        check_added_parameters(
            &fixture,
            &format!("http://google.com/?q=goog&{safe}&ssui=one"),
            &format!("q=goog&{both}"),
        );
        check_added_parameters(
            &fixture,
            &format!("http://google.de/?q=goog&unsafe=active&{ssui}"),
            &format!("q=goog&unsafe=active&{both}"),
        );
        check_added_parameters(
            &fixture,
            "http://google.de/?q=goog&safe=off&ssui=off",
            &format!("q=goog&{both}"),
        );
        check_added_parameters(
            &fixture,
            "http://google.de/?q=&tbs=rimg:",
            &format!("q=&tbs=rimg:&{both}"),
        );
        // Test various combinations where nothing should be added.
        check_added_parameters(
            &fixture,
            &format!("http://google.com/?q=goog&{ssui}&{safe}"),
            &format!("q=goog&{both}"),
        );
        check_added_parameters(
            &fixture,
            &format!("http://google.com/?{ssui}&q=goog&{safe}"),
            &format!("q=goog&{both}"),
        );
        check_added_parameters(
            &fixture,
            &format!("http://google.com/?{ssui}&{safe}&q=goog"),
            &format!("q=goog&{both}"),
        );
        // Test that another website is not affected, without parameters.
        check_added_parameters(&fixture, "http://google.com/finance", "");
        // Test that another website is not affected, with parameters.
        check_added_parameters(&fixture, "http://google.com/finance?q=goog", "q=goog");
        // Test with percent-encoded data (%26 is &).
        check_added_parameters(
            &fixture,
            &format!("http://google.com/?q=%26%26%26&{ssui}&{safe}&param=%26%26%26"),
            &format!("q=%26%26%26&param=%26%26%26&{both}"),
        );
        // Test with image search.
        check_added_parameters(
            &fixture,
            "http://google.com/imgres?imgurl=https://image",
            &format!("imgurl=https://image&{both}"),
        );
    }

    #[test]
    fn safe_search_settings_page() {
        let fixture = Fixture::new();
        let both = format!("{SAFE_SEARCH_SAFE_PARAMETER}&{SAFE_SEARCH_SSUI_PARAMETER}");

        check_added_parameters(&fixture, "https://www.google.com/safesearch", &both);
        check_added_parameters(&fixture, "https://google.ca/safesearch", &both);
        check_added_parameters(&fixture, "https://ipv4.google.com/safesearch", &both);
        check_added_parameters(
            &fixture,
            "https://ipv4.google.com/safesearch?safe=off",
            &both,
        );
    }

    #[test]
    fn a_url_without_a_query_that_is_not_google_is_unchanged() {
        let fixture = Fixture::new();
        let env = fixture.env();
        let url = gurl("http://example.com/?q=1");
        let mut result = gurl("http://example.com/other");
        force_google_safe_search(&env, &url, &mut result);
        assert_eq!(gurl("http://example.com/other"), result);
    }

    #[test]
    fn set_youtube_header() {
        let fixture = Fixture::new();
        let env = fixture.env();
        let mut headers = HttpRequestHeaders::default();
        force_youtube_restrict(
            &env,
            &gurl("http://www.youtube.com"),
            &mut headers,
            YouTubeRestrictMode::Moderate,
        );
        assert_eq!(
            Some(b"Moderate".to_vec()),
            headers.get_header(b"Youtube-Restrict")
        );
    }

    #[test]
    fn override_youtube_header() {
        let fixture = Fixture::new();
        let env = fixture.env();
        let mut headers = HttpRequestHeaders::default();
        headers.set_header(b"Youtube-Restrict", b"Off");
        force_youtube_restrict(
            &env,
            &gurl("http://www.youtube.com"),
            &mut headers,
            YouTubeRestrictMode::Moderate,
        );
        assert_eq!(
            Some(b"Moderate".to_vec()),
            headers.get_header(b"Youtube-Restrict")
        );
    }

    #[test]
    fn strict_mode_sets_the_strict_value() {
        let fixture = Fixture::new();
        let env = fixture.env();
        let mut headers = HttpRequestHeaders::default();
        force_youtube_restrict(
            &env,
            &gurl("http://www.youtube.com"),
            &mut headers,
            YouTubeRestrictMode::Strict,
        );
        assert_eq!(
            Some(b"Strict".to_vec()),
            headers.get_header(b"Youtube-Restrict")
        );
    }

    #[test]
    fn doesnt_touch_non_youtube_url() {
        let fixture = Fixture::new();
        let env = fixture.env();
        let mut headers = HttpRequestHeaders::default();
        headers.set_header(b"Youtube-Restrict", b"Off");
        force_youtube_restrict(
            &env,
            &gurl("http://www.notyoutube.com"),
            &mut headers,
            YouTubeRestrictMode::Moderate,
        );
        assert_eq!(
            Some(b"Off".to_vec()),
            headers.get_header(b"Youtube-Restrict")
        );
    }

    #[test]
    fn query_with_bytes_that_are_not_utf8_is_kept() {
        let query = b"q=\xff\xfe&safe=off";
        let result = add_safe_search_parameters(query);
        let mut expected = b"q=\xff\xfe".to_vec();
        expected.extend_from_slice(b"&");
        expected.extend_from_slice(SAFE_SEARCH_SAFE_PARAMETER.as_bytes());
        expected.extend_from_slice(b"&");
        expected.extend_from_slice(SAFE_SEARCH_SSUI_PARAMETER.as_bytes());
        assert_eq!(expected, result);
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn off_mode_on_a_youtube_url_is_not_reached() {
        let fixture = Fixture::new();
        let env = fixture.env();
        let mut headers = HttpRequestHeaders::default();
        force_youtube_restrict(
            &env,
            &gurl("http://www.youtube.com"),
            &mut headers,
            YouTubeRestrictMode::Off,
        );
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn count_mode_on_a_youtube_url_is_not_reached() {
        let fixture = Fixture::new();
        let env = fixture.env();
        let mut headers = HttpRequestHeaders::default();
        force_youtube_restrict(
            &env,
            &gurl("http://www.youtube.com"),
            &mut headers,
            YouTubeRestrictMode::Count,
        );
    }

    #[test]
    fn trim_removes_only_the_six_ascii_characters() {
        assert_eq!(
            b"a b".as_slice(),
            trim_ascii_whitespace_bytes(b" \t a b\r\n")
        );
        // A vertical tab is trimmed, as TRIM_WHITESPACE does.
        assert_eq!(b"x".as_slice(), trim_ascii_whitespace_bytes(b"\x0bx\x0b"));
        assert!(trim_ascii_whitespace_bytes(b"  ").is_empty());
    }
}
