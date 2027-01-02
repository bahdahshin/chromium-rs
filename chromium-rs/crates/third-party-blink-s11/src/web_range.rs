// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/web/web_range.h`, and of the two
//! constructors of `WebRange` that are defined in
//! `third_party/blink/renderer/core/exported/web_range.cc` and are not
//! under `INSIDE_BLINK`.

/// `blink::WebRange`: a range of offsets with a start and an end.
///
/// The null range has both offsets at -1, the same values as
/// `gfx::Range::InvalidRange`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebRange {
    start: i32,
    end: i32,
}

impl Default for WebRange {
    /// `WebRange()`: the null range, with `start_` and `end_` both -1.
    fn default() -> Self {
        Self { start: -1, end: -1 }
    }
}

impl WebRange {
    /// `WebRange(int start, int length)`.
    ///
    /// The C++ `DCHECK` that rejects `start == -1 && length == 0` is a
    /// `debug_assert!`. The end is `start + length` with wrapping arithmetic,
    /// so the result is defined for every input.
    pub fn new(start: i32, length: i32) -> Self {
        debug_assert!(
            start != -1 || length != 0,
            "These values are reserved to indicate that the range is null"
        );
        Self {
            start,
            end: start.wrapping_add(length),
        }
    }

    /// `StartOffset()`.
    pub fn start_offset(&self) -> i32 {
        self.start
    }

    /// `EndOffset()`.
    pub fn end_offset(&self) -> i32 {
        self.end
    }

    /// `length()`: `end_ - start_`, with wrapping arithmetic.
    pub fn length(&self) -> i32 {
        self.end.wrapping_sub(self.start)
    }

    /// `IsNull()`: both offsets are -1.
    pub fn is_null(&self) -> bool {
        self.start == -1 && self.end == -1
    }

    /// `IsEmpty()`: the start and the end are equal.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

/// The calls that `WebRange(const EphemeralRange&)` makes on a range of the
/// renderer: `IsNull()`, and `StartPosition().ComputeOffsetInContainerNode()`
/// and `EndPosition().ComputeOffsetInContainerNode()`. The renderer's
/// `EphemeralRange` implements this trait, as it is not in any crate.
pub trait EphemeralRangeOffsets {
    /// `EphemeralRange::IsNull()`.
    fn is_null(&self) -> bool;
    /// `StartPosition().ComputeOffsetInContainerNode()`.
    fn start_offset_in_container(&self) -> i32;
    /// `EndPosition().ComputeOffsetInContainerNode()`.
    fn end_offset_in_container(&self) -> i32;
}

/// The calls that `WebRange(const PlainTextRange&)` makes on a plain-text
/// range: `IsNull()`, `Start()` and `End()`. Implemented by the renderer's
/// `PlainTextRange`, which is not in any crate.
pub trait PlainTextRangeOffsets {
    /// `PlainTextRange::IsNull()`.
    fn is_null(&self) -> bool;
    /// `PlainTextRange::Start()`.
    fn start(&self) -> i32;
    /// `PlainTextRange::End()`.
    fn end(&self) -> i32;
}

impl WebRange {
    /// `WebRange(const EphemeralRange&)`. A null range gives the default
    /// `WebRange`, with both offsets at -1, as the C++ constructor keeps its
    /// field initializers when the range is null.
    pub fn from_ephemeral_range<R: EphemeralRangeOffsets + ?Sized>(range: &R) -> Self {
        if range.is_null() {
            return Self::default();
        }
        Self {
            start: range.start_offset_in_container(),
            end: range.end_offset_in_container(),
        }
    }

    /// `WebRange(const PlainTextRange&)`, with the same null handling as
    /// [`WebRange::from_ephemeral_range`].
    pub fn from_plain_text_range<R: PlainTextRangeOffsets + ?Sized>(range: &R) -> Self {
        if range.is_null() {
            return Self::default();
        }
        Self {
            start: range.start(),
            end: range.end(),
        }
    }
}

/// The calls that `WebRange::CreateEphemeralRange(LocalFrame*)` makes on the
/// renderer's frame. The frame, its selection and its document are in the
/// renderer, which no crate has, so the renderer implements this trait.
pub trait WebRangeFrame {
    /// The scope of the range: a node of the document, such as the root
    /// editable element of the selection or the document element.
    type Scope;
    /// The `EphemeralRange` of the renderer.
    type Range;

    /// `frame->Selection().ComputeVisibleSelectionInDomTree().RootEditableElement()`.
    fn selection_root_editable_element(&self) -> Option<Self::Scope>;

    /// `frame->GetDocument()->documentElement()`.
    fn document_element(&self) -> Self::Scope;

