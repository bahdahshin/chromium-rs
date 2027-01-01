// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/pdf/renderer/pdf_accessibility_metrics.h`.
//!
//! The file holds only the enumerations that are logged to histograms. The
//! numeric values are persisted, so they keep the values of the C++ code.
//! `kMaxValue` of each enum is an associated constant named `MAX_VALUE`.

/// `pdf::HeadingClassifier`: the rules that classify a text block as a heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HeadingClassifier {
    /// Not classified as a heading. This value is not logged.
    None = 0,
    /// Classified based on font size.
    FontSize = 1,
    /// Classified based on bold styling.
    BoldStyle = 2,
    /// Classified because all characters are uppercase.
    AllUppercase = 3,
    /// Classified due to semi-bold font weight (600).
    SemiBoldWeight = 4,
    /// Classified by looking at the font name.
    FontName = 5,
    /// Classified by a text color that differs from the body text color.
    TextColor = 6,
}

impl HeadingClassifier {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TextColor;
}

/// `pdf::ListStartReason`: the rules that started a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ListStartReason {
    UnorderedMarker = 0,
    NestedOnlyMarker = 1,
    DecimalStartsAtOne = 2,
    DecimalStartsAboveOne = 3,
    LowerAlphaStartsAtA = 4,
    LowerAlphaStartsAboveA = 5,
    LowerRomanStartsAtI = 6,
    LowerRomanStartsAboveI = 7,
}

impl ListStartReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::LowerRomanStartsAboveI;
}

/// `pdf::ListEndReason`: the conditions that ended a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ListEndReason {
    PageEnd = 0,
    NewListMarker = 1,
    ShallowerMarker = 2,
    Outdent = 3,
    OutOfSequenceMarker = 4,
    Graphic = 5,
    HeaderFooter = 6,
    Paragraph = 7,
    Heading = 8,
    Table = 9,
    CellEnd = 10,
}

impl ListEndReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::CellEnd;
}

/// `pdf::HeaderFooterRepetition`: how a header or footer repeats across the
/// pages of an untagged PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HeaderFooterRepetition {
    /// The text matches no other header or footer.
    Unique = 0,
    /// The text exactly matches another header or footer.
    Repeating = 1,
    /// The text matches after digits are normalized, such as "Page 3" and
    /// "Page 4".
    Incremental = 2,
}

impl HeaderFooterRepetition {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Incremental;
}

/// `pdf::TableCandidateOutcome`: whether a candidate table was kept, or the
/// first check that rejected it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TableCandidateOutcome {
    Accepted = 0,
    /// Grid only: a ruling line extends well past the grid.
    OvershootingLines = 1,
    /// No text in the candidate.
    Empty = 2,
    /// The text is covered by a link, highlight or form graphic.
    HasAnnotation = 3,
    /// The text is right-to-left.
    RightToLeftText = 4,
    /// Grid only: too many text runs cross a column line.
    RunsCrossingColumns = 5,
    /// Mostly vertical text.
    VerticalText = 6,
    /// Grid only: smaller than 2x2 after trimming empty outer rows and columns.
    TooSmallAfterTrimming = 7,
    /// Too few cells with text.
    TooSparse = 8,
    /// Shares text with another table that was kept.
    OverlappingTable = 9,
}

impl TableCandidateOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::OverlappingTable;
}

/// `pdf::TableCaptionOutcome`: whether a table got a caption from the block
/// above it, or the first check that rejected the caption.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TableCaptionOutcome {
    /// The block above was a paragraph, and became the caption.
    FromParagraph = 0,
    /// The block above was a heading, and became the caption.
    FromHeading = 1,
    /// No open block directly preceded the table's first text run.
    NoBlockAbove = 2,
    /// The preceding block was not a paragraph or heading.
    NotCandidateRole = 3,
    /// The preceding block did not start with a label and number.
    NoLabelAndNumber = 4,
    /// The preceding block did not overlap the table horizontally.
    NoHorizontalOverlap = 5,
    /// Text lay in the vertical gap between the block and the table.
    HasTextInGap = 6,
    /// The block sat directly below an uncaptioned table.
    BelowUncaptionedTable = 7,
    /// The block also sat directly above another table.
    AboveOtherTable = 8,
}

impl TableCaptionOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AboveOtherTable;
}

/// `pdf::TableCellTextContent`: the block structure in a non-empty cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TableCellTextContent {
    /// A single unwrapped paragraph.
    PlainText = 0,
    /// Two or more paragraphs and no lists.
    MultipleParagraphs = 1,
    /// One or more lists and no paragraphs.
    ListOnly = 2,
    /// At least one paragraph and at least one list.
    ParagraphAndList = 3,
}

impl TableCellTextContent {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ParagraphAndList;
}

/// `pdf::TableDetectionLimitExceeded`: a size limit of a page that drops
/// possible table borders or grids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TableDetectionLimitExceeded {
    /// A path had more segments than the limit, so it was skipped.
    MaxSegmentsPerPath = 0,
    /// The page's paths had more segments in total than the limit, so the
    /// rest were skipped.
    MaxSegmentsPerPage = 1,
    /// The page had more ruling lines in one direction than the limit, so no
    /// grids were detected.
    MaxRulingLinesPerDirection = 2,
}

impl TableDetectionLimitExceeded {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MaxRulingLinesPerDirection;
}

/// `pdf::ImageClassification`: the first matching trait of an image that was
/// added to the accessibility tree and not OCRed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ImageClassification {
    /// None of the traits below.
    NormalImage = 0,
    /// Below 5px in width or height, but kept because it has alt text.
    SmallWithAltText = 1,
    /// Covers at least 80% of the page area or 85% of its height.
    FullPageBackground = 2,
    /// Contains the center of a text run.
    OverlapsText = 3,
    /// Aspect ratio of at least 10:1 at any size.
    ThinStrip = 4,
    /// Not a thin strip, and its largest side is under 32px.
    TinyIcon = 5,
    /// Fully inside the top 10% or bottom 10% of the page.
    InHeaderOrFooterMargin = 6,
}

impl ImageClassification {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::InHeaderOrFooterMargin;
}

/// `pdf::ImageBoundsRepetition`: whether an image's page-relative bounds match
/// an image on another page of a multi-page untagged PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ImageBoundsRepetition {
    Unique = 0,
    Repeating = 1,
}

impl ImageBoundsRepetition {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Repeating;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_values_are_the_last_entries() {
        assert_eq!(HeadingClassifier::MAX_VALUE as i32, 6);
        assert_eq!(ListStartReason::MAX_VALUE as i32, 7);
        assert_eq!(ListEndReason::MAX_VALUE as i32, 10);
        assert_eq!(HeaderFooterRepetition::MAX_VALUE as i32, 2);
        assert_eq!(TableCandidateOutcome::MAX_VALUE as i32, 9);
        assert_eq!(TableCaptionOutcome::MAX_VALUE as i32, 8);
        assert_eq!(TableCellTextContent::MAX_VALUE as i32, 3);
        assert_eq!(TableDetectionLimitExceeded::MAX_VALUE as i32, 2);
        assert_eq!(ImageClassification::MAX_VALUE as i32, 6);
        assert_eq!(ImageBoundsRepetition::MAX_VALUE as i32, 1);
    }
}
