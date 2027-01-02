// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/app_list/grid_index.h` and `.cc`: the page and slot of an item view.

use std::fmt;

/// `ash::GridIndex`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridIndex {
    /// Which page an item view is on.
    pub page: i32,
    /// Which slot in the page an item view is in.
    pub slot: i32,
}

impl Default for GridIndex {
    fn default() -> Self {
        Self { page: -1, slot: -1 }
    }
}

impl GridIndex {
    /// `GridIndex(int page, int slot)`.
    pub fn new(page: i32, slot: i32) -> Self {
        Self { page, slot }
    }

    /// Whether the page and the slot are non-negative. This does not check
    /// whether the index exists in an apps grid.
    pub fn is_valid(&self) -> bool {
        self.page >= 0 && self.slot >= 0
    }
}

impl PartialOrd for GridIndex {
    /// `operator<` compares `(page, slot)` as a tuple.
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some((self.page, self.slot).cmp(&(other.page, other.slot)))
    }
}

impl fmt::Display for GridIndex {
    /// `GridIndex::ToString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Page: {}, Slot: {}", self.page, self.slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid() {
        let index = GridIndex::default();
        assert_eq!((index.page, index.slot), (-1, -1));
        assert!(!index.is_valid());
    }

    #[test]
    fn ordering_is_by_page_then_slot() {
        assert!(GridIndex::new(0, 5) < GridIndex::new(1, 0));
        assert!(GridIndex::new(1, 0) < GridIndex::new(1, 2));
        assert_eq!(
            GridIndex::new(1, 2).partial_cmp(&GridIndex::new(1, 2)),
            Some(std::cmp::Ordering::Equal)
        );
        assert!(GridIndex::new(0, 0).is_valid());
        assert!(!GridIndex::new(0, -1).is_valid());
    }

    #[test]
    fn to_string_format() {
        assert_eq!(GridIndex::new(2, 3).to_string(), "Page: 2, Slot: 3");
    }
}
