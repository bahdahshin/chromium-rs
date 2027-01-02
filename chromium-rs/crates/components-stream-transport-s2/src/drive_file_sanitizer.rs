// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_search/drive_file_sanitizer.{h,cc}`.
//!
//! `IsValidDriveId` checks the ID of a Drive file. `SanitizeDriveFileName`
//! removes the invisible characters from a file name, and refuses a name that
//! is not valid UTF-8 or has no visible, non-whitespace character.
//!
//! Differences from the C++: the character properties come from ICU, which
//! is not in this workspace, so they are the trait [`CharacterProperties`],
//! which the caller supplies. The C++ `base::ReadUnicodeCharacter` rejects
//! every byte sequence that is not UTF-8 (surrogates and code points above
//! U+10FFFF included), which is what `std::str::from_utf8` does here.

/// The general categories that the sanitizer reads, `U_GET_GC_MASK`. Every other
/// category is `Other`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneralCategory {
    /// `U_CONTROL_CHAR` (Cc).
    Control,
    /// `U_FORMAT_CHAR` (Cf).
    Format,
    /// `U_LINE_SEPARATOR` (Zl).
    LineSeparator,
    /// `U_PARAGRAPH_SEPARATOR` (Zp).
    ParagraphSeparator,
    /// Any other general category.
    Other,
}

/// The ICU character properties of the sanitizer.
pub trait CharacterProperties {
    /// `u_charType(code_point)`, as a `GeneralCategory`.
    fn general_category(&self, code_point: char) -> GeneralCategory;
    /// `u_hasBinaryProperty(code_point, UCHAR_DEFAULT_IGNORABLE_CODE_POINT)`.
    fn is_default_ignorable(&self, code_point: char) -> bool;
    /// `u_isUWhiteSpace(code_point)`.
    fn is_white_space(&self, code_point: char) -> bool;
}

/// `contextual_search::IsValidDriveId`: a non-empty ID of ASCII letters and
/// digits, hyphens and underscores.
pub fn is_valid_drive_id(id: &[u8]) -> bool {
    id.iter()
        .all(|c| c.is_ascii_alphanumeric() || *c == b'-' || *c == b'_')
        && !id.is_empty()
}

/// `IsInvisibleCodePoint`: a control, format or separator character, or a
/// default ignorable one.
fn is_invisible_code_point(properties: &dyn CharacterProperties, code_point: char) -> bool {
    matches!(
        properties.general_category(code_point),
        GeneralCategory::Control
            | GeneralCategory::Format
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator
    ) || properties.is_default_ignorable(code_point)
}

