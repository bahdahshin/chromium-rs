// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/accelerators/menu_label_accelerator_util_linux.{h,cc}`.
//!
//! Labels are byte strings (`std::string` in C++), so they are `&[u8]` and
//! `Vec<u8>` here, and are never decoded as text.

/// Replaces every ampersand in `label` with `target`, except ampersands in a
/// pair, which become a single ampersand. Each underscore becomes two
/// underscores, as GTK needs.
fn convert_ampersands_to(label: &[u8], target: &[u8]) -> Vec<u8> {
    let mut ret = Vec::with_capacity(label.len() * 2);
    let mut i = 0;
    while i < label.len() {
        match label[i] {
            b'_' => {
                ret.push(b'_');
                ret.push(b'_');
            }
            b'&' => {
                if i + 1 < label.len() && label[i + 1] == b'&' {
                    ret.push(b'&');
                    i += 1;
                } else {
                    ret.extend_from_slice(target);
                }
            }
            c => ret.push(c),
        }
        i += 1;
    }
    ret
}

/// Changes the Windows accelerator style to the GTK style, where GTK uses `_`
/// for accelerators and Windows uses `&`, with `&&` as an escape for `&`.
pub fn convert_accelerators_from_windows_style(label: &[u8]) -> Vec<u8> {
    convert_ampersands_to(label, b"_")
}

/// Removes the `&` accelerators from a Windows label.
pub fn remove_windows_style_accelerators(label: &[u8]) -> Vec<u8> {
    convert_ampersands_to(label, b"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_accelerators_cases() {
        let cases: [(&[u8], &[u8]); 7] = [
            (b"", b""),
            (b"nothing", b"nothing"),
            (b"foo &bar", b"foo _bar"),
            (b"foo &&bar", b"foo &bar"),
            (b"foo &&&bar", b"foo &_bar"),
            (b"&foo &&bar", b"_foo &bar"),
            (b"&foo &bar", b"_foo _bar"),
        ];
        for (input, output) in cases {
            assert_eq!(output, convert_accelerators_from_windows_style(input));
        }
    }

    #[test]
    fn remove_accelerators_cases() {
        let cases: [(&[u8], &[u8]); 7] = [
            (b"", b""),
            (b"nothing", b"nothing"),
            (b"foo &bar", b"foo bar"),
            (b"foo &&bar", b"foo &bar"),
            (b"foo &&&bar", b"foo &bar"),
            (b"&foo &&bar", b"foo &bar"),
            (b"&foo &bar", b"foo bar"),
        ];
        for (input, output) in cases {
            assert_eq!(output, remove_windows_style_accelerators(input));
        }
    }

    #[test]
    fn underscores_are_doubled_and_bytes_are_kept() {
        // Underscores are doubled in both functions. A byte that is not UTF-8
        // is copied unchanged.
        assert_eq!(
            b"a__b__\xff".to_vec(),
            convert_accelerators_from_windows_style(b"a_b_\xff")
        );
        assert_eq!(b"a__b".to_vec(), remove_windows_style_accelerators(b"a_b"));
    }
}
