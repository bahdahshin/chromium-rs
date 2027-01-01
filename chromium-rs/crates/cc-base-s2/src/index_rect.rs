// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/index_rect.h` and `index_rect.cc`.

/// `cc::IndexRect`: a rectangle of tile indices. Both edges are included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexRect {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

impl IndexRect {
    pub const fn new(left: i32, right: i32, top: i32, bottom: i32) -> Self {
        Self {
            left,
            right,
            top,
            bottom,
        }
    }

    pub const fn left(&self) -> i32 {
        self.left
    }

    pub const fn right(&self) -> i32 {
        self.right
    }

    pub const fn top(&self) -> i32 {
        self.top
    }

    pub const fn bottom(&self) -> i32 {
        self.bottom
    }

    /// The number of indices from left to right, including both. The
    /// arithmetic saturates where the C++ would overflow.
    pub const fn num_indices_x(&self) -> i32 {
        self.right.saturating_sub(self.left).saturating_add(1)
    }

    /// The number of indices from top to bottom, including both. The
    /// arithmetic saturates where the C++ would overflow.
    pub const fn num_indices_y(&self) -> i32 {
        self.bottom.saturating_sub(self.top).saturating_add(1)
    }

    /// Returns true if the index rect has valid indices.
    pub const fn is_valid(&self) -> bool {
        self.left <= self.right && self.top <= self.bottom
    }

    /// Returns true if the index rect has valid indices in positive quadrant.
    pub const fn is_in_positive_quadrant(&self) -> bool {
        self.is_valid() && self.left >= 0 && self.top >= 0
    }

    /// Returns true if the index identified by `index_x` is a valid column.
    pub const fn valid_column(&self, index_x: i32) -> bool {
        index_x >= self.left() && index_x <= self.right()
    }

    /// Returns true if the index identified by `index_y` is a valid row.
    pub const fn valid_row(&self, index_y: i32) -> bool {
        index_y >= self.top() && index_y <= self.bottom()
    }

    /// Clamps the indices to the given `IndexRect`. For non-intersecting
    /// rects, this index rect becomes invalid.
    pub fn clamp_to(&mut self, other: &IndexRect) {
        self.left = self.left.max(other.left());
        self.top = self.top.max(other.top());
        self.right = self.right.min(other.right());
        self.bottom = self.bottom.min(other.bottom());
    }

    /// Returns true if the index `(index_x, index_y)` is inside this rect,
    /// including the edge indices.
    pub const fn contains(&self, index_x: i32, index_y: i32) -> bool {
        index_x >= self.left
            && index_x <= self.right
            && index_y >= self.top
            && index_y <= self.bottom
    }

    /// `IndexRect::ToString`: `"left,right,top,bottom"`.
    pub fn to_string_form(&self) -> String {
        format!(
            "{},{},{},{}",
            self.left(),
            self.right(),
            self.top(),
            self.bottom()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::IndexRect;

    #[test]
    fn num_indices() {
        // (left, right, top, bottom, num_indices_x, num_indices_y)
        let cases = [
            (-10, 10, -10, 10, 21, 21),
            (0, 5, 0, 10, 6, 11),
            (1, 2, 3, 4, 2, 2),
            (0, 0, 0, 0, 1, 1),
            (10, 10, 10, 10, 1, 1),
        ];
        for (left, right, top, bottom, num_x, num_y) in cases {
            let rect = IndexRect::new(left, right, top, bottom);
            assert_eq!(num_x, rect.num_indices_x());
            assert_eq!(num_y, rect.num_indices_y());
        }
    }

    #[test]
    fn clamp_to() {
        // (first, second, expected, valid)
        let cases = [
            ((0, 5, 0, 5), (0, 5, 0, 5), (0, 5, 0, 5), true),
            ((0, 10, 0, 10), (0, 5, 0, 5), (0, 5, 0, 5), true),
            ((0, 5, 0, 5), (0, 10, 0, 10), (0, 5, 0, 5), true),
            ((-10, 5, -10, 5), (0, 10, 0, 10), (0, 5, 0, 5), true),
            ((0, 5, 0, 5), (10, 20, 10, 20), (0, 0, 0, 0), false),
        ];
        for (first, second, expected, valid) in cases {
            let mut first = IndexRect::new(first.0, first.1, first.2, first.3);
            let second = IndexRect::new(second.0, second.1, second.2, second.3);
            let expected = IndexRect::new(expected.0, expected.1, expected.2, expected.3);
            first.clamp_to(&second);
            assert_eq!(valid, first.is_valid());
            if valid {
                assert_eq!(expected, first);
            }
        }
    }

    #[test]
    fn contains() {
        // (left, right, top, bottom, index_x, index_y, contained)
        let cases = [
            (-10, 10, -10, 10, -10, -10, true),
            (-10, 10, -10, 10, 0, 0, true),
            (-10, 10, -10, 10, 10, 10, true),
            (-10, 10, -10, 10, 5, 5, true),
            (-10, 10, -10, 10, -5, -5, true),
            (-10, 10, -10, 10, -20, -20, false),
            (-10, 10, -10, 10, 20, 20, false),
            (-10, 10, -10, 10, 20, 5, false),
            (-10, 10, -10, 10, 5, 20, false),
        ];
        for (left, right, top, bottom, index_x, index_y, contained) in cases {
            let rect = IndexRect::new(left, right, top, bottom);
            assert_eq!(contained, rect.contains(index_x, index_y));
        }
    }

    #[test]
    fn equals() {
        assert!(IndexRect::new(0, 0, 0, 0) == IndexRect::new(0, 0, 0, 0));
        assert!(IndexRect::new(0, 0, 0, 0) != IndexRect::new(0, 0, 0, 1));
    }

    #[test]
    fn to_string_form_lists_the_four_edges() {
        assert_eq!("1,2,3,4", IndexRect::new(1, 2, 3, 4).to_string_form());
        assert_eq!("-1,0,-2,0", IndexRect::new(-1, 0, -2, 0).to_string_form());
    }
}
