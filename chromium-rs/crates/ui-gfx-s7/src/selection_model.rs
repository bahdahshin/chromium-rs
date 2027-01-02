// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The logical selection and visual caret position, `gfx::SelectionModel`
//! (`ui/gfx/selection_model.h` and `.cc`).

use ui_gfx_s1::range::Range;

/// A visual direction of motion of the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisualCursorDirection {
    Left,
    Right,
    Up,
    Down,
}

/// A logical direction of motion of the cursor, which is also the caret
/// affinity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicalCursorDirection {
    Backward,
    Forward,
}

/// The logical selection and the visual position of the cursor.
///
/// The logical selection is a [`Range`]. Its end is the caret position. The
/// caret affinity says to which character the caret is bound for display,
/// which matters only in bidi text at run boundaries. Secondary selections do
/// not overlap each other or the primary selection.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionModel {
    // Logical selection. The logical caret position is the end of the selection.
    selection: Range,
    // Secondary selections not associated with the cursor. Do not overlap.
    secondary_selections: Vec<Range>,
    // The logical direction from the caret position to the character it is
    // attached to for display purposes.
    caret_affinity: LogicalCursorDirection,
}

impl Default for SelectionModel {
    /// A caret at position 0 with backward affinity and no secondary
    /// selections.
    fn default() -> Self {
        Self {
            selection: Range::default(),
            secondary_selections: Vec::new(),
            caret_affinity: LogicalCursorDirection::Backward,
        }
    }
}

impl SelectionModel {
    /// Creates a caret at `position`, without a selection.
    pub fn new(position: u32, affinity: LogicalCursorDirection) -> Self {
        Self {
            selection: Range::at_position(position as usize).unwrap_or_default(),
            secondary_selections: Vec::new(),
            caret_affinity: affinity,
        }
    }

    /// Creates a selection, which may be empty. The caret is at the end of
    /// the range.
    pub fn from_range(selection: Range, affinity: LogicalCursorDirection) -> Self {
        Self {
            selection,
            secondary_selections: Vec::new(),
            caret_affinity: affinity,
        }
    }

    /// Creates a model from several selections, which may be empty but do
    /// not overlap. The first range is the primary selection and sets the
    /// caret. An empty list gives the default model with a caret at 0.
    pub fn from_ranges(selections: &[Range], affinity: LogicalCursorDirection) -> Self {
        let mut model = Self {
            selection: selections.first().copied().unwrap_or_default(),
            secondary_selections: Vec::new(),
            caret_affinity: affinity,
        };
        for selection in selections.iter().skip(1) {
            model.add_secondary_selection(*selection);
        }
        model
    }

    /// Adds a secondary selection. It should overlap with neither the primary
    /// nor the other secondary selections.
    pub fn add_secondary_selection(&mut self, selection: Range) {
        debug_assert!(self
            .get_all_selections()
            .iter()
            .all(|s| !selection.intersects(s)));
        self.secondary_selections.push(selection);
    }

    /// The primary selection.
    pub fn selection(&self) -> &Range {
        &self.selection
    }

    /// The caret position, which is the end of the primary selection.
    pub fn caret_pos(&self) -> usize {
        self.selection.end()
    }

    /// The caret affinity.
    pub fn caret_affinity(&self) -> LogicalCursorDirection {
        self.caret_affinity
    }

    /// The secondary selections.
    pub fn secondary_selections(&self) -> &[Range] {
        &self.secondary_selections
    }

    /// The primary selection followed by the secondary selections.
    pub fn get_all_selections(&self) -> Vec<Range> {
        let mut selections = Vec::with_capacity(1 + self.secondary_selections.len());
        selections.push(self.selection);
        selections.extend(self.secondary_selections.iter().copied());
        selections
    }

    /// Sets the start of the primary selection. Generally this should not be
    /// changed without considering the effect on the caret affinity.
    pub fn set_selection_start(&mut self, pos: u32) {
        // A u32 always fits in a Range bound, so the result is always true.
        let _ = self.selection.set_start(pos as usize);
    }

