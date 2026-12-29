// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/common/scheme_logger.{h,cc}`.

use chromium_base::metrics::Histograms;
use url_4::url_constants::{
    ABOUT_SCHEME, BLOB_SCHEME, CONTENT_ID_SCHEME, CONTENT_SCHEME, DATA_SCHEME, FILE_SCHEME,
    FILE_SYSTEM_SCHEME, FTP_SCHEME, HTTPS_SCHEME, HTTP_SCHEME, JAVASCRIPT_SCHEME, MAILTO_SCHEME,
    TEL_SCHEME, URN_SCHEME, UUID_IN_PACKAGE_SCHEME, WEBCAL_SCHEME, WSS_SCHEME, WS_SCHEME,
};
use url_s2::gurl::GURL;

/// Non-comprehensive list of URL schemes found mentioned throughout the
/// codebase. More can be added if useful. The values are persisted to logs, so
/// they must not be renumbered and must not be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum UrlScheme {
    Unknown = 0,
    About = 1,
    Blob = 2,
    Content = 3,
    Cid = 4,
    Data = 5,
    File = 6,
    FileSystem = 7,
    Ftp = 8,
    Http = 9,
    Https = 10,
    Javascript = 11,
    MailTo = 12,
    // 13 was kQuicTransport_Obsoleted.
    Tel = 14,
    Urn = 15,
    UuidInPackage = 16,
    Webcal = 17,
    Ws = 18,
    Wss = 19,
    IsolatedApp = 20,
    ChromeNative = 21,
    ChromeSearch = 22,
    DevTools = 23,
    ChromeError = 24,
    Chrome = 25,
    ChromeUntrusted = 26,
    // 27 was kChromeGuest_Obsolete.
    ViewSource = 28,
    ExternalFile = 29,
    AndroidApp = 30,
    GoogleChrome = 31,
    AndroidWebviewVideoPoster = 32,
    ChromeDistiller = 33,
    ChromeExtension = 34,
}

/// `UrlScheme::kMaxValue`.
pub const URL_SCHEME_MAX_VALUE: UrlScheme = UrlScheme::ChromeExtension;

/// The schemes that are logged, with their values.
const SCHEME_OPTIONS: &[(&str, UrlScheme)] = &[
    // From url/url_constants.cc
    (ABOUT_SCHEME, UrlScheme::About),
    (BLOB_SCHEME, UrlScheme::Blob),
    (CONTENT_SCHEME, UrlScheme::Content),
    (CONTENT_ID_SCHEME, UrlScheme::Cid),
    (DATA_SCHEME, UrlScheme::Data),
    (FILE_SCHEME, UrlScheme::File),
    (FILE_SYSTEM_SCHEME, UrlScheme::FileSystem),
    (FTP_SCHEME, UrlScheme::Ftp),
    (HTTP_SCHEME, UrlScheme::Http),
    (HTTPS_SCHEME, UrlScheme::Https),
    (JAVASCRIPT_SCHEME, UrlScheme::Javascript),
    (MAILTO_SCHEME, UrlScheme::MailTo),
    (TEL_SCHEME, UrlScheme::Tel),
    (URN_SCHEME, UrlScheme::Urn),
    (UUID_IN_PACKAGE_SCHEME, UrlScheme::UuidInPackage),
    (WEBCAL_SCHEME, UrlScheme::Webcal),
    (WS_SCHEME, UrlScheme::Ws),
    (WSS_SCHEME, UrlScheme::Wss),
    // From chrome/common/url_constants.cc
    ("isolated-app", UrlScheme::IsolatedApp),
    ("chrome-native", UrlScheme::ChromeNative),
    ("chrome-search", UrlScheme::ChromeSearch),
    // From content/public/common/url_constants.cc
    ("devtools", UrlScheme::DevTools),
    ("chrome-error", UrlScheme::ChromeError),
    ("chrome", UrlScheme::Chrome),
    ("chrome-untrusted", UrlScheme::ChromeUntrusted),
    ("view-source", UrlScheme::ViewSource),
    ("externalfile", UrlScheme::ExternalFile),
    ("android-app", UrlScheme::AndroidApp),
    ("googlechrome", UrlScheme::GoogleChrome),
    // From android_webview/common/url_constants.cc
    (
        "android-webview-video-poster",
        UrlScheme::AndroidWebviewVideoPoster,
    ),
    // From components/web_distiller/core/url_constants.cc
    ("chrome-distiller", UrlScheme::ChromeDistiller),
    // From extensions/common/constants.cc
    ("chrome-extension", UrlScheme::ChromeExtension),
];

