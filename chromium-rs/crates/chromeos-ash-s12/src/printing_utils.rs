// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/printing_utils.{h,cc}`, for Linux and ChromeOS.
//!
//! Differences from the C++:
//! - The document title is UTF-8 here, and C++ uses `std::u16string`. UTF-16
//!   can hold an unpaired surrogate, which UTF-8 cannot, so the title must be
//!   valid text.
//! - `base::i18n::ReplaceIllegalCharacters` and `gfx::ElideString` are in no
//!   crate. They are the [`DocumentTitleText`] trait, and the caller supplies
//!   them. The C++ `ulocdata_getPaperSize` (ICU locale data) is the
//!   [`LocalePaperSizes`] trait.
//! - `USE_CUPS` is taken to be on for Linux and ChromeOS, as it is by default.
//!   The paper size functions are ported for it.
//! - The Windows functions (`GetCenteredPageContentRect`,
//!   `GetPrintableAreaDeviceUnits`) are only compiled for Windows, so they are not
//!   ported.
//! - Multiplication in `GetDefaultPaperSizeFromLocaleMicrons` saturates, where
//!   the C++ `int` multiplication can overflow.

use ui_gfx_s1::geometry::size::Size;

use printing_s1::units::K_MICRONS_PER_MM;

/// `kMaxDocumentTitleLength`.
const MAX_DOCUMENT_TITLE_LENGTH: usize = 80;

/// `kIsoA4Microns`: 210 mm by 297 mm.
fn iso_a4_microns() -> Size {
    Size::new(210_000, 297_000)
}

/// The text functions that `SimplifyDocumentTitle` uses.
pub trait DocumentTitleText {
    /// `base::i18n::ReplaceIllegalCharacters(text, replace_char)`: replaces the
    /// characters that a file name cannot hold.
    fn replace_illegal_characters(&self, text: &mut String, replace_char: char);

    /// `gfx::ElideString(text, max_len)`: shortens `text` to at most `max_len`
    /// characters, with an ellipsis in the middle.
    fn elide_string(&self, text: &str, max_len: usize) -> String;
}

/// `SimplifyDocumentTitleWithLength()`.
///
/// It removes control characters, replaces the characters that a file name cannot
/// hold, replaces `'`, `~`, `(`, `)`, `{` and `}` with `_`, and then elides the
/// result to `length` characters.
pub fn simplify_document_title_with_length(
    title: &str,
    length: usize,
    text: &dyn DocumentTitleText,
) -> String {
    let mut no_controls: String = title.chars().filter(|c| !c.is_control()).collect();
    text.replace_illegal_characters(&mut no_controls, '_');
    for c in ["'", "~", "(", ")", "{", "}"] {
        no_controls = no_controls.replace(c, "_");
    }
    text.elide_string(&no_controls, length)
}

/// `SimplifyDocumentTitle()`: the title, with a length of at most 80 characters.
pub fn simplify_document_title(title: &str, text: &dyn DocumentTitleText) -> String {
    simplify_document_title_with_length(title, MAX_DOCUMENT_TITLE_LENGTH, text)
}

/// `SimplifyDocumentTitleWithLengthForTesting()`.
pub fn simplify_document_title_with_length_for_testing(
    title: &str,
    length: usize,
    text: &dyn DocumentTitleText,
) -> String {
    simplify_document_title_with_length(title, length, text)
}

/// The paper sizes of a locale, from the ICU locale data.
pub trait LocalePaperSizes {
    /// `ulocdata_getPaperSize()`: the height and the width in millimeters, as
    /// `(height, width)`, or `None` when the lookup fails.
    fn paper_size_millimeters(&self, locale: &str) -> Option<(i32, i32)>;
}

/// `GetDefaultPaperSizeFromLocaleMicrons()`. The paper size of `locale` in
/// microns. An empty locale, or a lookup that fails, gives ISO A4.
pub fn get_default_paper_size_from_locale_microns(
    locale: &str,
    paper_sizes: &dyn LocalePaperSizes,
) -> Size {
    if locale.is_empty() {
        return iso_a4_microns();
    }
    match paper_sizes.paper_size_millimeters(locale) {
        // The lookup failed, so ISO A4 is used. The log line is not ported.
        None => iso_a4_microns(),
        Some((height, width)) => Size::new(
            width.saturating_mul(K_MICRONS_PER_MM),
            height.saturating_mul(K_MICRONS_PER_MM),
        ),
    }
}

