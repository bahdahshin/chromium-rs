// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/break_list.h`: a list of values that change at break positions, for
//! example the text style of each part of a string.
//!
//! The C++ class is a template over the value type. Here `T` needs `Clone` and
//! `PartialEq`, and `Default` for [`BreakList::new`]. The breaks are stored as
//! `(position, value)` pairs, and a lookup returns an index into them, where the
//! C++ returns a `const_iterator`.
//!
//! The C++ checks its invariants with `DCHECK` only in debug builds (`#ifndef
//! NDEBUG`). The same checks run here under `debug_assertions`.
//!
//! A position that does not fit in 32 bits cannot be turned into a [`Range`]
//! (which stores `u32` bounds), so [`BreakList::get_range`] returns
//! [`Range::invalid_range`] for it.

use ui_gfx_s1::range::Range;

/// A break: the position where a value starts, and the value.
pub type Break<T> = (usize, T);

/// `gfx::BreakList<T>`.
#[derive(Clone, Debug, PartialEq)]
pub struct BreakList<T> {
    breaks: Vec<Break<T>>,
    max: usize,
}

impl<T: Default> Default for BreakList<T> {
    /// `BreakList()`: a break at position 0 with the default value.
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Default> BreakList<T> {
    /// `BreakList()`: a break at position 0 with the default value.
    pub fn new() -> Self {
        Self::with_value(T::default())
    }
}

impl<T> BreakList<T> {
    /// `explicit BreakList(T value)`: a break at position 0 with `value`.
    pub fn with_value(value: T) -> Self {
        Self {
            breaks: vec![(0, value)],
            max: 0,
        }
    }

    /// `breaks()`: the breaks, in order of position.
    pub fn breaks(&self) -> &[Break<T>] {
        &self.breaks
    }

    /// `max()`: the position past the last break.
    pub fn max(&self) -> usize {
        self.max
    }

    /// `GetBreak`: the index of the break that applies at `position`, which is
    /// the last break at or before it. `position` must be less than `max`.
    /// The index is valid for [`breaks`](Self::breaks) because the list is
    /// never empty.
    pub fn get_break(&self, position: usize) -> usize {
        debug_assert!(!self.breaks.is_empty());
        debug_assert!(position < self.max);
        // The first break with a position greater than `position`, minus one.
        self.breaks
            .partition_point(|b| b.0 <= position)
            .saturating_sub(1)
    }

    /// `GetRange`: the range of the break at `index`, from its position to the
    /// position of the next break, or `max` for the last one.
    pub fn get_range(&self, index: usize) -> Range {
        debug_assert!(index < self.breaks.len());
        let start = self.breaks.get(index).map_or(0, |b| b.0);
        let end = match self.breaks.get(index + 1) {
            Some(next) => next.0,
            None => self.max,
        };
        Range::try_new(start, end).unwrap_or_else(Range::invalid_range)
    }

    /// `ClearAndSetInitialValue`: removes all breaks and sets one at position 0
    /// with `value`. Returns false, and changes nothing, when the list already
    /// has exactly that break.
    pub fn clear_and_set_initial_value(&mut self, value: T) -> bool
    where
        T: PartialEq,
    {
        // Return false if setting `value` does not change the breaks.
        if self.breaks.len() == 1 && self.breaks.first().is_some_and(|b| b.1 == value) {
            return false;
        }
        self.breaks.clear();
        self.breaks.push((0, value));
        true
    }

    /// `Reset`: removes all breaks and sets one at position 0 with the value
    /// of the break at position 0. The list must not be empty.
    pub fn reset(&mut self)
    where
        T: PartialEq + Clone,
    {
        debug_assert!(!self.breaks.is_empty());
        if let Some(value) = self.breaks.first().map(|b| b.1.clone()) {
            self.clear_and_set_initial_value(value);
        }
    }

