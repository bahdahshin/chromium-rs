// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Inline helpers from `url/url_parse_internal.h`.
//!
//! The helpers are written in the `url-4` crate, which is generic over the
//! byte and UTF-16 unit types. These functions keep the C++ names, and forward
//! to it.

use url_4::url_parse_internal::UrlUnit;

/// True for `/` and `\`, the two separators of special URLs.
pub fn is_slash_or_backslash<T: UrlUnit>(ch: T) -> bool {
    url_4::url_parse_internal::is_slash_or_backslash(ch)
}

/// True for the characters that are trimmed from the ends of a URL: controls
/// and space.
pub fn should_trim_from_url<T: UrlUnit>(ch: T) -> bool {
    url_4::url_parse_internal::should_trim_from_url(ch)
}

/// `TrimUrl`: the range of `spec` that is left after trimming the ends. The
/// end is only trimmed when `trim_path_end` is set.
pub fn trim_url<T: UrlUnit>(spec: &[T], trim_path_end: bool) -> (usize, usize) {
    url_4::url_parse_internal::trim_url(spec, trim_path_end)
}

/// Counts the consecutive `/` or `\` that start at `begin_offset`.
pub fn count_consecutive_slashes_or_backslashes<T: UrlUnit>(
    str: &[T],
    begin_offset: usize,
) -> usize {
    url_4::url_parse_internal::count_consecutive_slashes_or_backslashes(str, begin_offset)
}

/// True for `/`.
pub fn is_slash<T: UrlUnit>(ch: T) -> bool {
    url_4::url_parse_internal::is_slash(ch)
}

/// Counts the consecutive `/` that start at `begin_offset`.
pub fn count_consecutive_slashes<T: UrlUnit>(str: &[T], begin_offset: usize) -> usize {
    url_4::url_parse_internal::count_consecutive_slashes(str, begin_offset)
}
