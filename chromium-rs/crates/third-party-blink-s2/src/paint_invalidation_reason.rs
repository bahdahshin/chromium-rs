// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/graphics/paint_invalidation_reason.{h,cc}`.
//!
//! The C++ aliases (`kNonFullMax`, `kNonLayoutMax`, `kLayoutMax`, `kMax`) are
//! associated constants here. The comparisons use the order of the variants,
//! as the C++ does with the enum values.

use std::fmt;

/// `blink::PaintInvalidationReason`: why a paint invalidation happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum PaintInvalidationReason {
    None = 0,
    Incremental = 1,
    HitTest = 2,
    Style = 3,
    Outline = 4,
    Image = 5,
    Backplate = 6,
    Background = 7,
    Selection = 8,
    Caret = 9,
    Layout = 10,
    Appeared = 11,
    Disappeared = 12,
    ScrollControl = 13,
    Subtree = 14,
    SVGResource = 15,
    DocumentMarker = 16,
    JustCreated = 17,
    Reordered = 18,
    ChunkAppeared = 19,
    ChunkDisappeared = 20,
    ChunkUncacheable = 21,
    ChunkReordered = 22,
    PaintProperty = 23,
    FullLayer = 24,
    Uncacheable = 25,
}

impl PaintInvalidationReason {
    /// Every reason, in the order of the enum.
    pub const ALL: [Self; 26] = [
        Self::None,
        Self::Incremental,
        Self::HitTest,
        Self::Style,
        Self::Outline,
        Self::Image,
        Self::Backplate,
        Self::Background,
        Self::Selection,
        Self::Caret,
        Self::Layout,
        Self::Appeared,
        Self::Disappeared,
        Self::ScrollControl,
        Self::Subtree,
        Self::SVGResource,
        Self::DocumentMarker,
        Self::JustCreated,
        Self::Reordered,
        Self::ChunkAppeared,
        Self::ChunkDisappeared,
        Self::ChunkUncacheable,
        Self::ChunkReordered,
        Self::PaintProperty,
        Self::FullLayer,
        Self::Uncacheable,
    ];

    /// `kNonFullMax = kHitTest`.
    pub const NON_FULL_MAX: Self = Self::HitTest;
    /// `kNonLayoutMax = kCaret`.
    pub const NON_LAYOUT_MAX: Self = Self::Caret;
    /// `kLayoutMax = kDocumentMarker`.
    pub const LAYOUT_MAX: Self = Self::DocumentMarker;
    /// `kMax = kUncacheable`.
    pub const MAX: Self = Self::Uncacheable;
}

// The reasons must fit in 5 bits.
const _: () = assert!((PaintInvalidationReason::MAX as u8) < (1 << 5));

/// `PaintInvalidationReasonToString`: the text for a reason, for logs and traces.
pub fn paint_invalidation_reason_to_string(reason: PaintInvalidationReason) -> &'static str {
    match reason {
        PaintInvalidationReason::None => "none",
        PaintInvalidationReason::Incremental => "incremental",
        PaintInvalidationReason::HitTest => "hit testing change",
        PaintInvalidationReason::Style => "style change",
        PaintInvalidationReason::Outline => "outline",
        PaintInvalidationReason::Image => "image",
        PaintInvalidationReason::Background => "background",
        PaintInvalidationReason::Backplate => "backplate",
        PaintInvalidationReason::Layout => "geometry",
        PaintInvalidationReason::Appeared => "appeared",
        PaintInvalidationReason::Disappeared => "disappeared",
        PaintInvalidationReason::ScrollControl => "scroll control",
        PaintInvalidationReason::Selection => "selection",
        PaintInvalidationReason::Subtree => "subtree",
        PaintInvalidationReason::SVGResource => "SVG resource change",
        PaintInvalidationReason::Caret => "caret",
        PaintInvalidationReason::DocumentMarker => "DocumentMarker change",
        PaintInvalidationReason::Uncacheable => "uncacheable",
        PaintInvalidationReason::JustCreated => "just created",
        PaintInvalidationReason::Reordered => "reordered",
        PaintInvalidationReason::ChunkAppeared => "chunk appeared",
        PaintInvalidationReason::ChunkDisappeared => "chunk disappeared",
        PaintInvalidationReason::ChunkUncacheable => "chunk uncacheable",
        PaintInvalidationReason::ChunkReordered => "chunk reordered",
        PaintInvalidationReason::PaintProperty => "paint property change",
        PaintInvalidationReason::FullLayer => "full layer",
    }
}