/// `contextual_search::SanitizeDriveFileName`. Returns `None` when `name` is not
/// UTF-8, or when nothing but invisible characters and whitespace is left.
pub fn sanitize_drive_file_name(
    properties: &dyn CharacterProperties,
    name: &[u8],
) -> Option<String> {
    let text = std::str::from_utf8(name).ok()?;
    let mut result = String::with_capacity(name.len());
    let mut has_non_whitespace = false;
    for code_point in text.chars() {
        if is_invisible_code_point(properties, code_point) {
            continue;
        }
        if !properties.is_white_space(code_point) {
            has_non_whitespace = true;
        }
        result.push(code_point);
    }
    if !has_non_whitespace {
        return None;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The character properties of the code points that the tests use, as ICU
    /// gives them. Every other code point is an ordinary letter or symbol.
    struct TestCharacterProperties;

    impl CharacterProperties for TestCharacterProperties {
        fn general_category(&self, code_point: char) -> GeneralCategory {
            match u32::from(code_point) {
                0x00..=0x1F | 0x7F..=0x9F => GeneralCategory::Control,
                0x00AD
                | 0x061C
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x2064
                | 0x2066..=0x206F
                | 0xFEFF
                | 0xE0001
                | 0xE0020..=0xE007F => GeneralCategory::Format,
                0x2028 => GeneralCategory::LineSeparator,
                0x2029 => GeneralCategory::ParagraphSeparator,
                _ => GeneralCategory::Other,
            }
        }

        fn is_default_ignorable(&self, code_point: char) -> bool {
            matches!(
                u32::from(code_point),
                0x00AD
                    | 0x061C
                    | 0x200B..=0x200F
                    | 0x202A..=0x202E
                    | 0x2060..=0x206F
                    | 0xFE00..=0xFE0F
                    | 0xFEFF
                    | 0xE0000..=0xE0FFF
            )
        }

        fn is_white_space(&self, code_point: char) -> bool {
            matches!(
                u32::from(code_point),
                0x09..=0x0D
                    | 0x20
                    | 0x85
                    | 0xA0
                    | 0x1680
                    | 0x2000..=0x200A
                    | 0x2028
                    | 0x2029
                    | 0x202F
                    | 0x205F
                    | 0x3000
            )
        }
    }

    fn sanitize(name: &[u8]) -> Option<String> {
        sanitize_drive_file_name(&TestCharacterProperties, name)
    }

    #[test]
    fn is_valid_drive_id() {
        assert!(super::is_valid_drive_id(b"valid-id_123"));
        assert!(!super::is_valid_drive_id(b""));
        assert!(!super::is_valid_drive_id(b"invalid id with spaces"));
        assert!(!super::is_valid_drive_id(b"bad/id"));
    }

    #[test]
    fn strips_invisible_characters_from_file_name() {
        let cases: [(&str, &[u8]); 11] = [
            ("C0 controls", b"re\x01po\trt\n.pdf\x7f"),
            ("Embedded NUL", b"re\0port.pdf"),
            ("C1 controls", "re\u{80}port\u{9f}.pdf".as_bytes()),
            (
                "Tag characters",
                "report\u{E0001}\u{E0041}\u{E007F}.pdf".as_bytes(),
            ),
            (
                "Zero-width characters",
                "re\u{200B}po\u{200C}rt\u{200D}.\u{2060}pdf\u{FEFF}".as_bytes(),
            ),
            (
                "BiDi embeddings and overrides",
                "\u{202A}re\u{202B}po\u{202C}rt\u{202D}.pdf\u{202E}".as_bytes(),
            ),
            (
                "BiDi isolates",
                "\u{2066}re\u{2067}po\u{2068}rt\u{2069}.pdf".as_bytes(),
            ),
            (
                "BiDi marks",
                "re\u{200E}po\u{200F}rt\u{061C}.pdf".as_bytes(),
            ),
            (
                "Variation selectors",
                "re\u{FE00}port\u{FE0F}.pdf\u{E0100}".as_bytes(),
            ),
            (
                "Line and paragraph separators",
                "report\u{2028}.\u{2029}pdf".as_bytes(),
            ),
            ("Soft hyphen", "re\u{AD}port.pdf".as_bytes()),
        ];
        for (description, name) in cases {
            assert_eq!(
                sanitize(name),
                Some("report.pdf".to_string()),
                "{description}"
            );
        }
    }

    #[test]
    fn keeps_visible_non_ascii_file_name() {
        for name in [
            "\u{62A5}\u{544A} \u{8CC7}\u{6599}.pdf",
            "R\u{E9}sum\u{E9} d\u{2019}\u{E9}t\u{E9}.pdf",
            "\u{62A}\u{642}\u{631}\u{64A}\u{631}.pdf",
            "Report \u{1F600}.pdf",
        ] {
            assert_eq!(sanitize(name.as_bytes()), Some(name.to_string()), "{name}");
        }
    }

    #[test]
    fn rejects_empty_invisible_whitespace_and_invalid_utf8() {
        let names: [&[u8]; 10] = [
            b"",
            "\u{200B}\u{202E}\u{E0041}\n".as_bytes(),
            b"   ",
            "\u{200B} ".as_bytes(),
            "\u{A0}\u{3000}".as_bytes(),
            b"report\xff.pdf",
            b"report\xC3",
            b"\xED\xA0\x80.pdf",
            b"\xC0\xAF.pdf",
            b"\xF4\x90\x80\x80.pdf",
        ];
        for name in names {
            assert_eq!(sanitize(name), None, "{name:?}");
        }
    }
}
