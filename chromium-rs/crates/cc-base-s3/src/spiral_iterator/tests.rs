// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/spiral_iterator_unittest.cc`. The tests drive the spiral
//! difference iterators of `TilingData`, as the C++ does.

use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use crate::tiling_data::{ReverseSpiralDifferenceIterator, SpiralDifferenceIterator, TilingData};

/// The offsets that `SpiralIteratorTest` runs each test with (`GetParam()`).
const OFFSETS: [(i32, i32); 4] = [(0, 0), (50, 100), (17, 31), (10000, 15000)];

/// `TestSpiralIterate`: runs the spiral forward and in reverse, and checks
/// both against `expected`.
fn test_spiral_iterate(
    source_line_number: u32,
    tiling_data: &TilingData,
    consider: Rect,
    ignore: Rect,
    center: Rect,
    expected: &[(i32, i32)],
) {
    let mut actual_forward = Vec::new();
    let mut it = SpiralDifferenceIterator::new(tiling_data, consider, ignore, center);
    while it.is_valid() {
        actual_forward.push(it.index());
        it.advance();
    }
    assert_eq!(
        expected,
        actual_forward.as_slice(),
        "Error from line {source_line_number}"
    );

    let mut actual_reverse = Vec::new();
    let mut it = ReverseSpiralDifferenceIterator::new(tiling_data, consider, ignore, center);
    while it.is_valid() {
        actual_reverse.push(it.index());
        it.advance();
    }
    let reversed_expected: Vec<(i32, i32)> = expected.iter().rev().copied().collect();
    assert_eq!(
        reversed_expected, actual_reverse,
        "Error from line {source_line_number}"
    );
}

/// `SpiralIteratorTest::OffsetRect(x, y, w, h)`: a rect moved by the offset.
fn offset_rect(offset: (i32, i32), x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect::from_xywh(x + offset.0, y + offset.1, w, h)
}

#[test]
fn no_ignore_full_consider() {
    for offset in OFFSETS {
        let o = |x, y, w, h| offset_rect(offset, x, y, w, h);
        let ow = |w, h| offset_rect(offset, 0, 0, w, h);
        let tiling_data = TilingData::new(Size::new(10, 10), ow(30, 30), 0);
        let consider = ow(30, 30);
        let ignore = Rect::default();
        // Center is off the top left side of the tiling.
        let center = o(-60, -50, 1, 1);
        let expected = [
            (0, 0),
            (1, 0),
            (0, 1),
            (1, 1),
            (2, 1),
            (2, 0),
            (0, 2),
            (1, 2),
            (2, 2),
        ];
        test_spiral_iterate(line!(), &tiling_data, consider, ignore, center, &expected);
    }
}

#[test]
fn small_consider() {
    for offset in OFFSETS {
        let o = |x, y, w, h| offset_rect(offset, x, y, w, h);
        let ow = |w, h| offset_rect(offset, 0, 0, w, h);
        let tiling_data = TilingData::new(Size::new(10, 10), ow(50, 50), 0);
        let ignore = Rect::default();
        let center = o(15, 15, 1, 1);

        // Consider is one cell.
        let consider = ow(1, 1);
        test_spiral_iterate(line!(), &tiling_data, consider, ignore, center, &[(0, 0)]);

        let consider = o(25, 25, 10, 10);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[(2, 2), (3, 2), (2, 3), (3, 3)],
        );

        let consider = o(11, 0, 1, 100);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[(1, 0), (1, 2), (1, 3), (1, 4)],
        );
    }
}

#[test]
fn has_ignore() {
    for offset in OFFSETS {
        let o = |x, y, w, h| offset_rect(offset, x, y, w, h);
        let ow = |w, h| offset_rect(offset, 0, 0, w, h);
        let tiling_data = TilingData::new(Size::new(10, 10), ow(50, 50), 0);
        let consider = ow(50, 50);
        let center = o(15, 15, 1, 1);

        let ignore = ow(50, 50);
        test_spiral_iterate(line!(), &tiling_data, consider, ignore, center, &[]);

        let ignore = o(15, 0, 20, 100);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[
                (0, 0),
                (0, 1),
                (0, 2),
                (0, 3),
                (4, 3),
                (4, 2),
                (4, 1),
                (4, 0),
                (0, 4),
                (4, 4),
            ],
        );

        let ignore = ow(50, 25);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[
                (0, 3),
                (1, 3),
                (2, 3),
                (3, 3),
                (4, 3),
                (0, 4),
                (1, 4),
                (2, 4),
                (3, 4),
                (4, 4),
            ],
        );
    }
}