    /// `ApplyValue`: sets `value` over `range`, which must lie in `[0, max)`.
    /// Returns true if the breaks changed. An empty or invalid range changes
    /// nothing.
    pub fn apply_value(&mut self, value: T, range: &Range) -> bool
    where
        T: PartialEq + Clone,
    {
        if !range.is_valid() || range.is_empty() {
            return false;
        }
        debug_assert!(!self.breaks.is_empty());
        debug_assert!(!range.is_reversed());
        debug_assert!(Range::try_new(0, self.max).is_some_and(|r| r.contains(range)));

        let range_start = range.start();
        let range_end = range.end();

        // Return false if setting `value` does not change the breaks.
        let start_index = self.get_break(range_start);
        if self.breaks.get(start_index).is_some_and(|b| b.1 == value)
            && self.get_range(start_index).contains(range)
        {
            return false;
        }

        // Erase any breaks in `range`, then add start and end breaks as needed.
        let mut start = start_index;
        if self.breaks.get(start).is_some_and(|b| b.0 < range_start) {
            start += 1;
        }
        let end = if range_end == self.max {
            self.breaks.len().saturating_sub(1)
        } else {
            self.get_break(range_end)
        };
        let trailing_value = match self.breaks.get(end) {
            Some(b) => b.1.clone(),
            None => return false,
        };
        let mut i = start;
        if start != self.breaks.len() {
            // The C++ erases [start, end + 1). `end + 1` is never before `start`
            // here, and is clamped to the length to stay in bounds.
            let stop = (end + 1).min(self.breaks.len()).max(start);
            self.breaks.drain(start..stop);
        }
        let prev_has_value = i > 0 && self.breaks.get(i - 1).is_some_and(|b| b.1 == value);
        if range_start == 0 || !prev_has_value {
            self.breaks.insert(i, (range_start, value.clone()));
            i += 1;
        }
        if trailing_value != value && range_end != self.max {
            self.breaks.insert(i, (range_end, trailing_value));
        }

        self.check_breaks();
        true
    }

    /// `SetMax`: sets the position past the last break and removes any breaks
    /// at or beyond it.
    pub fn set_max(&mut self, max: usize)
    where
        T: PartialEq,
    {
        if max < self.max {
            let mut i = self.get_break(max);
            if i == 0 || self.breaks.get(i).is_some_and(|b| b.0 < max) {
                i += 1;
            }
            self.breaks.truncate(i);
        }
        self.max = max;

        self.check_breaks();
    }

    /// `EqualsValueForTesting`: true if the list has one break at 0 with `value`.
    pub fn equals_value_for_testing(&self, value: &T) -> bool
    where
        T: PartialEq,
    {
        self.breaks.len() == 1
            && self
                .breaks
                .first()
                .is_some_and(|b| b.0 == 0 && b.1 == *value)
    }

    /// `EqualsForTesting`: true if the breaks are exactly `breaks`.
    pub fn equals_for_testing(&self, breaks: &[Break<T>]) -> bool
    where
        T: PartialEq,
    {
        self.breaks.as_slice() == breaks
    }

