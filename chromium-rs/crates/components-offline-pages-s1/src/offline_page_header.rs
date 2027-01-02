// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/request_header/offline_page_header.h` and
//! `offline_page_header.cc`.
//!
//! The header value comes from the network, so it is kept as bytes: the `id`
//! and the returned header strings are `Vec<u8>`.

use chromium_base::strings::{base64_decode, base64_encode};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `kOfflinePageHeader`: the name of the request header.
pub const OFFLINE_PAGE_HEADER: &str = "X-Chrome-offline";
/// `kOfflinePageHeaderPersistKey`.
pub const OFFLINE_PAGE_HEADER_PERSIST_KEY: &str = "persist";
/// `kOfflinePageHeaderReasonKey`.
pub const OFFLINE_PAGE_HEADER_REASON_KEY: &str = "reason";
/// `kOfflinePageHeaderReasonValueDueToNetError`.
pub const OFFLINE_PAGE_HEADER_REASON_VALUE_DUE_TO_NET_ERROR: &str = "error";
/// `kOfflinePageHeaderReasonValueFromDownload`.
pub const OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_DOWNLOAD: &str = "download";
/// `kOfflinePageHeaderReasonValueReload`.
pub const OFFLINE_PAGE_HEADER_REASON_VALUE_RELOAD: &str = "reload";
/// `kOfflinePageHeaderReasonValueFromNotification`.
pub const OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_NOTIFICATION: &str = "notification";
/// `kOfflinePageHeadeReasonValueFromProgressBar`.
pub const OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_PROGRESS_BAR: &str = "progress_bar";
/// `kOfflinePageHeadeReasonValueFromSuggestion`.
pub const OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_SUGGESTION: &str = "suggestion";
/// `kOfflinePageHeaderNetErrorSuggestion`.
pub const OFFLINE_PAGE_HEADER_NET_ERROR_SUGGESTION: &str = "net_error_suggestion";
/// `kOfflinePageHeaderReasonFileUrlIntent`.
pub const OFFLINE_PAGE_HEADER_REASON_FILE_URL_INTENT: &str = "file_url_intent";
/// `kOfflinePageHeaderReasonContentUrlIntent`.
pub const OFFLINE_PAGE_HEADER_REASON_CONTENT_URL_INTENT: &str = "content_url_intent";
/// `kOfflinePageHeaderIDKey`.
pub const OFFLINE_PAGE_HEADER_ID_KEY: &str = "id";
/// `kOfflinePageHeaderIntentUrlKey`.
pub const OFFLINE_PAGE_HEADER_INTENT_URL_KEY: &str = "intent_url";

/// `OfflinePageHeader::Reason`: why the offline page is loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reason {
    #[default]
    None,
    NetError,
    Download,
    Reload,
    Notification,
    FileUrlIntent,
    ContentUrlIntent,
    ProgressBar,
    Suggestion,
    NetErrorSuggestion,
}

/// `OfflinePageHeader`.
#[derive(Clone, Debug, Default)]
pub struct OfflinePageHeader {
    /// Set if parsing a request header value failed. For testing only.
    pub did_fail_parsing_for_test: bool,
    /// Flag to indicate if the header should be persisted across session
    /// restore.
    pub need_to_persist: bool,
    /// Describes the reason to load offline page.
    pub reason: Reason,
    /// The offline ID of the page to load.
    pub id: Vec<u8>,
    /// The URL of the intent that may trigger loading the offline page
    /// (Android only).
    pub intent_url: GURL,
}

/// `ReasonToString`.
///
/// # Panics
///
/// Panics on `Reason::None`, which the C++ `NOTREACHED()`s on.
fn reason_to_string(reason: Reason) -> &'static str {
    match reason {
        Reason::NetError => OFFLINE_PAGE_HEADER_REASON_VALUE_DUE_TO_NET_ERROR,
        Reason::Download => OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_DOWNLOAD,
        Reason::Reload => OFFLINE_PAGE_HEADER_REASON_VALUE_RELOAD,
        Reason::Notification => OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_NOTIFICATION,
        Reason::FileUrlIntent => OFFLINE_PAGE_HEADER_REASON_FILE_URL_INTENT,
        Reason::ContentUrlIntent => OFFLINE_PAGE_HEADER_REASON_CONTENT_URL_INTENT,
        Reason::ProgressBar => OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_PROGRESS_BAR,
        Reason::Suggestion => OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_SUGGESTION,
        Reason::NetErrorSuggestion => OFFLINE_PAGE_HEADER_NET_ERROR_SUGGESTION,
        Reason::None => unreachable!("ReasonToString is not called for Reason::NONE"),
    }
}