    /// Formats the model, as `SelectionModel::ToString`.
    pub fn to_string_cc(&self) -> String {
        let mut out = String::from("{");
        if self.selection.is_empty() {
            out.push_str(&self.caret_pos().to_string());
        } else {
            out.push_str(&self.selection.to_string());
        }
        let backward = self.caret_affinity == LogicalCursorDirection::Backward;
        out.push_str(if backward { ",BACKWARD" } else { ",FORWARD" });
        for selection in &self.secondary_selections {
            out.push(',');
            if selection.is_empty() {
                out.push_str(&selection.end().to_string());
            } else {
                out.push_str(&selection.to_string());
            }
        }
        out.push('}');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(start: usize, end: usize) -> Range {
        Range::try_new(start, end).expect("test bounds fit in 32 bits")
    }

    #[test]
    fn construction() {
        {
            let model = SelectionModel::default();
            assert_eq!(*model.selection(), r(0, 0));
            assert_eq!(model.caret_pos(), 0);
            assert!(model.secondary_selections().is_empty());
        }
        {
            let model = SelectionModel::new(5, LogicalCursorDirection::Forward);
            assert_eq!(*model.selection(), r(5, 5));
            assert_eq!(model.caret_pos(), 5);
            assert!(model.secondary_selections().is_empty());
        }
        {
            let model = SelectionModel::from_range(r(3, 2), LogicalCursorDirection::Backward);
            assert_eq!(*model.selection(), r(3, 2));
            assert_eq!(model.caret_pos(), 2);
            assert!(model.secondary_selections().is_empty());
        }
        {
            let model = SelectionModel::from_ranges(
                &[r(2, 3), r(5, 5), r(1, 0)],
                LogicalCursorDirection::Backward,
            );
            assert_eq!(*model.selection(), r(2, 3));
            assert_eq!(model.caret_pos(), 3);
            assert_eq!(model.secondary_selections(), &[r(5, 5), r(1, 0)]);
        }
    }

    #[test]
    fn from_ranges_with_no_ranges_is_the_default() {
        let model = SelectionModel::from_ranges(&[], LogicalCursorDirection::Forward);
        assert_eq!(*model.selection(), r(0, 0));
        assert_eq!(model.caret_affinity(), LogicalCursorDirection::Forward);
        assert!(model.secondary_selections().is_empty());
    }

    #[test]
    fn add_secondary_selection() {
        let mut model = SelectionModel::default();
        model.add_secondary_selection(r(5, 6));
        model.add_secondary_selection(r(7, 6));
        model.add_secondary_selection(r(8, 8));
        assert_eq!(*model.selection(), r(0, 0));
        assert_eq!(model.caret_pos(), 0);
        assert_eq!(model.secondary_selections(), &[r(5, 6), r(7, 6), r(8, 8)]);
    }

    #[test]
    fn get_all_selections() {
        let mut model = SelectionModel::from_range(r(3, 2), LogicalCursorDirection::Backward);
        model.add_secondary_selection(r(5, 6));
        model.add_secondary_selection(r(7, 6));
        model.add_secondary_selection(r(8, 8));
        assert_eq!(
            model.get_all_selections(),
            vec![r(3, 2), r(5, 6), r(7, 6), r(8, 8)]
        );
    }

    #[test]
    fn equality_operators() {
        let mut model = SelectionModel::from_range(r(3, 2), LogicalCursorDirection::Backward);
        model.add_secondary_selection(r(5, 6));
        model.add_secondary_selection(r(7, 6));
        model.add_secondary_selection(r(8, 8));
        // Equal.
        assert_eq!(
            model,
            SelectionModel::from_ranges(
                &[r(3, 2), r(5, 6), r(7, 6), r(8, 8)],
                LogicalCursorDirection::Backward
            )
        );
        // Unequal selection.
        assert_ne!(
            model,
            SelectionModel::from_ranges(
                &[r(3, 3), r(5, 6), r(7, 6), r(8, 8)],
                LogicalCursorDirection::Backward
            )
        );
        // Unequal secondary selections.
        assert_ne!(
            model,
            SelectionModel::from_ranges(
                &[r(3, 2), r(5, 6), r(7, 6), r(9, 8)],
                LogicalCursorDirection::Backward
            )
        );
        // Unequal cursor affinity.
        assert_ne!(
            model,
            SelectionModel::from_ranges(
                &[r(3, 2), r(5, 6), r(7, 6), r(8, 8)],
                LogicalCursorDirection::Forward
            )
        );
    }

    #[test]
    fn to_string() {
        let mut model = SelectionModel::from_range(r(3, 2), LogicalCursorDirection::Backward);
        model.add_secondary_selection(r(5, 6));
        model.add_secondary_selection(r(7, 6));
        model.add_secondary_selection(r(8, 8));
        assert_eq!(model.to_string_cc(), "{{3,2},BACKWARD,{5,6},{7,6},8}");
    }

    #[test]
    fn set_selection_start_moves_the_start_only() {
        let mut model = SelectionModel::from_range(r(3, 7), LogicalCursorDirection::Forward);
        model.set_selection_start(1);
        assert_eq!(*model.selection(), r(1, 7));
        assert_eq!(model.caret_pos(), 7);
        assert_eq!(model.caret_affinity(), LogicalCursorDirection::Forward);
    }
}