    /// `CheckBreaks`: the breaks are ordered from position 0, with no two
    /// adjacent equal values, and end before `max`.
    fn check_breaks(&self)
    where
        T: PartialEq,
    {
        #[cfg(debug_assertions)]
        {
            debug_assert!(!self.breaks.is_empty(), "BreakList cannot be empty");
            debug_assert_eq!(
                self.breaks.first().map(|b| b.0),
                Some(0),
                "The first break must be at position 0."
            );
            for pair in self.breaks.windows(2) {
                debug_assert!(pair[0].0 < pair[1].0, "Break out of order.");
                debug_assert!(pair[0].1 != pair[1].1, "Redundant break.");
            }
            if self.max > 0 {
                debug_assert!(
                    self.breaks.last().is_some_and(|b| b.0 < self.max),
                    "Break beyond max position."
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A range from `start` to `end`, for the tests.
    fn r(start: usize, end: usize) -> Range {
        Range::try_new(start, end).unwrap_or_else(|| panic!("range does not fit"))
    }

    // SkColor is a 32-bit ARGB value, and these are its SK_ColorRED and
    // SK_ColorBLACK.
    const SK_COLOR_RED: u32 = 0xFFFF_0000;
    const SK_COLOR_BLACK: u32 = 0xFF00_0000;

    #[test]
    fn clear_and_set_initial_value() {
        // Check the default values applied to new instances.
        let mut style_breaks = BreakList::with_value(false);
        assert!(style_breaks.equals_value_for_testing(&false));
        style_breaks.clear_and_set_initial_value(true);
        assert!(style_breaks.equals_value_for_testing(&true));

        // Ensure that setting values works correctly.
        let mut color_breaks = BreakList::with_value(SK_COLOR_RED);
        assert!(color_breaks.equals_value_for_testing(&SK_COLOR_RED));
        color_breaks.clear_and_set_initial_value(SK_COLOR_BLACK);
        assert!(color_breaks.equals_value_for_testing(&SK_COLOR_BLACK));
    }

    #[test]
    fn clear_and_set_initial_value_changed() {
        let mut breaks = BreakList::with_value(false);
        assert!(!breaks.clear_and_set_initial_value(false));
        assert!(breaks.clear_and_set_initial_value(true));
        assert!(!breaks.clear_and_set_initial_value(true));
        assert!(breaks.clear_and_set_initial_value(false));

        let max = 99;
        breaks.set_max(max);
        breaks.apply_value(true, &r(0, 2));
        breaks.apply_value(true, &r(3, 6));
        assert!(breaks.clear_and_set_initial_value(false));
        assert!(!breaks.clear_and_set_initial_value(false));
    }

    #[test]
    fn reset() {
        let mut breaks = BreakList::with_value(false);
        let max = 99;
        breaks.set_max(max);
        assert_eq!(breaks.breaks().len(), 1);
        breaks.apply_value(true, &r(0, 2));
        assert_eq!(breaks.breaks().len(), 2);
        breaks.reset();
        assert_eq!(breaks.breaks().len(), 1);
    }

    #[test]
    fn apply_value() {
        let mut breaks = BreakList::with_value(false);
        let max = 99;
        breaks.set_max(max);

        // Ensure ApplyValue is a no-op on invalid and empty ranges.
        breaks.apply_value(true, &Range::invalid_range());
        assert!(breaks.equals_value_for_testing(&false));
        for i in 0..3 {
            breaks.apply_value(true, &r(i, i));
            assert!(breaks.equals_value_for_testing(&false));
        }

        // Apply a value to a valid range, check breaks; repeating should be a
        // no-op.
        let expected = vec![(0, false), (2, true), (3, false)];
        for _ in 0..2 {
            breaks.apply_value(true, &r(2, 3));
            assert!(breaks.equals_for_testing(&expected));
        }

        // Ensure setting a value overrides the ranged value.
        breaks.clear_and_set_initial_value(true);
        assert!(breaks.equals_value_for_testing(&true));

        // Ensure applying a value over [0, |max|) is the same as setting a value.
        breaks.apply_value(false, &r(0, max));
        assert!(breaks.equals_value_for_testing(&false));

        // Ensure applying a value that is already applied has no effect.
        breaks.apply_value(false, &r(0, 2));
        breaks.apply_value(false, &r(3, 6));
        breaks.apply_value(false, &r(7, max));
        assert!(breaks.equals_value_for_testing(&false));

        // Ensure applying an identical neighboring value merges the ranges.
        breaks.apply_value(true, &r(0, 3));
        breaks.apply_value(true, &r(3, 6));
        breaks.apply_value(true, &r(6, max));
        assert!(breaks.equals_value_for_testing(&true));

        // Ensure applying a value with the same range overrides the ranged
        // value.
        breaks.apply_value(false, &r(2, 3));
        breaks.apply_value(true, &r(2, 3));
        assert!(breaks.equals_value_for_testing(&true));

        // Ensure applying a value with a containing range overrides contained
        // values.
        breaks.apply_value(false, &r(0, 1));
        breaks.apply_value(false, &r(2, 3));
        breaks.apply_value(true, &r(0, 3));
        assert!(breaks.equals_value_for_testing(&true));
        breaks.apply_value(false, &r(4, 5));
        breaks.apply_value(false, &r(6, 7));
        breaks.apply_value(false, &r(8, 9));
        breaks.apply_value(true, &r(4, 9));
        assert!(breaks.equals_value_for_testing(&true));

        // Ensure applying various overlapping values yields the intended results.
        breaks.apply_value(false, &r(1, 4));
        breaks.apply_value(false, &r(5, 8));
        breaks.apply_value(true, &r(0, 2));
        breaks.apply_value(true, &r(3, 6));
        breaks.apply_value(true, &r(7, max));
        let overlap = vec![(0, true), (2, false), (3, true), (6, false), (7, true)];
        assert!(breaks.equals_for_testing(&overlap));
    }

    #[test]
    fn apply_value_changed() {
        let mut breaks = BreakList::with_value(false);
        let max = 99;
        breaks.set_max(max);

        // Set two ranges.
        assert!(breaks.apply_value(true, &r(0, 5)));
        assert!(breaks.apply_value(true, &r(9, 10)));

        // Setting sub-ranges should be a no-op.
        assert!(!breaks.apply_value(true, &r(0, 2)));
        assert!(!breaks.apply_value(true, &r(1, 3)));

        // Merge the two ranges.
        assert!(breaks.apply_value(true, &r(2, 10)));

        // Setting sub-ranges should be a no-op.
        assert!(!breaks.apply_value(true, &r(0, 2)));
        assert!(!breaks.apply_value(true, &r(1, 3)));
    }

    #[test]
    fn set_max() {
        // Ensure values adjust to accommodate max position changes.
        let mut breaks = BreakList::with_value(false);
        breaks.set_max(9);
        breaks.apply_value(true, &r(0, 2));
        breaks.apply_value(true, &r(3, 6));
        breaks.apply_value(true, &r(7, 9));
        let mut expected = vec![(0, true), (2, false), (3, true), (6, false), (7, true)];
        assert!(breaks.equals_for_testing(&expected));

        // Setting a smaller max should remove any corresponding breaks.
        breaks.set_max(7);
        expected.truncate(4);
        assert!(breaks.equals_for_testing(&expected));
        breaks.set_max(4);
        expected.truncate(3);
        assert!(breaks.equals_for_testing(&expected));
        breaks.set_max(4);
        assert!(breaks.equals_for_testing(&expected));

        // Setting a larger max should not change any breaks.
        breaks.set_max(50);
        assert!(breaks.equals_for_testing(&expected));
    }

    #[test]
    fn get_break_and_range() {
        let mut breaks = BreakList::with_value(false);
        breaks.set_max(8);
        breaks.apply_value(true, &r(1, 2));
        breaks.apply_value(true, &r(4, 6));

        // (position, break index, range of that break)
        let cases = [
            (0, 0, r(0, 1)),
            (1, 1, r(1, 2)),
            (2, 2, r(2, 4)),
            (3, 2, r(2, 4)),
            (4, 3, r(4, 6)),
            (5, 3, r(4, 6)),
            (6, 4, r(6, 8)),
            (7, 4, r(6, 8)),
        ];
        for (position, break_index, range) in cases {
            let it = breaks.get_break(position);
            assert_eq!(breaks.breaks()[break_index], breaks.breaks()[it]);
            assert_eq!(breaks.get_range(it), range);
        }
    }
}