    /// `PlainTextRange(start, end).CreateRange(scope)`.
    fn create_plain_text_range(&self, scope: &Self::Scope, start: i32, end: i32) -> Self::Range;
}

impl WebRange {
    /// `WebRange::CreateEphemeralRange(LocalFrame*)`. The scope is the root
    /// editable element of the selection, or the document element when the
    /// selection has none, and the offsets of this range are made into a range
    /// in that scope.
    pub fn create_ephemeral_range<F: WebRangeFrame>(&self, frame: &F) -> F::Range {
        let scope = frame
            .selection_root_editable_element()
            .unwrap_or_else(|| frame.document_element());
        frame.create_plain_text_range(&scope, self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame whose scopes are the names of the nodes, and whose range is
    /// the pair of the scope and the offsets.
    struct FakeFrame {
        selection_root: Option<&'static str>,
    }

    impl WebRangeFrame for FakeFrame {
        type Scope = &'static str;
        type Range = (&'static str, i32, i32);

        fn selection_root_editable_element(&self) -> Option<&'static str> {
            self.selection_root
        }

        fn document_element(&self) -> &'static str {
            "html"
        }

        fn create_plain_text_range(
            &self,
            scope: &&'static str,
            start: i32,
            end: i32,
        ) -> (&'static str, i32, i32) {
            (*scope, start, end)
        }
    }

    #[test]
    fn create_ephemeral_range_uses_the_selection_root_when_there_is_one() {
        let frame = FakeFrame {
            selection_root: Some("textarea"),
        };
        assert_eq!(
            WebRange::new(3, 4).create_ephemeral_range(&frame),
            ("textarea", 3, 7)
        );
    }

    #[test]
    fn create_ephemeral_range_uses_the_document_element_without_a_selection_root() {
        let frame = FakeFrame {
            selection_root: None,
        };
        assert_eq!(
            WebRange::new(0, 2).create_ephemeral_range(&frame),
            ("html", 0, 2)
        );
    }

    struct Ephemeral(Option<(i32, i32)>);

    impl EphemeralRangeOffsets for Ephemeral {
        fn is_null(&self) -> bool {
            self.0.is_none()
        }
        fn start_offset_in_container(&self) -> i32 {
            self.0.map_or(0, |(start, _)| start)
        }
        fn end_offset_in_container(&self) -> i32 {
            self.0.map_or(0, |(_, end)| end)
        }
    }

    struct PlainText(Option<(i32, i32)>);

    impl PlainTextRangeOffsets for PlainText {
        fn is_null(&self) -> bool {
            self.0.is_none()
        }
        fn start(&self) -> i32 {
            self.0.map_or(0, |(start, _)| start)
        }
        fn end(&self) -> i32 {
            self.0.map_or(0, |(_, end)| end)
        }
    }

    #[test]
    fn from_ephemeral_range_copies_offsets() {
        let range = WebRange::from_ephemeral_range(&Ephemeral(Some((2, 7))));
        assert_eq!(range.start_offset(), 2);
        assert_eq!(range.end_offset(), 7);
    }

    #[test]
    fn from_null_ephemeral_range_is_null() {
        let range = WebRange::from_ephemeral_range(&Ephemeral(None));
        assert!(range.is_null());
    }

    #[test]
    fn from_plain_text_range_copies_offsets() {
        let range = WebRange::from_plain_text_range(&PlainText(Some((0, 3))));
        assert_eq!(range.start_offset(), 0);
        assert_eq!(range.length(), 3);
    }

    #[test]
    fn from_null_plain_text_range_is_null() {
        let range = WebRange::from_plain_text_range(&PlainText(None));
        assert!(range.is_null());
    }

    #[test]
    fn default_is_null_range() {
        let range = WebRange::default();
        assert_eq!(range.start_offset(), -1);
        assert_eq!(range.end_offset(), -1);
        assert!(range.is_null());
        assert!(range.is_empty());
        assert_eq!(range.length(), 0);
    }

    #[test]
    fn start_and_length_give_end() {
        let range = WebRange::new(3, 5);
        assert_eq!(range.start_offset(), 3);
        assert_eq!(range.end_offset(), 8);
        assert_eq!(range.length(), 5);
        assert!(!range.is_null());
        assert!(!range.is_empty());
    }

    #[test]
    fn zero_length_range_is_empty() {
        let range = WebRange::new(4, 0);
        assert_eq!(range.start_offset(), 4);
        assert_eq!(range.end_offset(), 4);
        assert!(range.is_empty());
        assert!(!range.is_null());
    }

    #[test]
    fn negative_length_gives_end_before_start() {
        let range = WebRange::new(10, -4);
        assert_eq!(range.end_offset(), 6);
        assert_eq!(range.length(), -4);
        assert!(!range.is_empty());
    }

    #[test]
    fn overflowing_end_wraps_without_panicking() {
        let range = WebRange::new(i32::MAX, 1);
        assert_eq!(range.end_offset(), i32::MIN);
        assert_eq!(range.length(), i32::MIN.wrapping_sub(i32::MAX));
    }
}