/// `ParseOfflineHeaderValue`: fills the given fields as it goes, so that the
/// fields read before a failure keep their values, as in C++.
fn parse_offline_header_value(
    header_value: &[u8],
    need_to_persist: &mut bool,
    reason: &mut Reason,
    id: &mut Vec<u8>,
    intent_url: &mut GURL,
) -> bool {
    // If the offline header is not present, treat it as not parsed successfully.
    if header_value.is_empty() {
        return false;
    }
    // The tokens are separated by ", " (a comma or a space). Empty tokens are
    // skipped, as base::StringTokenizer does.
    let mut token_found = false;
    for pair in header_value
        .split(|&byte| byte == b' ' || byte == b',')
        .filter(|token| !token.is_empty())
    {
        token_found = true;
        let Some(pos) = pair.iter().position(|&byte| byte == b'=') else {
            return false;
        };
        let (key_bytes, value_with_equal) = pair.split_at(pos);
        let value = value_with_equal.get(1..).unwrap_or_default();
        let key = key_bytes.to_ascii_lowercase();
        let lower_value = value.to_ascii_lowercase();
        match key.as_slice() {
            key if key == OFFLINE_PAGE_HEADER_PERSIST_KEY.as_bytes() => {
                match lower_value.as_slice() {
                    b"1" => *need_to_persist = true,
                    b"0" => *need_to_persist = false,
                    _ => return false,
                }
            }
            key if key == OFFLINE_PAGE_HEADER_REASON_KEY.as_bytes() => {
                *reason = match lower_value.as_slice() {
                    v if v == OFFLINE_PAGE_HEADER_REASON_VALUE_DUE_TO_NET_ERROR.as_bytes() => {
                        Reason::NetError
                    }
                    v if v == OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_DOWNLOAD.as_bytes() => {
                        Reason::Download
                    }
                    v if v == OFFLINE_PAGE_HEADER_REASON_VALUE_RELOAD.as_bytes() => Reason::Reload,
                    v if v == OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_NOTIFICATION.as_bytes() => {
                        Reason::Notification
                    }
                    v if v == OFFLINE_PAGE_HEADER_REASON_FILE_URL_INTENT.as_bytes() => {
                        Reason::FileUrlIntent
                    }
                    v if v == OFFLINE_PAGE_HEADER_REASON_CONTENT_URL_INTENT.as_bytes() => {
                        Reason::ContentUrlIntent
                    }
                    v if v == OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_PROGRESS_BAR.as_bytes() => {
                        Reason::ProgressBar
                    }
                    v if v == OFFLINE_PAGE_HEADER_REASON_VALUE_FROM_SUGGESTION.as_bytes() => {
                        Reason::Suggestion
                    }
                    v if v == OFFLINE_PAGE_HEADER_NET_ERROR_SUGGESTION.as_bytes() => {
                        Reason::NetErrorSuggestion
                    }
                    _ => return false,
                };
            }
            key if key == OFFLINE_PAGE_HEADER_ID_KEY.as_bytes() => {
                *id = value.to_vec();
            }
            key if key == OFFLINE_PAGE_HEADER_INTENT_URL_KEY.as_bytes() => {
                // The decoding fails on any byte that is not base64, so text
                // that is not UTF-8 fails as it does in C++.
                let Some(decoded) = std::str::from_utf8(value).ok().and_then(base64_decode) else {
                    return false;
                };
                let url = GURL::from_bytes(&Url::default(), &decoded);
                if !url.is_valid() {
                    return false;
                }
                *intent_url = url;
            }
            _ => return false,
        }
    }
    token_found
}

