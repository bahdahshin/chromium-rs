// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/actions/actions_util.{h,cc}`.

use ui_gfx_s9::text_utils::remove_accelerator;

/// `chrome::CleanTextOptions`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanTextOptions {
    Ellipses = 1 << 0,
    Mnemonic = 1 << 1,
    All = (1 << 0) | (1 << 1),
}

fn has_option(options: CleanTextOptions, option: CleanTextOptions) -> bool {
    (options as u32 & option as u32) != 0
}

/// `chrome::GetCleanText`: strips accelerators (e.g., "&") and/or ellipsis (e.g.,
/// "..." or "\u{2026}") from a string based on `options`, suitable for text and
/// tooltips in ActionItems. The string is UTF-16, as `std::u16string` is.
pub fn get_clean_text(mut string: Vec<u16>, options: CleanTextOptions) -> Vec<u16> {
    if has_option(options, CleanTextOptions::Ellipses) {
        let ellipsis_unicode: Vec<u16> = "\u{2026}".encode_utf16().collect();
        let ellipsis_text: Vec<u16> = "...".encode_utf16().collect();
        let remove_ellipsis = |string: &mut Vec<u16>, ellipsis: &[u16]| {
            if let Some(pos) = find_subsequence(string, ellipsis) {
                string.truncate(pos);
            }
        };
        remove_ellipsis(&mut string, &ellipsis_unicode);
        remove_ellipsis(&mut string, &ellipsis_text);
    }
    if has_option(options, CleanTextOptions::Mnemonic) {
        string = remove_accelerator(&string);
    }
    string
}

/// `std::u16string::find`: the position of the first occurrence of `needle`.
fn find_subsequence(haystack: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