/// Returns the [`UrlScheme`] of a scheme, or [`UrlScheme::Unknown`] if the
/// scheme is not in the list. The scheme is compared as bytes, so a scheme that
/// is not UTF-8 is unknown.
pub fn scheme_of(scheme: &[u8]) -> UrlScheme {
    SCHEME_OPTIONS
        .iter()
        .find(|(name, _)| name.as_bytes() == scheme)
        .map_or(UrlScheme::Unknown, |(_, value)| *value)
}

/// Logs the scheme of `url` to the `enum_histogram_name` histogram. If the
/// scheme is not found in the hard-coded list of schemes, it logs unknown.
pub fn log_scheme(url: &GURL, enum_histogram_name: &str, histograms: &Histograms) {
    histograms.record(enum_histogram_name, scheme_of(url.scheme()) as i64);
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn test_log_scheme() {
        let cases: &[(&str, UrlScheme)] = &[
            ("about:blank", UrlScheme::About),
            ("BLOB://foo/", UrlScheme::Blob),
            ("content://test/content/", UrlScheme::Content),
            ("cid://test/cid/", UrlScheme::Cid),
            ("data://test/data/", UrlScheme::Data),
            ("file://test/file/", UrlScheme::File),
            ("filesystem://test/filesystem/", UrlScheme::FileSystem),
            ("ftp://test/ftp/", UrlScheme::Ftp),
            ("http://www.google.com/", UrlScheme::Http),
            ("https://www.google.com/", UrlScheme::Https),
            ("javascript:undefined", UrlScheme::Javascript),
            ("mailto:nobody", UrlScheme::MailTo),
            ("tel:123456789", UrlScheme::Tel),
            ("urn:foo", UrlScheme::Urn),
            ("uuid-in-package:foo", UrlScheme::UuidInPackage),
            ("webcal:foo", UrlScheme::Webcal),
            ("ws://foo/", UrlScheme::Ws),
            ("wss://foo/", UrlScheme::Wss),
            ("isolated-app:foo", UrlScheme::IsolatedApp),
            ("chrome-native:foo", UrlScheme::ChromeNative),
            ("chrome-search:foo", UrlScheme::ChromeSearch),
            ("devtools://devtools", UrlScheme::DevTools),
            ("chrome-error://", UrlScheme::ChromeError),
            ("chrome://settings", UrlScheme::Chrome),
            ("chrome-untrusted://", UrlScheme::ChromeUntrusted),
            ("view-source:foo/", UrlScheme::ViewSource),
            ("externalfile:foo/", UrlScheme::ExternalFile),
            ("android-app:foo/", UrlScheme::AndroidApp),
            ("googlechrome:foo/", UrlScheme::GoogleChrome),
            (
                "android-webview-video-poster:foo/",
                UrlScheme::AndroidWebviewVideoPoster,
            ),
            ("chrome-distiller:foo/", UrlScheme::ChromeDistiller),
            ("chrome-extension://foo", UrlScheme::ChromeExtension),
            ("something-else:foo", UrlScheme::Unknown),
            ("something-else://foo", UrlScheme::Unknown),
        ];
        for (spec, expected) in cases {
            let histograms = Histograms::default();
            log_scheme(&gurl(spec), "DummyHistogram", &histograms);
            // ExpectUniqueSample: one sample, with the expected value.
            assert_eq!(
                histograms.samples("DummyHistogram"),
                vec![*expected as i64],
                "{spec}"
            );
        }
    }

    #[test]
    fn max_value_is_last_scheme() {
        assert_eq!(URL_SCHEME_MAX_VALUE as i32, 34);
    }
}
