// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/search_integrity/search_integrity_allowlist.h` and
//! `search_integrity_allowlist.cc`.
//!
//! `base::Singleton<SearchEngineAllowlist>` is a thread-local instance here,
//! because the C++ singleton is used on the UI thread only. Use it through
//! [`with_instance`].

use std::cell::{Ref, RefCell, RefMut};
use std::collections::HashSet;

use chromium_base::value::{JsonOptions, Value};

/// `search_integrity::NormalizeUrlHelper`: replaces the search terms
/// placeholder for consistent URL comparisons.
fn normalize_url_helper(url: &str) -> String {
    url.replace("{searchTerms}", "%s")
}

/// `search_integrity::SearchEngineAllowlist`.
#[derive(Debug, Default)]
pub struct SearchEngineAllowlist {
    /// The set storing normalized official search engine URLs.
    allowed_urls: RefCell<HashSet<String>>,
}

thread_local! {
    static INSTANCE: SearchEngineAllowlist = SearchEngineAllowlist::default();
}

/// `SearchEngineAllowlist::GetInstance()`, for the instance of this thread.
pub fn with_instance<R>(f: impl FnOnce(&SearchEngineAllowlist) -> R) -> R {
    INSTANCE.with(f)
}

impl SearchEngineAllowlist {
    /// Parses the JSON data containing search engine definitions and builds an
    /// allowlist of normalized URLs. This is separated from `initialize()` so
    /// that the parsing can run on a background thread.
    pub fn build_allowlist(historical_json_data: &str) -> HashSet<String> {
        let mut allowed_urls = HashSet::new();
        if historical_json_data.is_empty() {
            return allowed_urls;
        }

        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::CHROMIUM_EXTENSIONS
        };
        let Some(root) = Value::from_json_with(historical_json_data, options) else {
            return allowed_urls;
        };
        let Some(root_dict) = root.as_dict() else {
            return allowed_urls;
        };
        let Some(elements_dict) = root_dict.get("elements").and_then(Value::as_dict) else {
            return allowed_urls;
        };

