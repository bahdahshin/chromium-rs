// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/search/common/string_util.{h,cc}`.
//!
//! The ids are byte strings, as in C++, so they are `&[u8]` and `Vec<u8>`.

use url_s2::gurl::GURL;

/// Removes the scheme, and a trailing slash, from an id.
pub fn normalize_id(id: &[u8]) -> Vec<u8> {
    // No existing scheme names include the delimiter string "://".
    let mut id = id;
    if let Some(delimiter_index) = find(id, b"://") {
        id = id.get(delimiter_index + 3..).unwrap_or_default();
    }
    if let Some((&b'/', rest)) = id.split_last() {
        id = rest;
    }
    id.to_vec()
}

/// Removes the last `/` and everything after it from an id. An id without a
/// `/` is returned unchanged.
pub fn remove_app_shortcut_label(id: &[u8]) -> Vec<u8> {
    match id.iter().rposition(|&b| b == b'/') {
        Some(delimiter_index) => id.get(..delimiter_index).unwrap_or_default().to_vec(),
        None => id.to_vec(),
    }
}

/// The Drive id of a `docs.google.com` URL: the text between `/d/` and the next
/// slash. `None` for other hosts, and for paths without `/d/`.
pub fn get_drive_id(url: &GURL) -> Option<Vec<u8>> {
    if url.host() != b"docs.google.com" {
        return None;
    }

    // Extract everything between /d/ and the next slash.
    // For example, /presentation/d/abcdefg/edit -> abcdefg.
    let path = url.path();
    let prefix: &[u8] = b"/d/";
    let mut id_start = find(path, prefix)?;
    id_start += prefix.len();

    let rest = path.get(id_start..).unwrap_or_default();
    let id_len = rest.iter().position(|&b| b == b'/').unwrap_or(rest.len());
    Some(rest.get(..id_len).unwrap_or_default().to_vec())
}

/// The position of the first occurrence of `needle` in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use url_parse_s1::gurl;

    use super::*;

    #[test]
    fn normalize_id_test() {
        assert_eq!(
            normalize_id(b"docs.google.com/spreadsheets/d"),
            b"docs.google.com/spreadsheets/d"
        );
        assert_eq!(
            normalize_id(b"other.website.com/spreadsheets/d/"),
            b"other.website.com/spreadsheets/d"
        );
        assert_eq!(
            normalize_id(b"https://other.website.com/spreadsheets/d"),
            b"other.website.com/spreadsheets/d"
        );
        assert_eq!(
            normalize_id(b"https://docs.google.com/presentation/d/"),
            b"docs.google.com/presentation/d"
        );
    }

    #[test]
    fn normalize_id_keeps_non_utf8_bytes() {
        assert_eq!(normalize_id(b"a\xffb/"), b"a\xffb");
    }

    #[test]
    fn remove_app_shortcut_label_test() {
        assert_eq!(
            remove_app_shortcut_label(b"docs.google.com/spreadsheets/d"),
            b"docs.google.com/spreadsheets"
        );
        assert_eq!(remove_app_shortcut_label(b"no-slash"), b"no-slash");
    }

    #[test]
    fn get_drive_id_test() {
        let id1 = get_drive_id(&gurl(
            "https://docs.google.com/presentation/d/\
             1d0ccy4JvDOabMXpztaYfb-85OlUdIVnbYPbpKr1WSJA/edit#slide=id.p",
        ));
        assert_eq!(
            id1.as_deref(),
            Some(&b"1d0ccy4JvDOabMXpztaYfb-85OlUdIVnbYPbpKr1WSJA"[..])
        );

        let id2 = get_drive_id(&gurl(
            "https://docs.google.com/spreadsheets/d/\
             11_Wh9tJrf5Jo1Kvr2A0RX7WBwtmIUBNt-vGpCXCTH9k?eops=0&usp=drive_fs",
        ));
        assert_eq!(
            id2.as_deref(),
            Some(&b"11_Wh9tJrf5Jo1Kvr2A0RX7WBwtmIUBNt-vGpCXCTH9k"[..])
        );

        assert_eq!(
            get_drive_id(&gurl(
                "https://other.website.com/spreadsheets/d/\
                 11_Wh9tJrf5Jo1Kvr2A0RX7WBwtmIUBNt-vGpCXCTH9k?eops=0&usp=drive_fs",
            )),
            None
        );

        assert_eq!(get_drive_id(&gurl("https://docs.google.com/")), None);
    }
}
