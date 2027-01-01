// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/scanner/scanner_text.{h,cc}`.
//!
//! The text is kept as UTF-16 code units, as in C++, so that an unpaired
//! surrogate is kept as it is.

use ui_gfx_s1::geometry::{Point, Size};
use ui_gfx_s1::range::Range;

/// `ScannerText::CenterRotatedBox`: a bounding box rotated around its center.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CenterRotatedBox {
    /// Center of the box in coordinates of the containing overlay.
    pub center: Point,
    /// Size of the box in coordinates of the containing overlay.
    pub size: Size,
    /// Clockwise rotation around the center in degrees.
    pub rotation: f32,
}

/// `ScannerText::Line`: a line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// The UTF-16 range of the substring of the text that this line forms.
    range: Range,
    /// The bounding box containing the line, in coordinates of the containing
    /// overlay.
    bounding_box: CenterRotatedBox,
}

impl Line {
    /// `Line(const gfx::Range&, const CenterRotatedBox&)`.
    pub fn new(range: Range, bounding_box: CenterRotatedBox) -> Self {
        Self {
            range,
            bounding_box,
        }
    }

    /// `range()`.
    pub fn range(&self) -> Range {
        self.range
    }

    /// `bounding_box()`.
    pub fn bounding_box(&self) -> &CenterRotatedBox {
        &self.bounding_box
    }
}

/// `ScannerText::Paragraph`: a paragraph of text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paragraph {
    /// List of lines in natural reading order.
    lines: Vec<Line>,
}

impl Paragraph {
    /// `Paragraph()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `lines()`.
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// `AppendLine`: appends a line, given its UTF-16 range in the text and its
    /// bounding box.
    pub fn append_line(&mut self, range: Range, bounding_box: CenterRotatedBox) {
        self.lines.push(Line::new(range, bounding_box));
    }
}

/// `ScannerText`: the text that the scanner found, as paragraphs and lines.
#[derive(Clone, Debug, PartialEq)]
pub struct ScannerText {
    /// List of paragraphs in natural reading order.
    paragraphs: Vec<Paragraph>,
    /// The full text contents, in UTF-16 code units.
    text_contents: Vec<u16>,
}

impl ScannerText {
    /// `ScannerText(std::u16string_view)`.
    pub fn new(text_contents: &[u16]) -> Self {
        Self {
            paragraphs: Vec::new(),
            text_contents: text_contents.to_vec(),
        }
    }

    /// `paragraphs()`.
    pub fn paragraphs(&self) -> &[Paragraph] {
        &self.paragraphs
    }

    /// `AppendParagraph`: appends a new paragraph and returns it.
    pub fn append_paragraph(&mut self) -> &mut Paragraph {
        self.paragraphs.push(Paragraph::new());
        // The paragraph was pushed just above, so the list is not empty.
        self.paragraphs.last_mut().unwrap_or_else(|| unreachable!())
    }

    /// `GetTextFromRange`: the substring for the UTF-16 indices of `range`.
    /// Returns an empty string if the range is invalid.
    pub fn get_text_from_range(&self, range: &Range) -> Vec<u16> {
        if !range.is_valid() || range.get_max() > self.text_contents.len() {
            return Vec::new();
        }
        self.text_contents
            .get(range.get_min()..range.get_max())
            .map(<[u16]>::to_vec)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn range(start: usize, end: usize) -> Range {
        Range::try_new(start, end).unwrap_or_else(|| panic!("invalid range"))
    }

    #[test]
    fn appends_paragraphs() {
        let mut text = ScannerText::new(&utf16("text content"));
        text.append_paragraph();
        text.append_paragraph();
        assert_eq!(text.paragraphs().len(), 2);
    }

    #[test]
    fn appends_lines_to_paragraph() {
        let mut text = ScannerText::new(&utf16("text\ncontent"));
        let paragraph = text.append_paragraph();
        let line1_bounding_box = CenterRotatedBox {
            center: Point::new(10, 10),
            size: Size::new(20, 8),
            rotation: 0.0,
        };
        let line1_range = range(0, 4);
        paragraph.append_line(line1_range, line1_bounding_box);
        let line2_bounding_box = CenterRotatedBox {
            center: Point::new(10, 30),
            size: Size::new(40, 8),
            rotation: 0.0,
        };
        let line2_range = range(5, 12);
        paragraph.append_line(line2_range, line2_bounding_box);

        let lines = text.paragraphs()[0].lines();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].range(), line1_range);
        assert_eq!(*lines[0].bounding_box(), line1_bounding_box);
        assert_eq!(lines[1].range(), line2_range);
        assert_eq!(*lines[1].bounding_box(), line2_bounding_box);
    }

    #[test]
    fn gets_text_from_range() {
        // "abc " + U+1F600 (two code units) + "あ!"
        let text = ScannerText::new(&utf16("abc \u{1F600}あ!"));
        assert_eq!(text.get_text_from_range(&range(0, 3)), utf16("abc"));
        assert_eq!(text.get_text_from_range(&range(4, 6)), utf16("\u{1F600}"));
        assert_eq!(text.get_text_from_range(&range(6, 8)), utf16("あ!"));
        assert_eq!(
            text.get_text_from_range(&range(0, 8)),
            utf16("abc \u{1F600}あ!")
        );
    }

    #[test]
    fn gets_empty_text_for_invalid_range() {
        let text = ScannerText::new(&utf16("abc \u{1F600}あ!"));
        assert!(text.get_text_from_range(&range(0, 9)).is_empty());
    }

    #[test]
    fn keeps_unpaired_surrogates() {
        let units = [0x0061, 0xD800, 0x0062];
        let text = ScannerText::new(&units);
        assert_eq!(text.get_text_from_range(&range(1, 2)), vec![0xD800]);
    }
}
