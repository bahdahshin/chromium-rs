// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/api/web_request/web_request_filter.{h,cc}`.

use chromium_base::value::{Dict, Value};
use extensions_common_s1::web_request_resource_type::{
    parse_web_request_resource_type, WebRequestResourceType,
};
use extensions_common_s3::error_utils::ErrorUtils;
use extensions_common_s3::url_pattern::{ParseResult, UrlPattern};
use ui_base_s4::url_pattern_set::UrlPatternSet;

/// The URL schemes that a request filter may use. `URLPattern::SCHEME_*`
/// combined.
pub const WEB_REQUEST_FILTER_VALID_SCHEMES: i32 = UrlPattern::SCHEME_HTTP
    | UrlPattern::SCHEME_HTTPS
    | UrlPattern::SCHEME_FTP
    | UrlPattern::SCHEME_FILE
    | UrlPattern::SCHEME_EXTENSION
    | UrlPattern::SCHEME_WS
    | UrlPattern::SCHEME_WSS
    | UrlPattern::SCHEME_UUID_IN_PACKAGE;

/// Key of the list of URL patterns.
pub const REQUEST_FILTER_URLS_KEY: &str = "urls";
/// Key of the list of resource types.
pub const REQUEST_FILTER_TYPES_KEY: &str = "types";
/// Key of the tab id.
pub const REQUEST_FILTER_TAB_ID_KEY: &str = "tabId";
/// Key of the window id.
pub const REQUEST_FILTER_WINDOW_ID_KEY: &str = "windowId";
/// Key that the renderer-side bindings add to a filter.
pub const REQUEST_FILTER_OPTIONS_KEY: &str = "_options";

/// The message of an invalid URL pattern. `'*'` is replaced by the pattern.
const INVALID_REQUEST_FILTER_URL: &str = "'*' is not a valid URL pattern.";

/// Why [`WebRequestParsedFilter::init_from_value`] failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InitFromValueError {
    /// A user error, with the message to show. The C++ sets `error` for this.
    User(String),
    /// Any other error. The C++ leaves `error` unset for these.
    Internal,
}

/// A parsed `chrome.webRequest` filter. Mirrors `extensions::WebRequestParsedFilter`.
#[derive(Clone, Debug, PartialEq)]
pub struct WebRequestParsedFilter {
    pub urls: UrlPatternSet,
    pub types: Vec<WebRequestResourceType>,
    pub tab_id: i32,
    pub window_id: i32,
}

impl Default for WebRequestParsedFilter {
    /// The C++ default constructor: no URLs and no types, with `tab_id` and
    /// `window_id` at -1.
    fn default() -> Self {
        Self::new()
    }
}

impl WebRequestParsedFilter {
    /// Makes an empty filter with `tab_id` and `window_id` set to -1.
    pub fn new() -> Self {
        Self {
            urls: UrlPatternSet::new(),
            types: Vec::new(),
            tab_id: -1,
            window_id: -1,
        }
    }

