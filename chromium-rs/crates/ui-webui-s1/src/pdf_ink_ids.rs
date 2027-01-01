// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/pdf_ink_ids.{h,cc}`.
//!
//! `base::StrongAlias` becomes a newtype with a `value()` accessor.

use std::cmp::Ordering;

macro_rules! strong_alias {
    ($(#[$meta:meta])* $name:ident, $inner:ty) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name($inner);

        impl $name {
            /// Wraps `value`.
            pub const fn new(value: $inner) -> Self {
                Self(value)
            }

            /// Returns the wrapped value.
            pub const fn value(&self) -> $inner {
                self.0
            }
        }
    };
}

strong_alias!(
    /// The ID of an ink font (`FontId`).
    FontId,
    i32
);
strong_alias!(
    /// The ID of a modeled shape added by the user.
    InkModeledShapeId,
    usize
);
strong_alias!(
    /// The ID of a stroke added by the user.
    InkStrokeId,
    usize
);
strong_alias!(
    /// The ID of text that was loaded from the document.
    InkLoadedTextId,
    usize
);
strong_alias!(
    /// The ID of text that was added by the user.
    InkTextId,
    usize
);
strong_alias!(
    /// The ID of a signature that was loaded from the document.
    InkLoadedSignatureId,
    usize
);
strong_alias!(
    /// The ID of a signature that was added by the user.
    InkSignatureId,
    usize
);

/// Any ID of an ink object. Each variant holds one of the ID types above.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdType {
    InkStroke(InkStrokeId),
    InkModeledShape(InkModeledShapeId),
    InkText(InkTextId),
    InkLoadedText(InkLoadedTextId),
    InkSignature(InkSignatureId),
    InkLoadedSignature(InkLoadedSignatureId),
}

/// The ID of a text object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextId {
    InkText(InkTextId),
    InkLoadedText(InkLoadedTextId),
}

/// The ID of a signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignatureId {
    InkSignature(InkSignatureId),
    InkLoadedSignature(InkLoadedSignatureId),
}

impl IdType {
    /// The index of the alternative, as `std::variant::index()` gives it in C++.
    fn variant_index(&self) -> usize {
        match self {
            IdType::InkStroke(_) => 0,
            IdType::InkModeledShape(_) => 1,
            IdType::InkText(_) => 2,
            IdType::InkLoadedText(_) => 3,
            IdType::InkSignature(_) => 4,
            IdType::InkLoadedSignature(_) => 5,
        }
    }
}

/// Returns the value of the ID, whatever its type. User-added ink IDs use
/// `usize`, so that they are in one chronological order.
pub fn get_id_type_value(id: &IdType) -> usize {
    match id {
        IdType::InkStroke(v) => v.value(),
        IdType::InkModeledShape(v) => v.value(),
        IdType::InkText(v) => v.value(),
        IdType::InkLoadedText(v) => v.value(),
        IdType::InkSignature(v) => v.value(),
        IdType::InkLoadedSignature(v) => v.value(),
    }
}

/// Converts a text ID to an ID of any type.
pub fn text_id_to_id_type(id: TextId) -> IdType {
    match id {
        TextId::InkText(v) => IdType::InkText(v),
        TextId::InkLoadedText(v) => IdType::InkLoadedText(v),
    }
}

/// Orders ID values first, and then by the alternative they are in.
#[derive(Clone, Copy, Debug, Default)]
pub struct IdTypeComparator;

impl IdTypeComparator {
    /// Returns true if `lhs` sorts before `rhs`.
    pub fn less(&self, lhs: &IdType, rhs: &IdType) -> bool {
        self.compare(lhs, rhs) == Ordering::Less
    }

    /// Compares two IDs the way `IdTypeComparator::operator()` does.
    pub fn compare(&self, lhs: &IdType, rhs: &IdType) -> Ordering {
        let lhs_value = get_id_type_value(lhs);
        let rhs_value = get_id_type_value(rhs);
        if lhs_value != rhs_value {
            return lhs_value.cmp(&rhs_value);
        }
        lhs.variant_index().cmp(&rhs.variant_index())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_id_type_value_returns_inner_value() {
        assert_eq!(
            get_id_type_value(&IdType::InkStroke(InkStrokeId::new(7))),
            7
        );
        assert_eq!(
            get_id_type_value(&IdType::InkModeledShape(InkModeledShapeId::new(8))),
            8
        );
        assert_eq!(get_id_type_value(&IdType::InkText(InkTextId::new(9))), 9);
        assert_eq!(
            get_id_type_value(&IdType::InkLoadedText(InkLoadedTextId::new(10))),
            10
        );
        assert_eq!(
            get_id_type_value(&IdType::InkSignature(InkSignatureId::new(11))),
            11
        );
        assert_eq!(
            get_id_type_value(&IdType::InkLoadedSignature(InkLoadedSignatureId::new(12))),
            12
        );
    }

    #[test]
    fn text_id_to_id_type_keeps_the_alternative() {
        assert_eq!(
            text_id_to_id_type(TextId::InkText(InkTextId::new(3))),
            IdType::InkText(InkTextId::new(3))
        );
        assert_eq!(
            text_id_to_id_type(TextId::InkLoadedText(InkLoadedTextId::new(4))),
            IdType::InkLoadedText(InkLoadedTextId::new(4))
        );
    }

    #[test]
    fn comparator_orders_by_value_first() {
        let comparator = IdTypeComparator;
        let stroke_5 = IdType::InkStroke(InkStrokeId::new(5));
        let text_6 = IdType::InkText(InkTextId::new(6));
        let signature_5 = IdType::InkSignature(InkSignatureId::new(5));
        assert!(comparator.less(&stroke_5, &text_6));
        assert!(!comparator.less(&text_6, &stroke_5));
        // Equal values are ordered by alternative: stroke (0) before signature (4).
        assert!(comparator.less(&stroke_5, &signature_5));
        assert!(!comparator.less(&signature_5, &stroke_5));
        assert_eq!(comparator.compare(&stroke_5, &stroke_5), Ordering::Equal);
    }

    #[test]
    fn comparator_sorts_mixed_ids_chronologically() {
        let mut ids = vec![
            IdType::InkLoadedSignature(InkLoadedSignatureId::new(2)),
            IdType::InkStroke(InkStrokeId::new(3)),
            IdType::InkText(InkTextId::new(1)),
            IdType::InkModeledShape(InkModeledShapeId::new(3)),
        ];
        ids.sort_by(|a, b| IdTypeComparator.compare(a, b));
        assert_eq!(
            ids,
            vec![
                IdType::InkText(InkTextId::new(1)),
                IdType::InkLoadedSignature(InkLoadedSignatureId::new(2)),
                IdType::InkStroke(InkStrokeId::new(3)),
                IdType::InkModeledShape(InkModeledShapeId::new(3)),
            ]
        );
    }

    #[test]
    fn strong_alias_default_is_zero() {
        assert_eq!(FontId::default().value(), 0);
        assert_eq!(InkStrokeId::default().value(), 0);
    }
}
