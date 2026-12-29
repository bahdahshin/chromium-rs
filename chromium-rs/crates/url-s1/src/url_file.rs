// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for Windows drive letters and UNC paths from `url/url_file.h`.
//!
//! The drive letter helpers are written in the `url-4` crate. They are wrapped
//! here under the C++ names. `DoesBeginUncPath` is in the Windows build only in
//! C++, but its logic is plain, so it is ported here.

use url_4::url_parse_internal::UrlUnit;

use crate::url_parse_internal::is_slash_or_backslash;

/// True for `:` and `|`, which can follow a drive letter.
pub fn is_windows_drive_separator<T: UrlUnit>(ch: T) -> bool {
    url_4::url_file::is_windows_drive_separator(ch)
}

/// `DoesContainWindowsDriveSpecUntil`: the offset of the first drive spec
/// (such as `c:`) that starts in `start_offset..=max_offset`, or `None`.
pub fn does_contain_windows_drive_spec_until<T: UrlUnit>(
    spec: &[T],
    start_offset: usize,
    max_offset: usize,
) -> Option<usize> {
    url_4::url_file::does_contain_windows_drive_spec_until(spec, start_offset, max_offset)
}

/// True when a drive spec starts exactly at `start_offset`.
pub fn does_begin_windows_drive_spec<T: UrlUnit>(spec: &[T], start_offset: usize) -> bool {
    url_4::url_file::does_begin_windows_drive_spec(spec, start_offset)
}

/// `DoesBeginUncPath`: true when `text` has two slashes at `start_offset`. With
/// `strict_slashes`, they must both be backslashes.
pub fn does_begin_unc_path<T: UrlUnit>(
    text: &[T],
    start_offset: usize,
    strict_slashes: bool,
) -> bool {
    if start_offset >= text.len() || text.len() - start_offset < 2 {
        return false;
    }
    let (Some(&ch0), Some(&ch1)) = (text.get(start_offset), text.get(start_offset + 1)) else {
        return false;
    };
    if strict_slashes {
        return ch0.code() == u32::from(b'\\') && ch1.code() == u32::from(b'\\');
    }
    is_slash_or_backslash(ch0) && is_slash_or_backslash(ch1)
}
