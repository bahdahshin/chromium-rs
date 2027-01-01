// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/pref_names_util.h` and `pref_names_util.cc`.
//!
//! The C++ strings may hold any bytes, so the pref path is `&[u8]` and the
//! outputs are `Vec<u8>`.

/// `pref_names_util::kWebKitFontPrefPrefix`.
pub const WEBKIT_FONT_PREF_PREFIX: &[u8] = b"webkit.webprefs.fonts.";

/// `ParseFontNamePrefPath`: splits `webkit.webprefs.fonts.<generic family>.<script>`
/// into its generic family and script. Returns false when the path does not
/// have that form. A null output (`None`) is not written.
pub fn parse_font_name_pref_path(
    pref_path: &[u8],
    generic_family: Option<&mut Vec<u8>>,
    script: Option<&mut Vec<u8>>,
) -> bool {
    if !pref_path.starts_with(WEBKIT_FONT_PREF_PREFIX) {
        return false;
    }
    let start = WEBKIT_FONT_PREF_PREFIX.len();
    let rest = match pref_path.get(start..) {
        Some(rest) => rest,
        None => return false,
    };
    let pos = match rest.iter().position(|&byte| byte == b'.') {
        Some(pos) => start + pos,
        None => return false,
    };
    if pos + 1 == pref_path.len() {
        return false;
    }
    if let Some(generic_family) = generic_family {
        *generic_family = pref_path[start..pos].to_vec();
    }
    if let Some(script) = script {
        *script = pref_path[pos + 1..].to_vec();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expect_no_parse(path: &[u8]) {
        assert!(!parse_font_name_pref_path(path, None, None));
    }

    fn expect_parse(path: &[u8], expected_generic_family: &[u8], expected_script: &[u8]) {
        let mut generic_family = Vec::new();
        let mut script = Vec::new();
        assert!(parse_font_name_pref_path(
            path,
            Some(&mut generic_family),
            Some(&mut script)
        ));
        assert_eq!(expected_generic_family, generic_family.as_slice());
        assert_eq!(expected_script, script.as_slice());
    }

    #[test]
    fn basic() {
        expect_no_parse(b"");
        expect_no_parse(b".");
        expect_no_parse(b".....");
        expect_no_parse(b"webkit.webprefs.fonts.");
        expect_no_parse(b"webkit.webprefs.fonts..");
        expect_no_parse(b"webkit.webprefs.fontsfoobar.standard.Hrkt");
        expect_no_parse(b"foobar.webprefs.fonts.standard.Hrkt");
        expect_parse(b"webkit.webprefs.fonts.standard.Hrkt", b"standard", b"Hrkt");
        expect_parse(
            b"webkit.webprefs.fonts.standard.Hrkt.",
            b"standard",
            b"Hrkt.",
        );
        expect_parse(
            b"webkit.webprefs.fonts.standard.Hrkt.Foobar",
            b"standard",
            b"Hrkt.Foobar",
        );
        // The parsed family and script for these inputs are not important, but
        // the parse must do something reasonable.
        expect_parse(b"webkit.webprefs.fonts...", b"", b".");
        expect_parse(b"webkit.webprefs.fonts....", b"", b"..");
        // Null output parameters are allowed.
        assert!(parse_font_name_pref_path(
            b"webkit.webprefs.fonts.standard.Hrkt",
            None,
            None
        ));
    }

    #[test]
    fn non_utf8_bytes_are_kept() {
        expect_parse(b"webkit.webprefs.fonts.\xff.\xfe", b"\xff", b"\xfe");
    }
}
