// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/models/list_selection_model.{h,cc}`.
//!
//! The selection is a sorted set of indices, as `base::flat_set` is in C++.

use std::collections::BTreeSet;

/// The selected indices, in ascending order.
pub type SelectedIndices = BTreeSet<usize>;

/// The index after an insertion at `insert_position`.
fn index_after_insertion(insert_position: usize, original_index: usize) -> usize {
    if original_index >= insert_position {
        original_index.wrapping_add(1)
    } else {
        original_index
    }
}

fn opt_index_after_insertion(
    insert_position: usize,
    original_index: Option<usize>,
) -> Option<usize> {
    original_index.map(|index| index_after_insertion(insert_position, index))
}

/// The index after the removal at `remove_position`, or `None` if that item
/// was removed.
fn index_after_removal(remove_position: usize, original_index: usize) -> Option<usize> {
    if original_index == remove_position {
        return None;
    }
    if original_index > remove_position {
        return Some(original_index.wrapping_sub(1));
    }
    Some(original_index)
}

fn opt_index_after_removal(remove_position: usize, original_index: Option<usize>) -> Option<usize> {
    original_index.and_then(|index| index_after_removal(remove_position, index))
}

fn index_after_move(
    source_position: usize,
    destination_position: usize,
    range_size: usize,
    original_index: Option<usize>,
) -> Option<usize> {
    assert!(
        destination_position <= source_position,
        "Move: destination must not be after the source"
    );
    let original_index = original_index?;
    if destination_position <= original_index
        && original_index < source_position.wrapping_add(range_size)
    {
        if original_index < source_position {
            return Some(original_index.wrapping_add(range_size));
        } else {
            return Some(
                original_index.wrapping_sub(source_position.wrapping_sub(destination_position)),
            );
        }
    }
    Some(original_index)
}

/// Tracks a selection in a list: the selected indices, the active index and
/// the anchor of a range selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListSelectionModel {
    selected_indices: SelectedIndices,
    active: Option<usize>,
    anchor: Option<usize>,
}

impl ListSelectionModel {
    /// Creates an empty selection with no active index and no anchor.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the anchor index.
    pub fn set_anchor(&mut self, anchor: Option<usize>) {
        self.anchor = anchor;
    }

    /// Returns the anchor index.
    pub fn anchor(&self) -> Option<usize> {
        self.anchor
    }

    /// Sets the active index.
    pub fn set_active(&mut self, active: Option<usize>) {
        self.active = active;
    }

    /// Returns the active index.
    pub fn active(&self) -> Option<usize> {
        self.active
    }

    /// Returns true if nothing is selected.
    pub fn empty(&self) -> bool {
        self.selected_indices.is_empty()
    }

    /// Returns the number of selected indices.
    pub fn size(&self) -> usize {
        self.selected_indices.len()
    }

    /// Shifts the indices at or after `index` up by one, as after an insertion.
    pub fn increment_from(&mut self, index: usize) {
        self.selected_indices = self
            .selected_indices
            .iter()
            .map(|&selected| index_after_insertion(index, selected))
            .collect();
        self.anchor = opt_index_after_insertion(index, self.anchor);
        self.set_active(opt_index_after_insertion(index, self.active));
    }

    /// Shifts the indices after `index` down by one, as after a removal. The
    /// removed index itself leaves the selection.
    pub fn decrement_from(&mut self, index: usize) {
        self.selected_indices = self
            .selected_indices
            .iter()
            .filter_map(|&selected| index_after_removal(index, selected))
            .collect();
        self.anchor = opt_index_after_removal(index, self.anchor);
        self.set_active(opt_index_after_removal(index, self.active));
    }

    /// Selects only `index` (or nothing), and makes it the anchor and active
    /// index.
    pub fn set_selected_index(&mut self, index: Option<usize>) {
        self.anchor = index;
        self.set_active(index);
        self.selected_indices.clear();
        if let Some(index) = index {
            self.selected_indices.insert(index);
        }
    }

    /// Returns true if `index` is selected.
    pub fn is_selected(&self, index: usize) -> bool {
        self.selected_indices.contains(&index)
    }

    /// Adds `index` to the selection.
    pub fn add_index_to_selection(&mut self, index: usize) {
        self.selected_indices.insert(index);
    }

