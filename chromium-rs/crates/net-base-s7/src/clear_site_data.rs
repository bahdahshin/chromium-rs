// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/clear_site_data.{h,cc}`.

/// `kClearSiteDataHeader`: the name of the response header.
pub const CLEAR_SITE_DATA_HEADER: &str = "Clear-Site-Data";
/// `kDatatypeWildcard`.
pub const DATATYPE_WILDCARD: &str = "\"*\"";
/// `kDatatypeCookies`.
pub const DATATYPE_COOKIES: &str = "\"cookies\"";
/// `kDatatypeStorage`.
pub const DATATYPE_STORAGE: &str = "\"storage\"";
/// `kDatatypeStorageBucketPrefix`.
pub const DATATYPE_STORAGE_BUCKET_PREFIX: &str = "\"storage:";
/// `kDatatypeStorageBucketSuffix`.
pub const DATATYPE_STORAGE_BUCKET_SUFFIX: &str = "\"";
/// `kDatatypeCache`.
pub const DATATYPE_CACHE: &str = "\"cache\"";
/// `kDatatypeClientHints`.
pub const DATATYPE_CLIENT_HINTS: &str = "\"clientHints\"";
/// `kDatatypePrefetchCache`.
pub const DATATYPE_PREFETCH_CACHE: &str = "\"prefetchCache\"";
/// `kDatatypePrerenderCache`.
pub const DATATYPE_PRERENDER_CACHE: &str = "\"prerenderCache\"";

/// `ClearSiteDataHeaderContents`: splits the header at commas. Each part has
/// its ASCII whitespace trimmed, and empty parts are dropped.
pub fn clear_site_data_header_contents(header: &str) -> Vec<String> {
    header
        .split(',')
        .map(chromium_base::strings::trim_ascii_whitespace)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_have_the_cpp_values() {
        assert_eq!(CLEAR_SITE_DATA_HEADER, "Clear-Site-Data");
        assert_eq!(DATATYPE_WILDCARD, "\"*\"");
        assert_eq!(DATATYPE_STORAGE_BUCKET_PREFIX, "\"storage:");
        assert_eq!(DATATYPE_STORAGE_BUCKET_SUFFIX, "\"");
        assert_eq!(DATATYPE_CLIENT_HINTS, "\"clientHints\"");
        assert_eq!(DATATYPE_PREFETCH_CACHE, "\"prefetchCache\"");
        assert_eq!(DATATYPE_PRERENDER_CACHE, "\"prerenderCache\"");
    }

    #[test]
    fn header_contents_are_trimmed_and_non_empty() {
        assert_eq!(
            clear_site_data_header_contents("\"cache\" ,  \"cookies\",,\t\"storage\" "),
            vec!["\"cache\"", "\"cookies\"", "\"storage\""]
        );
        assert!(clear_site_data_header_contents("").is_empty());
        assert!(clear_site_data_header_contents(" , ,").is_empty());
    }

    #[test]
    fn vertical_tab_is_trimmed() {
        assert_eq!(
            clear_site_data_header_contents("\x0B\"*\"\x0B"),
            vec!["\"*\""]
        );
    }
}
