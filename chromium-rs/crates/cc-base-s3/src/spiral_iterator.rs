// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/spiral_iterator.h` and `spiral_iterator.cc`.

use cc_base_s2::index_rect::IndexRect;

/// The direction of the spiral. The C++ numbers are 0 (up), 1 (left), 2 (down)
/// and 3 (right). Each switch turns counterclockwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Up,
    Left,
    Down,
    Right,
}

impl Direction {
    /// The direction after a switch: `(direction + 1) % 4` in C++.
    const fn next(self) -> Self {
        match self {
            Direction::Up => Direction::Left,
            Direction::Left => Direction::Down,
            Direction::Down => Direction::Right,
            Direction::Right => Direction::Up,
        }
    }
}

/// `cc::SpiralIterator`: visits the indices of a region in a spiral around the
/// center rect. If the center rect is at index (2, 2), the sequence is:
///
/// ```text
///    x 0   1   2   3   4
///  y +---+---+---+---+---+
///  0 | 16| 15| 14| 13| 12|
///    +---+---+---+---+---+
///  1 | 17|  4|  3|  2| 11|
///    +---+---+---+---+---+
///  2 | 18|  5|  *|  1| 10|
///    +---+---+---+---+---+
///  3 | 19|  6|  7|  8|  9|
///    +---+---+---+---+---+
///  4 | 20| 21| 22| 23| 24|
///    +---+---+---+---+---+
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpiralIterator {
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

impl Default for SpiralIterator {
    /// The C++ default constructor leaves the direction, the deltas and the
    /// step counts uninitialized. They are set here to the values that the
    /// constructor with an empty rect gives, so an empty iterator stays empty.
    fn default() -> Self {
        let empty = IndexRect::new(-1, -1, -1, -1);
        SpiralIterator {
            consider_index_rect: empty,
            ignore_index_rect: empty,
            index_x: -1,
            index_y: -1,
            direction: Direction::Right,
            delta_x: 0,
            delta_y: 0,
            current_step: 0,
            horizontal_step_count: 0,
            vertical_step_count: 0,
        }
    }
}

impl SpiralIterator {
    /// `SpiralIterator(around, consider, ignore)`. The first index is the
    /// bottom right of the around rect, which is also ignored, so the
    /// iterator advances once before it returns.
    pub fn new(
        around_index_rect: IndexRect,
        consider_index_rect: IndexRect,
        ignore_index_rect: IndexRect,
    ) -> Self {
        let vertical_step_count = around_index_rect.num_indices_y();
        let horizontal_step_count = around_index_rect.num_indices_x();
        let mut iterator = SpiralIterator {
            consider_index_rect,
            ignore_index_rect,
            index_x: around_index_rect.right(),
            index_y: around_index_rect.bottom(),
            direction: Direction::Right,
            delta_x: 1,
            delta_y: 0,
            current_step: horizontal_step_count - 1,
            horizontal_step_count,
            vertical_step_count,
        };
        iterator.advance();
        iterator
    }

    /// `operator bool`: true while the iterator points at an index.
    pub const fn is_valid(&self) -> bool {
        self.index_x != -1 && self.index_y != -1
    }

    pub const fn index_x(&self) -> i32 {
        self.index_x
    }

    pub const fn index_y(&self) -> i32 {
        self.index_y
    }

    /// `operator++`.
    pub fn advance(&mut self) {
        let mut cannot_hit_consider_count = 0;
        while cannot_hit_consider_count < 4 {
            if self.needs_direction_switch() {
                self.switch_direction();
            }
            self.index_x += self.delta_x;
            self.index_y += self.delta_y;
            self.current_step += 1;
            if self
                .consider_index_rect
                .contains(self.index_x, self.index_y)
            {
                cannot_hit_consider_count = 0;
                if !self.ignore_index_rect.contains(self.index_x, self.index_y) {
                    break;
                }
                // Steps needed to reach the very edge of the ignore rect, while
                // remaining inside (so that the continue would take us outside).
                let steps_to_edge = match self.direction {
                    Direction::Up => self.index_y - self.ignore_index_rect.top(),
                    Direction::Left => self.index_x - self.ignore_index_rect.left(),
                    Direction::Down => self.ignore_index_rect.bottom() - self.index_y,
                    Direction::Right => self.ignore_index_rect.right() - self.index_x,
                };
                // We need to switch directions in `max_steps`.
                let max_steps = self.current_step_count() - self.current_step;
                let steps_to_take = steps_to_edge.min(max_steps);
                self.index_x += steps_to_take * self.delta_x;
                self.index_y += steps_to_take * self.delta_y;
                self.current_step += steps_to_take;
            } else {
                let max_steps = self.current_step_count() - self.current_step;
                let mut steps_to_take = max_steps;
                let mut can_hit_consider_rect = false;
                let consider = self.consider_index_rect;
                match self.direction {
                    Direction::Up => {
                        if consider.valid_column(self.index_x) && consider.bottom() < self.index_y {
                            steps_to_take = self.index_y - consider.bottom() - 1;
                        }
                        can_hit_consider_rect |= consider.right() >= self.index_x;
                    }
                    Direction::Left => {
                        if consider.valid_row(self.index_y) && consider.right() < self.index_x {
                            steps_to_take = self.index_x - consider.right() - 1;
                        }
                        can_hit_consider_rect |= consider.top() <= self.index_y;
                    }
                    Direction::Down => {
                        if consider.valid_column(self.index_x) && consider.top() > self.index_y {
                            steps_to_take = consider.top() - self.index_y - 1;
                        }
                        can_hit_consider_rect |= consider.left() <= self.index_x;
                    }
                    Direction::Right => {
                        if consider.valid_row(self.index_y) && consider.left() > self.index_x {
                            steps_to_take = consider.left() - self.index_x - 1;
                        }
                        can_hit_consider_rect |= consider.bottom() >= self.index_y;
                    }
                }
                steps_to_take = steps_to_take.min(max_steps);
                self.index_x += steps_to_take * self.delta_x;
                self.index_y += steps_to_take * self.delta_y;
                self.current_step += steps_to_take;
                if can_hit_consider_rect {
                    cannot_hit_consider_count = 0;
                } else {
                    cannot_hit_consider_count += 1;
                }
            }
        }
        if cannot_hit_consider_count >= 4 {
            self.index_x = -1;
            self.index_y = -1;
        }
    }

    const fn current_step_count(&self) -> i32 {
        match self.direction {
            Direction::Up | Direction::Down => self.vertical_step_count,
            Direction::Left | Direction::Right => self.horizontal_step_count,
        }
    }

    const fn needs_direction_switch(&self) -> bool {
        self.current_step >= self.current_step_count()
    }

    fn switch_direction(&mut self) {
        // delta_x and delta_y always remain between -1 and 1.
        let new_delta_x = self.delta_y;
        self.delta_y = -self.delta_x;
        self.delta_x = new_delta_x;
        self.current_step = 0;
        self.direction = self.direction.next();
        if self.direction == Direction::Right || self.direction == Direction::Left {
            self.vertical_step_count += 1;
            self.horizontal_step_count += 1;
        }
    }
}

#[cfg(test)]
mod tests;
