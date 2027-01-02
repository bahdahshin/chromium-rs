// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/reverse_spiral_iterator.h` and `.cc`.
//!
//! The C++ default constructor leaves the direction, the deltas and the step
//! counts uninitialized. Here they are set to the values of the
//! non-default constructor with an empty rect, so that advancing an empty
//! iterator leaves it empty, as it does in C++.

use crate::index_rect::IndexRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Left,
    Up,
    Right,
    Down,
}

impl Direction {
    /// `(direction_ + 1) % 4`: left, up, right, down, left.
    const fn next(self) -> Self {
        match self {
            Self::Left => Self::Up,
            Self::Up => Self::Right,
            Self::Right => Self::Down,
            Self::Down => Self::Left,
        }
    }
}

/// `cc::ReverseSpiralIterator`. It walks the indices of the `consider` rect
/// that are outside the `around` rect, in a spiral that goes outwards from
/// the `around` rect, in reverse. Indices inside `ignore` are skipped.
#[derive(Clone, Debug)]
pub struct ReverseSpiralIterator {
    around_index_rect: IndexRect,
    consider_index_rect: IndexRect,
    ignore_index_rect: IndexRect,
    index_x: i32,
    index_y: i32,
    direction: Direction,
    delta_x: i32,
    delta_y: i32,
    current_step: i32,
    horizontal_step_count: i32,
    vertical_step_count: i32,
}

impl Default for ReverseSpiralIterator {
    /// `ReverseSpiralIterator()`: an empty iterator. The index is `(-1, -1)`.
    fn default() -> Self {
        let empty = IndexRect::new(-1, -1, -1, -1);
        Self {
            around_index_rect: empty,
            consider_index_rect: empty,
            ignore_index_rect: empty,
            index_x: -1,
            index_y: -1,
            direction: Direction::Left,
            delta_x: 0,
            delta_y: 0,
            current_step: 0,
            horizontal_step_count: 0,
            vertical_step_count: 0,
        }
    }
}

impl ReverseSpiralIterator {
    /// `ReverseSpiralIterator(around, consider, ignore)`. The iterator is
    /// already at its first index, or is invalid when there is none.
    pub fn new(
        around_index_rect: IndexRect,
        consider_index_rect: IndexRect,
        ignore_index_rect: IndexRect,
    ) -> Self {
        // Figure out the maximum distance from the around edge to consider edge.
        let mut max_distance = 0;
        max_distance = max_distance.max(
            around_index_rect
                .top()
                .saturating_sub(consider_index_rect.top()),
        );
        max_distance = max_distance.max(
            around_index_rect
                .left()
                .saturating_sub(consider_index_rect.left()),
        );
        max_distance = max_distance.max(
            consider_index_rect
                .bottom()
                .saturating_sub(around_index_rect.bottom()),
        );
        max_distance = max_distance.max(
            consider_index_rect
                .right()
                .saturating_sub(around_index_rect.right()),
        );

        // The step count is the length of the edge
        // (around_index_rect_.num_indices_x()) plus twice the max distance to pad
        // (to the right and to the left). This way the initial rect is the size
        // proportional to the center, but big enough to cover the consider rect.
        let vertical_step_count = around_index_rect
            .num_indices_y()
            .saturating_add(max_distance.saturating_mul(2));
        let horizontal_step_count = around_index_rect
            .num_indices_x()
            .saturating_add(max_distance.saturating_mul(2));

        // Start with one to the right of the padded around rect.
        let index_x = around_index_rect
            .right()
            .saturating_add(max_distance)
            .saturating_add(1);
        let index_y = around_index_rect.bottom().saturating_add(max_distance);

        let mut iterator = Self {
            around_index_rect,
            consider_index_rect,
            ignore_index_rect,
            index_x,
            index_y,
            direction: Direction::Left,
            delta_x: -1,
            delta_y: 0,
            current_step: 0,
            horizontal_step_count,
            vertical_step_count,
        };
        // The current index is outside a valid tile, so advance immediately.
        iterator.advance();
        iterator
    }