impl fmt::Display for PaintInvalidationReason {
    /// `operator<<`: writes the text of `paint_invalidation_reason_to_string`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(paint_invalidation_reason_to_string(*self))
    }
}

/// `IsFullPaintInvalidationReason`: a full invalidation, not a partial one.
pub const fn is_full_paint_invalidation_reason(reason: PaintInvalidationReason) -> bool {
    reason as u8 > PaintInvalidationReason::NON_FULL_MAX as u8
}

/// `IsNonLayoutFullPaintInvalidationReason`.
pub const fn is_non_layout_full_paint_invalidation_reason(reason: PaintInvalidationReason) -> bool {
    reason as u8 > PaintInvalidationReason::NON_FULL_MAX as u8
        && reason as u8 <= PaintInvalidationReason::NON_LAYOUT_MAX as u8
}

/// `IsLayoutFullPaintInvalidationReason`.
pub const fn is_layout_full_paint_invalidation_reason(reason: PaintInvalidationReason) -> bool {
    reason as u8 > PaintInvalidationReason::NON_LAYOUT_MAX as u8
        && reason as u8 <= PaintInvalidationReason::LAYOUT_MAX as u8
}

/// `IsLayoutPaintInvalidationReason`.
pub const fn is_layout_paint_invalidation_reason(reason: PaintInvalidationReason) -> bool {
    matches!(reason, PaintInvalidationReason::Incremental)
        || is_layout_full_paint_invalidation_reason(reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reasons from `first` to `last`, both included.
    fn for_reasons(
        first: PaintInvalidationReason,
        last: PaintInvalidationReason,
    ) -> impl Iterator<Item = PaintInvalidationReason> {
        PaintInvalidationReason::ALL
            .into_iter()
            .filter(move |reason| *reason >= first && *reason <= last)
    }

    #[test]
    fn to_string() {
        for reason in for_reasons(PaintInvalidationReason::None, PaintInvalidationReason::MAX) {
            assert!(!paint_invalidation_reason_to_string(reason).is_empty());
        }
        assert_eq!(
            paint_invalidation_reason_to_string(PaintInvalidationReason::None),
            "none"
        );
        assert_eq!(
            paint_invalidation_reason_to_string(PaintInvalidationReason::Layout),
            "geometry"
        );
    }

    #[test]
    fn display_writes_the_same_text() {
        assert_eq!(PaintInvalidationReason::Layout.to_string(), "geometry");
    }

    #[test]
    fn is_full_geometry_paint_invalidation_reason() {
        for reason in for_reasons(
            PaintInvalidationReason::None,
            PaintInvalidationReason::NON_FULL_MAX,
        ) {
            assert!(!is_full_paint_invalidation_reason(reason));
            assert!(!is_non_layout_full_paint_invalidation_reason(reason));
            assert!(!is_layout_full_paint_invalidation_reason(reason));
        }
        let after_non_full = PaintInvalidationReason::NON_FULL_MAX as u8 + 1;
        for reason in for_reasons(
            PaintInvalidationReason::ALL[usize::from(after_non_full)],
            PaintInvalidationReason::NON_LAYOUT_MAX,
        ) {
            assert!(is_full_paint_invalidation_reason(reason));
            assert!(is_non_layout_full_paint_invalidation_reason(reason));
            assert!(!is_layout_full_paint_invalidation_reason(reason));
        }
        let after_non_layout = PaintInvalidationReason::NON_LAYOUT_MAX as u8 + 1;
        for reason in for_reasons(
            PaintInvalidationReason::ALL[usize::from(after_non_layout)],
            PaintInvalidationReason::LAYOUT_MAX,
        ) {
            assert!(is_full_paint_invalidation_reason(reason));
            assert!(!is_non_layout_full_paint_invalidation_reason(reason));
            assert!(is_layout_full_paint_invalidation_reason(reason));
        }
        let after_layout = PaintInvalidationReason::LAYOUT_MAX as u8 + 1;
        for reason in for_reasons(
            PaintInvalidationReason::ALL[usize::from(after_layout)],
            PaintInvalidationReason::MAX,
        ) {
            assert!(is_full_paint_invalidation_reason(reason));
            assert!(!is_non_layout_full_paint_invalidation_reason(reason));
            assert!(!is_layout_full_paint_invalidation_reason(reason));
        }
    }

    #[test]
    fn all_lists_every_reason_once_in_order() {
        for (index, reason) in PaintInvalidationReason::ALL.iter().enumerate() {
            assert_eq!(*reason as usize, index);
        }
    }
}