    /// Adds the indices from `index_start` to `index_end`, both included.
    ///
    /// # Panics
    ///
    /// Panics if `index_start` is after `index_end`.
    pub fn add_index_range_to_selection(&mut self, index_start: usize, index_end: usize) {
        assert!(index_start <= index_end, "CHECK_LE(index_start, index_end)");
        if index_start == index_end {
            return self.add_index_to_selection(index_start);
        }
        self.selected_indices.extend(index_start..=index_end);
    }

    /// Removes `index` from the selection.
    pub fn remove_index_from_selection(&mut self, index: usize) {
        self.selected_indices.remove(&index);
    }

    /// Selects the range from the anchor to `index`, both included. Without an
    /// anchor, selects only `index`.
    pub fn set_selection_from_anchor_to(&mut self, index: usize) {
        match self.anchor {
            None => self.set_selected_index(Some(index)),
            Some(anchor) => {
                let min = index.min(anchor);
                let max = index.max(anchor);
                self.selected_indices = (min..=max).collect();
                self.set_active(Some(index));
            }
        }
    }

    /// Adds the range from the anchor to `index` to the selection. Without an
    /// anchor, selects only `index`.
    pub fn add_selection_from_anchor_to(&mut self, index: usize) {
        match self.anchor {
            None => self.set_selected_index(Some(index)),
            Some(anchor) => {
                let min = index.min(anchor);
                let max = index.max(anchor);
                self.selected_indices.extend(min..=max);
                self.set_active(Some(index));
            }
        }
    }

    /// Moves a run of `length` selected items from `old_index` to `new_index`,
    /// and moves the anchor and the active index with them.
    ///
    /// # Panics
    ///
    /// Panics if `old_index` equals `new_index`, or if `length` is zero.
    pub fn move_items(&mut self, old_index: usize, new_index: usize, length: usize) {
        assert_ne!(old_index, new_index, "CHECK_NE(old_index, new_index)");
        assert!(length > 0, "CHECK_GT(length, 0)");
        if new_index > old_index {
            self.move_items(
                old_index.wrapping_add(length),
                old_index,
                new_index.wrapping_sub(old_index),
            );
            return;
        }
        self.anchor = index_after_move(old_index, new_index, length, self.anchor);
        let active = index_after_move(old_index, new_index, length, self.active);
        self.set_active(active);

        // The sorted selection, with the items in the moved range shifted.
        let mut values: Vec<usize> = self.selected_indices.iter().copied().collect();
        let low = values.partition_point(|&value| value < new_index);
        let high =
            low + values[low..].partition_point(|&value| value < old_index.wrapping_add(length));
        let middle = low + values[low..high].partition_point(|&value| value < old_index);
        let pivot_value = new_index.wrapping_add(length);
        for value in &mut values[low..middle] {
            *value = value.wrapping_add(length);
            assert!(pivot_value <= *value, "CHECK_LE(pivot_value, *it)");
            assert!(
                *value < old_index.wrapping_add(length),
                "CHECK_LT(*it, old_index + length)"
            );
        }
        let shift = old_index.wrapping_sub(new_index);
        for value in &mut values[middle..high] {
            *value = value.wrapping_sub(shift);
            assert!(new_index <= *value, "CHECK_LE(new_index, *it)");
            assert!(*value < pivot_value, "CHECK_LT(*it, pivot_value)");
        }
        values[low..high].rotate_left(middle - low);
        self.selected_indices = values.into_iter().collect();
    }

    /// Clears the selection, the active index and the anchor.
    pub fn clear(&mut self) {
        self.anchor = None;
        self.active = None;
        self.selected_indices.clear();
    }

    /// Returns the selected indices in ascending order.
    pub fn selected_indices(&self) -> &SelectedIndices {
        &self.selected_indices
    }
}