    /// `operator bool`: true while the iterator is at an index.
    pub const fn is_valid(&self) -> bool {
        self.index_x != -1 && self.index_y != -1
    }

    pub const fn index_x(&self) -> i32 {
        self.index_x
    }

    pub const fn index_y(&self) -> i32 {
        self.index_y
    }

    /// `operator++`: moves to the next index of the spiral, or makes the
    /// iterator invalid after the last one.
    pub fn advance(&mut self) {
        while !self.around_index_rect.contains(self.index_x, self.index_y) {
            if self.needs_direction_switch() {
                self.switch_direction();
            }
            self.index_x = self.index_x.saturating_add(self.delta_x);
            self.index_y = self.index_y.saturating_add(self.delta_y);
            self.current_step += 1;

            if self.around_index_rect.contains(self.index_x, self.index_y) {
                break;
            } else if self
                .consider_index_rect
                .contains(self.index_x, self.index_y)
            {
                // If the tile is in the consider rect but not in ignore rect, then
                // it's a valid tile to visit.
                if !self.ignore_index_rect.contains(self.index_x, self.index_y) {
                    break;
                }

                // Steps needed to reach the very edge of the ignore rect, while
                // remaining inside it (so that the continue would take us outside).
                let steps_to_edge = match self.direction {
                    Direction::Up => self.index_y.saturating_sub(self.ignore_index_rect.top()),
                    Direction::Left => self.index_x.saturating_sub(self.ignore_index_rect.left()),
                    Direction::Down => self.ignore_index_rect.bottom().saturating_sub(self.index_y),
                    Direction::Right => self.ignore_index_rect.right().saturating_sub(self.index_x),
                };

                // We need to switch directions in |max_steps|.
                let max_steps = self.current_step_count().saturating_sub(self.current_step);
                let steps_to_take = steps_to_edge.min(max_steps);
                debug_assert!(steps_to_take >= 0);
                self.index_x = self
                    .index_x
                    .saturating_add(steps_to_take.saturating_mul(self.delta_x));
                self.index_y = self
                    .index_y
                    .saturating_add(steps_to_take.saturating_mul(self.delta_y));
                self.current_step = self.current_step.saturating_add(steps_to_take);
            } else {
                // We're not in the consider rect.
                let max_steps = self.current_step_count().saturating_sub(self.current_step);
                let mut steps_to_take = max_steps;

                // We might hit the consider rect before needing to switch
                // directions: update steps to take.
                match self.direction {
                    Direction::Up => {
                        if self.consider_index_rect.valid_column(self.index_x)
                            && self.consider_index_rect.bottom() < self.index_y
                        {
                            steps_to_take = self
                                .index_y
                                .saturating_sub(self.consider_index_rect.bottom())
                                .saturating_sub(1);
                        }
                    }
                    Direction::Left => {
                        if self.consider_index_rect.valid_row(self.index_y)
                            && self.consider_index_rect.right() < self.index_x
                        {
                            steps_to_take = self
                                .index_x
                                .saturating_sub(self.consider_index_rect.right())
                                .saturating_sub(1);
                        }
                    }
                    Direction::Down => {
                        if self.consider_index_rect.valid_column(self.index_x)
                            && self.consider_index_rect.top() > self.index_y
                        {
                            steps_to_take = self
                                .consider_index_rect
                                .top()
                                .saturating_sub(self.index_y)
                                .saturating_sub(1);
                        }
                    }
                    Direction::Right => {
                        if self.consider_index_rect.valid_row(self.index_y)
                            && self.consider_index_rect.left() > self.index_x
                        {
                            steps_to_take = self
                                .consider_index_rect
                                .left()
                                .saturating_sub(self.index_x)
                                .saturating_sub(1);
                        }
                    }
                }

                steps_to_take = steps_to_take.min(max_steps);
                debug_assert!(steps_to_take >= 0);
                self.index_x = self
                    .index_x
                    .saturating_add(steps_to_take.saturating_mul(self.delta_x));
                self.index_y = self
                    .index_y
                    .saturating_add(steps_to_take.saturating_mul(self.delta_y));
                self.current_step = self.current_step.saturating_add(steps_to_take);
            }
        }

        // Once we enter the around rect, we're done.
        if self.around_index_rect.contains(self.index_x, self.index_y) {
            self.index_x = -1;
            self.index_y = -1;
        }
    }