/// `SizesEqualWithinEpsilon()`. Two empty sizes are equal. Otherwise each
/// dimension must differ by at most `epsilon`.
pub fn sizes_equal_within_epsilon(lhs: Size, rhs: Size, epsilon: i32) -> bool {
    debug_assert!(epsilon >= 0, "epsilon must not be negative");
    if lhs.is_empty() && rhs.is_empty() {
        return true;
    }
    // The differences are computed in 64 bits, so that they cannot overflow.
    let epsilon = i64::from(epsilon);
    (i64::from(lhs.width()) - i64::from(rhs.width())).abs() <= epsilon
        && (i64::from(lhs.height()) - i64::from(rhs.height())).abs() <= epsilon
}

/// `LooksLikePdf()`: at least 50 bytes, starting with `%PDF-`.
pub fn looks_like_pdf(maybe_pdf_data: &[u8]) -> bool {
    maybe_pdf_data.len() >= 50 && maybe_pdf_data.starts_with(b"%PDF-")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Locale data that answers for one locale, and fails for the others.
    struct FakePaperSizes {
        locale: &'static str,
        height: i32,
        width: i32,
    }

    impl LocalePaperSizes for FakePaperSizes {
        fn paper_size_millimeters(&self, locale: &str) -> Option<(i32, i32)> {
            (locale == self.locale).then_some((self.height, self.width))
        }
    }

    #[test]
    fn default_paper_size_for_an_empty_locale_is_a4() {
        let sizes = FakePaperSizes {
            locale: "en-US",
            height: 279,
            width: 216,
        };
        assert_eq!(
            get_default_paper_size_from_locale_microns("", &sizes),
            Size::new(210_000, 297_000)
        );
    }

    #[test]
    fn default_paper_size_for_a_failed_lookup_is_a4() {
        let sizes = FakePaperSizes {
            locale: "en-US",
            height: 279,
            width: 216,
        };
        assert_eq!(
            get_default_paper_size_from_locale_microns("locale-does-not-exist", &sizes),
            Size::new(210_000, 297_000)
        );
    }

    #[test]
    fn default_paper_size_converts_millimeters_to_microns() {
        // The values come from the fake, so this checks the conversion only. The
        // real locale values for en-US are ICU data, and are not checked here.
        let sizes = FakePaperSizes {
            locale: "en-US",
            height: 279,
            width: 216,
        };
        assert_eq!(
            get_default_paper_size_from_locale_microns("en-US", &sizes),
            Size::new(216_000, 279_000)
        );
    }

    #[test]
    fn sizes_equal_within_epsilon_for_large_sizes() {
        let max = i32::MAX;
        assert!(sizes_equal_within_epsilon(
            Size::new(max, max),
            Size::new(max - 1, max - 1),
            1
        ));
        assert!(!sizes_equal_within_epsilon(
            Size::new(max, max),
            Size::new(max - 1, max - 2),
            1
        ));
        assert!(sizes_equal_within_epsilon(
            Size::new(max, max),
            Size::new(0, 0),
            max
        ));
        assert!(!sizes_equal_within_epsilon(
            Size::new(max, max),
            Size::new(0, 0),
            max - 1
        ));
    }

    #[test]
    fn sizes_equal_within_epsilon_for_empty_sizes() {
        assert!(sizes_equal_within_epsilon(
            Size::new(0, 0),
            Size::new(0, 0),
            0
        ));
        assert!(sizes_equal_within_epsilon(
            Size::new(1, 0),
            Size::new(0, 2),
            0
        ));
        assert!(sizes_equal_within_epsilon(
            Size::new(1, -2),
            Size::new(-1, 2),
            0
        ));
    }

    #[test]
    fn sizes_equal_within_epsilon_for_paper_sizes() {
        let letter = Size::new(216_000, 279_000);
        let a4 = Size::new(210_000, 297_000);
        assert!(!sizes_equal_within_epsilon(letter, a4, 1000));
        assert!(sizes_equal_within_epsilon(
            letter,
            Size::new(215_900, 279_400),
            500
        ));
        assert!(sizes_equal_within_epsilon(
            a4,
            Size::new(210_500, 296_500),
            500
        ));
    }

    #[test]
    fn looks_like_pdf_needs_the_header_and_fifty_bytes() {
        let mut pdf = b"%PDF-1.7".to_vec();
        pdf.resize(50, b' ');
        assert!(looks_like_pdf(&pdf));
        assert!(!looks_like_pdf(&pdf[..49]));
        let mut not_pdf = pdf.clone();
        if let Some(first) = not_pdf.first_mut() {
            *first = b'x';
        }
        assert!(!looks_like_pdf(&not_pdf));
    }
}
