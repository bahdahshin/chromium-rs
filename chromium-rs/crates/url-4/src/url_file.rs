// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Windows drive helpers from `url/url_file.h`.
//!
//! The helpers for UNC paths (`DoesBeginUncPath`) exist only in the Windows
//! build in C++. They are not ported.

use crate::url_parse_internal::UrlUnit;

/// ASCII letters only, the same as `base::IsAsciiAlpha`.
fn is_ascii_alpha<T: UrlUnit>(ch: T) -> bool {
    let code = ch.code();
    (u32::from(b'a')..=u32::from(b'z')).contains(&code)
        || (u32::from(b'A')..=u32::from(b'Z')).contains(&code)
}

/// A drive letter can be followed by ':' or '|'. Both are accepted.
pub fn is_windows_drive_separator<T: UrlUnit>(ch: T) -> bool {
    let code = ch.code();
    code == u32::from(b':') || code == u32::from(b'|')
}

/// Returns the smallest offset in `start_offset..=max_offset` where the spec
/// has a drive spec such as "c:" or "c|". Otherwise returns `None`.
///
/// This returns `None` when there is not enough room for two characters, and
/// when `start_offset` is past the spec. `max_offset` is capped so that the
/// drive spec fits. The C++ version fails a CHECK when `start_offset` is
/// greater than `max_offset`. This version returns `None` instead.
pub fn does_contain_windows_drive_spec_until<T: UrlUnit>(
    spec: &[T],
    start_offset: usize,
    max_offset: usize,
) -> Option<usize> {
    let spec_len = spec.len();
    if spec_len < 2 || start_offset > spec_len - 2 {
        return None; // Not enough room.
    }
    let max_offset = max_offset.min(spec_len - 2);
    for offset in start_offset..=max_offset {
        let (Some(&letter), Some(&separator)) = (spec.get(offset), spec.get(offset + 1)) else {
            continue;
        };
        if !is_ascii_alpha(letter) {
            continue; // Not a drive letter.
        }
        if !is_windows_drive_separator(separator) {
            continue; // Not followed by a drive separator.
        }
        return Some(offset);
    }
    None
}

/// True if a drive spec such as "c:" starts at `start_offset`. An offset at or
/// past the end of the spec gives false.
pub fn does_begin_windows_drive_spec<T: UrlUnit>(spec: &[T], start_offset: usize) -> bool {
    does_contain_windows_drive_spec_until(spec, start_offset, start_offset) == Some(start_offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_drive_spec() {
        let spec = b"/c:/x";
        assert_eq!(Some(1), does_contain_windows_drive_spec_until(spec, 0, 4));
        assert!(!does_begin_windows_drive_spec(spec, 0));
        assert!(does_begin_windows_drive_spec(spec, 1));
    }

    #[test]
    fn accepts_pipe_separator_and_rejects_digits() {
        assert!(does_begin_windows_drive_spec(b"z|", 0));
        assert!(!does_begin_windows_drive_spec(b"1:", 0));
        assert!(!does_begin_windows_drive_spec(b"c", 0));
    }

    #[test]
    fn respects_max_offset_and_start_past_end() {
        let spec = b"ab:";
        assert_eq!(None, does_contain_windows_drive_spec_until(spec, 0, 0));
        assert_eq!(Some(1), does_contain_windows_drive_spec_until(spec, 0, 1));
        assert_eq!(None, does_contain_windows_drive_spec_until(spec, 5, 5));
        assert!(!does_begin_windows_drive_spec(spec, 5));
    }
}