/// Formats as `active=N anchor=N selection=N N`, with `<none>` for an absent
/// index, like `ListSelectionModel::ToString`.
impl std::fmt::Display for ListSelectionModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let optional_to_string = |opt: Option<usize>| match opt {
            Some(value) => value.to_string(),
            None => "<none>".to_string(),
        };
        let indices: Vec<String> = self
            .selected_indices
            .iter()
            .map(|index| index.to_string())
            .collect();
        write!(
            f,
            "active={} anchor={} selection={}",
            optional_to_string(self.active),
            optional_to_string(self.anchor),
            indices.join(" ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state() {
        let model = ListSelectionModel::new();
        assert_eq!(model.to_string(), "active=<none> anchor=<none> selection=");
        assert!(model.empty());
    }

    #[test]
    fn set_selected_index() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(2));
        assert_eq!(model.to_string(), "active=2 anchor=2 selection=2");
        assert!(!model.empty());
    }

    #[test]
    fn set_selected_index_to_empty() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(None);
        assert_eq!(model.to_string(), "active=<none> anchor=<none> selection=");
        assert!(model.empty());
    }

    #[test]
    fn increment_from() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(1));
        model.increment_from(1);
        assert_eq!(model.to_string(), "active=2 anchor=2 selection=2");
        // Increment from 4. This shouldn't effect the selection as its past the
        // end of the selection.
        model.increment_from(4);
        assert_eq!(model.to_string(), "active=2 anchor=2 selection=2");
    }

    #[test]
    fn decrement_from() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(2));
        model.decrement_from(0);
        assert_eq!(model.to_string(), "active=1 anchor=1 selection=1");
        // Shift down from 1. As the selection as the index being removed, this
        // should clear the selection.
        model.decrement_from(1);
        assert_eq!(model.to_string(), "active=<none> anchor=<none> selection=");
        // Reset the selection to 2, and shift down from 4. This shouldn't do
        // anything.
        model.set_selected_index(Some(2));
        model.decrement_from(4);
        assert_eq!(model.to_string(), "active=2 anchor=2 selection=2");
    }

    #[test]
    fn is_selected() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(2));
        assert!(!model.is_selected(0));
        assert!(model.is_selected(2));
    }

    #[test]
    fn add_index_to_selected() {
        let mut model = ListSelectionModel::new();
        model.add_index_to_selection(2);
        assert_eq!(model.to_string(), "active=<none> anchor=<none> selection=2");
        model.add_index_to_selection(4);
        assert_eq!(
            model.to_string(),
            "active=<none> anchor=<none> selection=2 4"
        );
    }

    #[test]
    fn add_index_range_to_selection() {
        let mut model = ListSelectionModel::new();
        model.add_index_range_to_selection(2, 3);
        assert_eq!(
            model.to_string(),
            "active=<none> anchor=<none> selection=2 3"
        );
        model.add_index_range_to_selection(4, 5);
        assert_eq!(
            model.to_string(),
            "active=<none> anchor=<none> selection=2 3 4 5"
        );
        model.add_index_range_to_selection(1, 1);
        assert_eq!(
            model.to_string(),
            "active=<none> anchor=<none> selection=1 2 3 4 5"
        );
    }

    #[test]
    fn remove_index_from_selection() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(2));
        model.add_index_to_selection(4);
        assert_eq!(model.to_string(), "active=2 anchor=2 selection=2 4");
        model.remove_index_from_selection(4);
        assert_eq!(model.to_string(), "active=2 anchor=2 selection=2");
        model.remove_index_from_selection(2);
        assert_eq!(model.to_string(), "active=2 anchor=2 selection=");
    }

    #[test]
    fn set_selection_from_anchor_to() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(2));
        model.set_selection_from_anchor_to(7);
        assert_eq!(model.to_string(), "active=7 anchor=2 selection=2 3 4 5 6 7");
        model.clear();
        model.set_selected_index(Some(7));
        model.set_selection_from_anchor_to(2);
        assert_eq!(model.to_string(), "active=2 anchor=7 selection=2 3 4 5 6 7");
        model.clear();
        model.set_selection_from_anchor_to(7);
        assert_eq!(model.to_string(), "active=7 anchor=7 selection=7");
    }

    #[test]
    fn clear() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(2));
        model.clear();
        assert_eq!(model.to_string(), "active=<none> anchor=<none> selection=");
    }

    #[test]
    fn move_to_left() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(0));
        model.add_index_to_selection(4);
        model.add_index_to_selection(10);
        model.set_anchor(Some(4));
        model.set_active(Some(4));
        assert_eq!(model.to_string(), "active=4 anchor=4 selection=0 4 10");
        model.move_items(4, 0, 1);
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 1 10");
        model.move_items(25, 1, 5);
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 6 15");
        model.move_items(5, 1, 2);
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 2 15");
        model.move_items(2, 0, 4);
        assert_eq!(model.to_string(), "active=4 anchor=4 selection=0 4 15");
        model.move_items(1, 2, 1);
        assert_eq!(model.to_string(), "active=4 anchor=4 selection=0 4 15");
        model.move_items(100, 5, 100000);
        assert_eq!(model.to_string(), "active=4 anchor=4 selection=0 4 100015");
        model.move_items(4, 0, 200000);
        assert_eq!(
            model.to_string(),
            "active=0 anchor=0 selection=0 100011 200000"
        );
        model.move_items(100011, 1, 1);
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 1 200000");
        model.move_items(200000, 1, 1);
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 1 2");
        model.add_index_to_selection(4);
        model.add_index_to_selection(3);
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 1 2 3 4");
        model.move_items(3, 0, 3);
        assert_eq!(model.to_string(), "active=3 anchor=3 selection=0 1 3 4 5");
        model.move_items(3, 1, 10);
        assert_eq!(model.to_string(), "active=1 anchor=1 selection=0 1 2 3 11");
    }

    #[test]
    fn move_to_right() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(0));
        model.add_index_to_selection(4);
        model.add_index_to_selection(10);
        model.set_anchor(Some(0));
        model.set_active(Some(0));
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 4 10");
        model.move_items(0, 3, 1);
        assert_eq!(model.to_string(), "active=3 anchor=3 selection=3 4 10");
        model.move_items(2, 4, 4);
        assert_eq!(model.to_string(), "active=5 anchor=5 selection=5 6 10");
        model.move_items(5, 6, 1);
        assert_eq!(model.to_string(), "active=6 anchor=6 selection=5 6 10");
        model.move_items(5, 6, 2);
        assert_eq!(model.to_string(), "active=7 anchor=7 selection=6 7 10");
        model.move_items(1, 2, 3);
        assert_eq!(model.to_string(), "active=7 anchor=7 selection=6 7 10");
        model.move_items(1, 6, 4);
        assert_eq!(model.to_string(), "active=3 anchor=3 selection=2 3 10");
        model.move_items(0, 7000000, 3);
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 7 7000002");
        model.move_items(10, 30, 7000000);
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 7 7000022");
        model.add_index_to_selection(10);
        model.add_index_to_selection(20);
        model.add_index_to_selection(21);
        assert_eq!(
            model.to_string(),
            "active=0 anchor=0 selection=0 7 10 20 21 7000022"
        );
        model.move_items(22, 9000000, 7000000);
        assert_eq!(
            model.to_string(),
            "active=0 anchor=0 selection=0 7 10 20 21 22"
        );
        model.move_items(0, 10, 10);
        assert_eq!(
            model.to_string(),
            "active=10 anchor=10 selection=0 10 17 20 21 22"
        );
        model.move_items(1, 10, 10);
        assert_eq!(
            model.to_string(),
            "active=19 anchor=19 selection=0 7 19 20 21 22"
        );
    }

    #[test]
    fn copy() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(0));
        model.add_index_to_selection(4);
        model.add_index_to_selection(10);
        assert_eq!(model.to_string(), "active=0 anchor=0 selection=0 4 10");
        let model2 = model.clone();
        assert_eq!(model2.to_string(), "active=0 anchor=0 selection=0 4 10");
    }

    #[test]
    fn add_selection_from_anchor_to() {
        let mut model = ListSelectionModel::new();
        model.set_selected_index(Some(2));
        model.add_selection_from_anchor_to(4);
        assert_eq!(model.to_string(), "active=4 anchor=2 selection=2 3 4");
        model.add_selection_from_anchor_to(0);
        assert_eq!(model.to_string(), "active=0 anchor=2 selection=0 1 2 3 4");
    }

    #[test]
    fn equals() {
        let mut model1 = ListSelectionModel::new();
        model1.set_selected_index(Some(0));
        model1.add_selection_from_anchor_to(4);
        let mut model2 = ListSelectionModel::new();
        model2.set_selected_index(Some(0));
        model2.add_selection_from_anchor_to(4);
        assert!(model1 == model2);
        assert!(model2 == model1);
        model2.set_selected_index(Some(0));
        assert!(model1 != model2);
        assert!(model2 != model1);
    }
}