    /// `WebRequestParsedFilter::InitFromValue`. Reads the filter from `value`
    /// and adds what it finds to this filter. Returns an error if the value
    /// is not a valid filter. The keys are read in sorted order, as in the C++.
    pub fn init_from_value(&mut self, value: &Dict) -> Result<(), InitFromValueError> {
        if !value.contains_key(REQUEST_FILTER_URLS_KEY) {
            return Err(InitFromValueError::Internal);
        }
        for (key, item_value) in value {
            match item_value {
                Value::List(items) if key == REQUEST_FILTER_URLS_KEY => {
                    for item in items {
                        // An item that is not a string is treated as an empty
                        // string, which does not parse.
                        let url = item.as_str().unwrap_or("");
                        let mut pattern = UrlPattern::new(WEB_REQUEST_FILTER_VALID_SCHEMES);
                        if url.is_empty() || pattern.parse(url) != ParseResult::Success {
                            return Err(InitFromValueError::User(
                                ErrorUtils::format_error_message(
                                    INVALID_REQUEST_FILTER_URL,
                                    &[url],
                                ),
                            ));
                        }
                        self.urls.add_pattern(&pattern);
                    }
                }
                Value::List(items) if key == REQUEST_FILTER_TYPES_KEY => {
                    for item in items {
                        let type_str = item.as_str().unwrap_or("");
                        self.types.push(WebRequestResourceType::Other);
                        let parsed = if type_str.is_empty() {
                            None
                        } else {
                            parse_web_request_resource_type(type_str.as_bytes())
                        };
                        match parsed {
                            Some(resource_type) => {
                                if let Some(last) = self.types.last_mut() {
                                    *last = resource_type;
                                }
                            }
                            None => return Err(InitFromValueError::Internal),
                        }
                    }
                }
                Value::Int(id) if key == REQUEST_FILTER_TAB_ID_KEY => {
                    self.tab_id = *id;
                }
                Value::Int(id) if key == REQUEST_FILTER_WINDOW_ID_KEY => {
                    self.window_id = *id;
                }
                // The renderer-side bindings inject an "_options" key into the
                // filter to pass along some extra information (like `extraInfo`
                // and `webViewInstanceId`). It is not a part of the RequestFilter.
                _ if key == REQUEST_FILTER_OPTIONS_KEY => {}
                _ => return Err(InitFromValueError::Internal),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(entries: &[(&str, Value)]) -> Dict {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    }

    fn list(items: &[&str]) -> Value {
        Value::List(
            items
                .iter()
                .map(|item| Value::String((*item).to_owned()))
                .collect(),
        )
    }

    #[test]
    fn default_filter_has_unset_ids() {
        let filter = WebRequestParsedFilter::default();
        assert_eq!(-1, filter.tab_id);
        assert_eq!(-1, filter.window_id);
        assert!(filter.types.is_empty());
        assert!(filter.urls.is_empty());
    }

    #[test]
    fn reads_urls_types_and_ids() {
        let value = dict(&[
            ("urls", list(&["http://example.com/*"])),
            ("types", list(&["main_frame"])),
            ("tabId", Value::Int(5)),
            ("windowId", Value::Int(7)),
            ("_options", Value::String("ignored".to_owned())),
        ]);
        let mut filter = WebRequestParsedFilter::new();
        assert_eq!(Ok(()), filter.init_from_value(&value));
        assert!(!filter.urls.is_empty());
        assert_eq!(vec![WebRequestResourceType::MainFrame], filter.types);
        assert_eq!(5, filter.tab_id);
        assert_eq!(7, filter.window_id);
    }

    #[test]
    fn missing_urls_key_is_internal_error() {
        let value = dict(&[("tabId", Value::Int(5))]);
        let mut filter = WebRequestParsedFilter::new();
        assert_eq!(
            Err(InitFromValueError::Internal),
            filter.init_from_value(&value)
        );
    }

    #[test]
    fn invalid_url_gives_user_message() {
        let value = dict(&[("urls", list(&["bad"]))]);
        let mut filter = WebRequestParsedFilter::new();
        assert_eq!(
            Err(InitFromValueError::User(
                "'bad' is not a valid URL pattern.".to_owned()
            )),
            filter.init_from_value(&value)
        );
    }

    #[test]
    fn empty_url_gives_user_message_with_empty_pattern() {
        let value = dict(&[("urls", list(&[""]))]);
        let mut filter = WebRequestParsedFilter::new();
        assert_eq!(
            Err(InitFromValueError::User(
                "'' is not a valid URL pattern.".to_owned()
            )),
            filter.init_from_value(&value)
        );
    }

    #[test]
    fn unknown_key_and_wrong_types_are_internal_errors() {
        let mut filter = WebRequestParsedFilter::new();
        let unknown = dict(&[("urls", list(&[])), ("other", Value::Int(1))]);
        assert_eq!(
            Err(InitFromValueError::Internal),
            filter.init_from_value(&unknown)
        );

        let bad_type = dict(&[("urls", list(&[])), ("types", list(&["not_a_type"]))]);
        assert_eq!(
            Err(InitFromValueError::Internal),
            filter.init_from_value(&bad_type)
        );

        let bad_tab = dict(&[
            ("urls", list(&[])),
            ("tabId", Value::String("5".to_owned())),
        ]);
        assert_eq!(
            Err(InitFromValueError::Internal),
            filter.init_from_value(&bad_tab)
        );
    }
}