impl OfflinePageHeader {
    /// `OfflinePageHeader(header_value)`. The fields are cleared if the
    /// parsing failed.
    pub fn new(header_value: &[u8]) -> Self {
        let mut header = Self::default();
        if !header.parse(header_value) {
            header.did_fail_parsing_for_test = true;
            header.clear();
        }
        header
    }

    fn parse(&mut self, header_value: &[u8]) -> bool {
        parse_offline_header_value(
            header_value,
            &mut self.need_to_persist,
            &mut self.reason,
            &mut self.id,
            &mut self.intent_url,
        )
    }

    /// `GetCompleteHeaderString()`: the key and the value, or nothing when the
    /// reason is not set.
    pub fn get_complete_header_string(&self) -> Vec<u8> {
        let key = self.get_header_key_string();
        if key.is_empty() {
            return Vec::new();
        }
        let mut complete = key.as_bytes().to_vec();
        complete.extend_from_slice(b": ");
        complete.extend_from_slice(&self.get_header_value_string());
        complete
    }

    /// `GetHeaderKeyString()`: empty when the reason is not set.
    pub fn get_header_key_string(&self) -> &'static str {
        if self.reason == Reason::None {
            ""
        } else {
            OFFLINE_PAGE_HEADER
        }
    }

    /// `GetHeaderValueString()`: empty when the reason is not set.
    pub fn get_header_value_string(&self) -> Vec<u8> {
        if self.reason == Reason::None {
            return Vec::new();
        }
        let mut value = String::new();
        value.push_str(OFFLINE_PAGE_HEADER_PERSIST_KEY);
        value.push('=');
        value.push_str(if self.need_to_persist { "1" } else { "0" });
        value.push(' ');
        value.push_str(OFFLINE_PAGE_HEADER_REASON_KEY);
        value.push('=');
        value.push_str(reason_to_string(self.reason));
        let mut bytes = value.into_bytes();
        if !self.id.is_empty() {
            bytes.push(b' ');
            bytes.extend_from_slice(OFFLINE_PAGE_HEADER_ID_KEY.as_bytes());
            bytes.push(b'=');
            bytes.extend_from_slice(&self.id);
        }
        // The intent URL is base64-encoded, because a content:// URL can hold
        // any characters in its path, such as a space, a quote or a backslash.
        if !self.intent_url.is_empty() {
            bytes.push(b' ');
            bytes.extend_from_slice(OFFLINE_PAGE_HEADER_INTENT_URL_KEY.as_bytes());
            bytes.push(b'=');
            bytes.extend_from_slice(base64_encode(self.intent_url.spec()).as_bytes());
        }
        bytes
    }

    /// `Clear()`. The intent URL is not cleared, as in C++.
    pub fn clear(&mut self) {
        self.reason = Reason::None;
        self.need_to_persist = false;
        self.id.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64(text: &str) -> String {
        base64_encode(text.as_bytes())
    }

    /// Parses `value` and returns (parsed, need_to_persist, reason, id, intent_url).
    fn parse(value: &str) -> (bool, bool, Reason, Vec<u8>, GURL) {
        let header = OfflinePageHeader::new(value.as_bytes());
        (
            !header.did_fail_parsing_for_test,
            header.need_to_persist,
            header.reason,
            header.id,
            header.intent_url,
        )
    }

    #[test]
    fn parse_unstructured_data_fails() {
        for value in ["", "   ", " , ", "reason", "a b c", "a=b", "persist=aa"] {
            assert!(!parse(value).0, "{value:?} should fail");
        }
        let (ok, persist, reason, id, intent) = parse("persist=1");
        assert!(ok && persist);
        assert_eq!(reason, Reason::None);
        assert!(id.is_empty());
        assert!(intent.is_empty());
        let (ok, persist, ..) = parse("persist=0");
        assert!(ok && !persist);
    }

    #[test]
    fn parse_reason_field() {
        assert!(!parse("reason=foo").0);
        let cases = [
            ("reason=error", Reason::NetError),
            ("reason=download", Reason::Download),
            ("reason=reload", Reason::Reload),
            ("reason=notification", Reason::Notification),
            ("reason=file_url_intent", Reason::FileUrlIntent),
            ("reason=content_url_intent", Reason::ContentUrlIntent),
            ("reason=net_error_suggestion", Reason::NetErrorSuggestion),
        ];
        for (value, expected) in cases {
            let (ok, persist, reason, id, intent) = parse(value);
            assert!(ok, "{value}");
            assert!(!persist);
            assert_eq!(reason, expected, "{value}");
            assert!(id.is_empty());
            assert!(intent.is_empty());
        }
    }

    #[test]
    fn parse_id_field() {
        let (ok, persist, reason, id, intent) = parse("id=a1b2");
        assert!(ok && !persist);
        assert_eq!(reason, Reason::None);
        assert_eq!(id, b"a1b2".to_vec());
        assert!(intent.is_empty());
    }

    /// Checks that a parsed intent URL is the only field set.
    fn assert_only_intent_url(value: &str, expected: &GURL) {
        let (ok, persist, reason, id, intent) = parse(value);
        assert!(ok, "{value:?}");
        assert!(!persist, "{value:?}");
        assert_eq!(reason, Reason::None, "{value:?}");
        assert!(id.is_empty(), "{value:?}");
        assert_eq!(&intent, expected, "{value:?}");
    }

    #[test]
    fn parse_intent_url_field() {
        // Not base64.
        assert!(!parse("intent_url=a@#").0);
        // An invalid URL.
        assert!(!parse(&format!("intent_url={}", b64("://foo/bar"))).0);
        // Unsafe characters in a file:// URL are escaped.
        assert_only_intent_url(
            &format!("intent_url={}", b64("file://foo/Bar%20Test")),
            &url_parse_s1::gurl("file://foo/Bar%20Test"),
        );
        // Unsafe characters in a content:// URL are escaped.
        assert_only_intent_url(
            &format!("intent_url={}", b64("content://foo/Bar%20%22'\\Test")),
            &url_parse_s1::gurl("content://foo/Bar%20%22'\\Test"),
        );
        // Unsafe characters in a content:// URL are not escaped by the header
        // parser; the URL parser escapes them.
        assert_only_intent_url(
            &format!("intent_url={}", b64("content://foo/Bar \"'\\Test")),
            &url_parse_s1::gurl("content://foo/Bar \"'\\Test"),
        );
    }

    #[test]
    fn parse_multiple_fields() {
        let value = format!(
            "persist=1 reason=download id=a1b2 intent_url={}",
            b64("content://foo/Bar Test")
        );
        let (ok, persist, reason, id, intent) = parse(&value);
        assert!(ok && persist);
        assert_eq!(reason, Reason::Download);
        assert_eq!(id, b"a1b2".to_vec());
        assert_eq!(intent, url_parse_s1::gurl("content://foo/Bar Test"));
    }

    #[test]
    fn to_empty_string() {
        let header = OfflinePageHeader::default();
        assert!(header.get_complete_header_string().is_empty());
        assert_eq!(header.get_header_key_string(), "");
        assert!(header.get_header_value_string().is_empty());
    }

    #[test]
    fn to_string() {
        let url = "content://foo/Bar \"'\\Test";
        let header = OfflinePageHeader {
            need_to_persist: true,
            reason: Reason::Download,
            id: b"a1b2".to_vec(),
            intent_url: url_parse_s1::gurl(url),
            ..OfflinePageHeader::default()
        };
        let url_spec = "content://foo/Bar%20%22'\\Test";
        assert_eq!(header.intent_url.spec(), url_spec.as_bytes());
        let value = format!(
            "persist=1 reason=download id=a1b2 intent_url={}",
            b64(url_spec)
        );
        assert_eq!(
            header.get_complete_header_string(),
            format!("X-Chrome-offline: {value}").into_bytes()
        );
        assert_eq!(header.get_header_key_string(), "X-Chrome-offline");
        assert_eq!(header.get_header_value_string(), value.into_bytes());
    }
}