    /// `current_step_count()`: the vertical count for the up and down
    /// directions, the horizontal count otherwise.
    fn current_step_count(&self) -> i32 {
        match self.direction {
            Direction::Up | Direction::Down => self.vertical_step_count,
            Direction::Left | Direction::Right => self.horizontal_step_count,
        }
    }

    fn needs_direction_switch(&self) -> bool {
        self.current_step >= self.current_step_count()
    }

    fn switch_direction(&mut self) {
        // delta_x_ and delta_y_ always remain between -1 and 1.
        let new_delta_y = self.delta_x;
        self.delta_x = -self.delta_y;
        self.delta_y = new_delta_y;
        self.current_step = 0;
        self.direction = self.direction.next();

        if self.direction == Direction::Up || self.direction == Direction::Down {
            self.vertical_step_count -= 1;
            self.horizontal_step_count -= 1;
            // We should always end up in an around rect at some point. Since the
            // direction is now vertical, we have to ensure that we will advance.
            debug_assert!(self.horizontal_step_count >= 1);
            debug_assert!(self.vertical_step_count >= 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ReverseSpiralIterator;
    use crate::index_rect::IndexRect;

    fn collect(around: IndexRect, consider: IndexRect, ignore: IndexRect) -> Vec<(i32, i32)> {
        let mut visited = Vec::new();
        let mut iterator = ReverseSpiralIterator::new(around, consider, ignore);
        while iterator.is_valid() {
            visited.push((iterator.index_x(), iterator.index_y()));
            iterator.advance();
        }
        visited
    }

    #[test]
    fn default_iterator_is_invalid_and_stays_invalid() {
        let mut iterator = ReverseSpiralIterator::default();
        assert!(!iterator.is_valid());
        assert_eq!(-1, iterator.index_x());
        assert_eq!(-1, iterator.index_y());
        iterator.advance();
        assert!(!iterator.is_valid());
    }

    #[test]
    fn consider_equal_to_around_visits_nothing() {
        let rect = IndexRect::new(0, 2, 0, 2);
        assert!(collect(rect, rect, IndexRect::new(-1, -1, -1, -1)).is_empty());
    }

    #[test]
    fn visits_the_ring_around_the_center_in_reverse_spiral_order() {
        // The around rect is the single index (1, 1). The consider rect is
        // the 3x3 block around it, so the eight outer indices are visited.
        let around = IndexRect::new(1, 1, 1, 1);
        let consider = IndexRect::new(0, 2, 0, 2);
        let visited = collect(around, consider, IndexRect::new(-1, -1, -1, -1));
        assert_eq!(8, visited.len());
        let mut sorted = visited.clone();
        sorted.sort_unstable();
        let mut expected = vec![
            (0, 0),
            (0, 1),
            (0, 2),
            (1, 0),
            (1, 2),
            (2, 0),
            (2, 1),
            (2, 2),
        ];
        expected.sort_unstable();
        assert_eq!(expected, sorted);
        // The iterator starts one index right of the padded around rect, and
        // the first step goes left onto the consider rect.
        assert_eq!((2, 2), visited[0]);
        assert_eq!((1, 2), visited[1]);
        for (x, y) in &visited {
            assert!(consider.contains(*x, *y));
            assert!(!around.contains(*x, *y));
        }
    }

    #[test]
    fn ignored_indices_are_not_visited() {
        let around = IndexRect::new(1, 1, 1, 1);
        let consider = IndexRect::new(0, 2, 0, 2);
        let ignore = IndexRect::new(0, 0, 0, 2);
        let visited = collect(around, consider, ignore);
        assert_eq!(5, visited.len());
        for (x, y) in &visited {
            assert!(!ignore.contains(*x, *y));
        }
    }
}