        for element in elements_dict.values() {
            let Some(engine_dict) = element.as_dict() else {
                continue;
            };
            if let Some(search_url) = engine_dict.get("search_url").and_then(Value::as_str) {
                if !search_url.is_empty() {
                    allowed_urls.insert(normalize_url_helper(search_url));
                }
            }
            if let Some(alternate_urls) = engine_dict.get("alternate_urls").and_then(Value::as_list)
            {
                for item in alternate_urls {
                    if let Some(text) = item.as_str() {
                        if !text.is_empty() {
                            allowed_urls.insert(normalize_url_helper(text));
                        }
                    }
                }
            }
        }
        allowed_urls
    }

    /// Initializes the allowlist with the pre-built set of URLs.
    pub fn initialize(&self, allowed_urls: HashSet<String>) {
        *self.write_urls() = allowed_urls;
    }

    /// Resets the allowlist state for testing.
    pub fn reset_for_testing(&self) {
        self.write_urls().clear();
    }

    /// Checks if a given URL is present in the allowlist. The URL is normalized
    /// before the check.
    pub fn is_allowed(&self, url: &str) -> bool {
        let allowed_urls = self.read_urls();
        if allowed_urls.is_empty() {
            return false;
        }
        allowed_urls.contains(&self.normalize_url(url))
    }

    /// Normalizes a URL by replacing specific placeholders.
    fn normalize_url(&self, url: &str) -> String {
        normalize_url_helper(url)
    }

    fn read_urls(&self) -> Ref<'_, HashSet<String>> {
        self.allowed_urls.borrow()
    }

    fn write_urls(&self) -> RefMut<'_, HashSet<String>> {
        self.allowed_urls.borrow_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{
        "elements": {
            "a": {
                "search_url": "https://search.example/?q={searchTerms}",
                "alternate_urls": ["https://alt.example/?q={searchTerms}", ""],
            },
            "b": 5,
            "c": { "search_url": "" },
        },
    }"#;

    #[test]
    fn build_allowlist_reads_search_and_alternate_urls() {
        let urls = SearchEngineAllowlist::build_allowlist(JSON);
        assert_eq!(urls.len(), 2);
        assert!(urls.contains("https://search.example/?q=%s"));
        assert!(urls.contains("https://alt.example/?q=%s"));
    }

    #[test]
    fn build_allowlist_rejects_bad_input() {
        assert!(SearchEngineAllowlist::build_allowlist("").is_empty());
        assert!(SearchEngineAllowlist::build_allowlist("[1]").is_empty());
        assert!(SearchEngineAllowlist::build_allowlist("{\"elements\": 1}").is_empty());
        assert!(SearchEngineAllowlist::build_allowlist("not json").is_empty());
    }

    #[test]
    fn initialize_is_allowed_and_reset() {
        with_instance(|list| {
            assert!(!list.is_allowed("https://search.example/?q=%s"));
            list.initialize(SearchEngineAllowlist::build_allowlist(JSON));
            assert!(list.is_allowed("https://search.example/?q={searchTerms}"));
            assert!(list.is_allowed("https://alt.example/?q=%s"));
            assert!(!list.is_allowed("https://other.example/"));
            list.reset_for_testing();
            assert!(!list.is_allowed("https://search.example/?q=%s"));
        });
    }

    /// `SearchEngineAllowlistTest.LoadHistoricalUrls`.
    #[test]
    fn load_historical_urls() {
        const HISTORICAL_JSON: &str = r#"{
            "elements": {
                "google": {
                    "search_url": "https://www.google.com/search?q={searchTerms}",
                    "alternate_urls": [
                        "https://www.google.com/#q={searchTerms}",
                        "https://www.google.com/search#q={searchTerms}"
                    ]
                },
                "fake_engine": {
                    "search_url": "https://example.com/search?q=%s",
                    "alternate_urls": [
                        "http://example.com/search?q=%s"
                    ]
                },
                "historical_fake_engine": {
                    "alternate_urls": [
                        "http://search.fakehistorical.com/q=%s"
                    ]
                }
            }
        }"#;

        with_instance(|allowlist| {
            allowlist.reset_for_testing();
            allowlist.initialize(SearchEngineAllowlist::build_allowlist(HISTORICAL_JSON));

            // The Google search URL and its alternate URLs.
            assert!(allowlist.is_allowed("https://www.google.com/search?q=%s"));
            assert!(allowlist.is_allowed("https://www.google.com/search?q={searchTerms}"));
            assert!(allowlist.is_allowed("https://www.google.com/#q=%s"));
            assert!(allowlist.is_allowed("https://www.google.com/search#q=%s"));

            // The fake engine.
            assert!(allowlist.is_allowed("https://example.com/search?q=%s"));
            assert!(allowlist.is_allowed("http://example.com/search?q=%s"));

            // The alternate URL of the historical engine.
            assert!(allowlist.is_allowed("http://search.fakehistorical.com/q=%s"));

            // Disallowed URLs.
            assert!(!allowlist.is_allowed("https://disallowed.com/search?q=%s"));
            assert!(!allowlist.is_allowed("http://search.fakehistorical.com/other?q=%s"));
            assert!(!allowlist.is_allowed("https://www.google.com/other?q=%s"));

            allowlist.reset_for_testing();
            assert!(!allowlist.is_allowed("https://www.google.com/search?q=%s"));
        });
    }

    /// `SearchEngineAllowlistTest.EmptyAndMalformedJson`.
    #[test]
    fn empty_and_malformed_json() {
        with_instance(|allowlist| allowlist.reset_for_testing());

        assert!(SearchEngineAllowlist::build_allowlist("").is_empty());
        assert!(SearchEngineAllowlist::build_allowlist("{ malformed json }").is_empty());
    }
}