#[test]
fn rectangle_center() {
    for offset in OFFSETS {
        let o = |x, y, w, h| offset_rect(offset, x, y, w, h);
        let ow = |w, h| offset_rect(offset, 0, 0, w, h);
        let tiling_data = TilingData::new(Size::new(10, 10), ow(50, 50), 0);
        let consider = ow(50, 50);
        let ignore = Rect::default();

        let center = o(25, 25, 1, 10);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[
                (3, 3),
                (3, 2),
                (3, 1),
                (2, 1),
                (1, 1),
                (1, 2),
                (1, 3),
                (1, 4),
                (2, 4),
                (3, 4),
                (4, 4),
                (4, 3),
                (4, 2),
                (4, 1),
                (4, 0),
                (3, 0),
                (2, 0),
                (1, 0),
                (0, 0),
                (0, 1),
                (0, 2),
                (0, 3),
                (0, 4),
            ],
        );

        let center = o(15, 25, 20, 10);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[
                (4, 3),
                (4, 2),
                (4, 1),
                (3, 1),
                (2, 1),
                (1, 1),
                (0, 1),
                (0, 2),
                (0, 3),
                (0, 4),
                (1, 4),
                (2, 4),
                (3, 4),
                (4, 4),
                (4, 0),
                (3, 0),
                (2, 0),
                (1, 0),
                (0, 0),
            ],
        );

        let center = o(-50, 0, 30, 50);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[
                (0, 4),
                (0, 3),
                (0, 2),
                (0, 1),
                (0, 0),
                (1, 4),
                (1, 3),
                (1, 2),
                (1, 1),
                (1, 0),
                (2, 4),
                (2, 3),
                (2, 2),
                (2, 1),
                (2, 0),
                (3, 4),
                (3, 3),
                (3, 2),
                (3, 1),
                (3, 0),
                (4, 4),
                (4, 3),
                (4, 2),
                (4, 1),
                (4, 0),
            ],
        );
    }
}

#[test]
fn edge_cases() {
    for offset in OFFSETS {
        let o = |x, y, w, h| offset_rect(offset, x, y, w, h);
        let ow = |w, h| offset_rect(offset, 0, 0, w, h);
        let tiling_data = TilingData::new(Size::new(10, 10), ow(30, 30), 0);

        let ignore = o(15, 0, 20, 30);
        let consider = o(20, 10, 10, 20);
        let center = o(25, 0, 5, 5);
        test_spiral_iterate(line!(), &tiling_data, consider, ignore, center, &[]);

        let ignore = ow(0, 0);
        let center = o(0, 15, 30, 15);
        let consider = ow(15, 30);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[(1, 0), (0, 0)],
        );

        let ignore = ow(5, 30);
        let consider = o(25, 0, 5, 30);
        let center = o(15, 0, 1, 1);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[(2, 0), (2, 1), (2, 2)],
        );

        let consider = ow(30, 30);
        let center = o(15, 0, 1, 30);
        let ignore = o(0, 15, 30, 1);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[(2, 2), (2, 0), (0, 0), (0, 2)],
        );

        let consider = ow(30, 30);
        let center = o(15, 0, 1, 30);
        let ignore = center;
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[(2, 2), (2, 1), (2, 0), (0, 0), (0, 1), (0, 2)],
        );

        let empty_data = TilingData::new(Size::new(0, 0), ow(0, 0), 0);
        test_spiral_iterate(line!(), &empty_data, consider, ignore, center, &[]);

        let ignore = ow(0, 0);
        let center = o(1, 1, 1, 1);
        let consider = ow(0, 0);
        test_spiral_iterate(line!(), &tiling_data, consider, ignore, center, &[]);

        let consider = ow(30, 30);
        let ignore = ow(0, 0);
        let center = ow(0, 0);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[
                (0, 0),
                (1, 0),
                (0, 1),
                (1, 1),
                (2, 1),
                (2, 0),
                (0, 2),
                (1, 2),
                (2, 2),
            ],
        );

        let ignore = ow(0, 0);
        let center = ow(0, 0);
        let consider = ow(0, 0);
        test_spiral_iterate(line!(), &tiling_data, consider, ignore, center, &[]);

        let consider = ow(30, 30);
        let ignore = ow(0, 0);
        let center = o(-20, 0, 19, 30);
        test_spiral_iterate(
            line!(),
            &tiling_data,
            consider,
            ignore,
            center,
            &[
                (0, 2),
                (0, 1),
                (0, 0),
                (1, 2),
                (1, 1),
                (1, 0),
                (2, 2),
                (2, 1),
                (2, 0),
            ],
        );

        let smaller_tiling = TilingData::new(Size::new(10, 10), ow(1, 1), 0);
        let consider = ow(10, 10);
        let ignore = ow(0, 0);
        let center = o(2, 2, 10, 10);
        test_spiral_iterate(
            line!(),
            &smaller_tiling,
            consider,
            ignore,
            center,
            &[(0, 0)],
        );
    }
}
