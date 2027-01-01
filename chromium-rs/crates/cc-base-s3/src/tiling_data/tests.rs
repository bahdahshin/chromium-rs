// Copyright 2010 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/tiling_data_unittest.cc`. Each `TEST_P` of the C++ is a
//! test that runs with the four offsets of `OFFSETS`, as `GetParam()` does.

use ui_gfx_s1::geometry::insets::Insets;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::{union_rects, Rect};

use super::{DifferenceIterator, TileIterator, TilingData};

/// The offsets that `TilingDataTest` runs each test with.
const OFFSETS: [(i32, i32); 4] = [(0, 0), (50, 100), (17, 31), (10000, 15000)];

/// `TilingDataTest::OffsetX`.
fn offset_x(offset: (i32, i32), x: i32) -> i32 {
    x + offset.0
}

/// `TilingDataTest::OffsetY`.
fn offset_y(offset: (i32, i32), y: i32) -> i32 {
    y + offset.1
}

/// `TilingDataTest::OffsetRect(w, h)`: a rect of the given size at the offset.
fn ofs2(offset: (i32, i32), w: i32, h: i32) -> Rect {
    Rect::from_xywh(offset.0, offset.1, w, h)
}

/// `TilingDataTest::OffsetRect(x, y, w, h)`.
fn ofs4(offset: (i32, i32), x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect::from_xywh(x + offset.0, y + offset.1, w, h)
}

/// `gfx::UnionRects`.
fn union_rects_of(a: Rect, b: Rect) -> Rect {
    union_rects(&a, &b)
}

/// `NumTiles`: the number of tiles of a tiling, which is also checked not to
/// overflow.
fn num_tiles(max_texture_size: Size, tiling_rect: Rect, border_texels: i32) -> i32 {
    let tiling = TilingData::new(max_texture_size, tiling_rect, border_texels);
    let num_tiles = tiling.num_tiles_x() * tiling.num_tiles_y();
    // Assert no overflow.
    assert!(num_tiles >= 0);
    if num_tiles > 0 {
        assert_eq!(num_tiles / tiling.num_tiles_x(), tiling.num_tiles_y());
    }
    num_tiles
}

fn x_index(max_texture_size: Size, tiling_rect: Rect, border_texels: i32, x_coord: i32) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels)
        .tile_x_index_from_src_coord(x_coord)
}

fn y_index(max_texture_size: Size, tiling_rect: Rect, border_texels: i32, y_coord: i32) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels)
        .tile_y_index_from_src_coord(y_coord)
}

fn min_border_x_index(
    max_texture_size: Size,
    tiling_rect: Rect,
    border_texels: i32,
    x_coord: i32,
) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels)
        .first_border_tile_x_index_from_src_coord(x_coord)
}

fn min_border_y_index(
    max_texture_size: Size,
    tiling_rect: Rect,
    border_texels: i32,
    y_coord: i32,
) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels)
        .first_border_tile_y_index_from_src_coord(y_coord)
}

fn max_border_x_index(
    max_texture_size: Size,
    tiling_rect: Rect,
    border_texels: i32,
    x_coord: i32,
) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels)
        .last_border_tile_x_index_from_src_coord(x_coord)
}

fn max_border_y_index(
    max_texture_size: Size,
    tiling_rect: Rect,
    border_texels: i32,
    y_coord: i32,
) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels)
        .last_border_tile_y_index_from_src_coord(y_coord)
}

fn pos_x(max_texture_size: Size, tiling_rect: Rect, border_texels: i32, x_index: i32) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels).tile_position_x(x_index)
}

fn pos_y(max_texture_size: Size, tiling_rect: Rect, border_texels: i32, y_index: i32) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels).tile_position_y(y_index)
}

fn size_x(max_texture_size: Size, tiling_rect: Rect, border_texels: i32, x_index: i32) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels).tile_size_x(x_index)
}

fn size_y(max_texture_size: Size, tiling_rect: Rect, border_texels: i32, y_index: i32) -> i32 {
    TilingData::new(max_texture_size, tiling_rect, border_texels).tile_size_y(y_index)
}

/// Removes `index` from `expected`, as the C++ loops do: it must be there.
fn take_found(expected: &mut Vec<(i32, i32)>, index: (i32, i32)) {
    let position = expected.iter().position(|e| *e == index);
    assert!(position.is_some(), "index {index:?} is not expected");
    if let Some(i) = position {
        expected.swap_remove(i);
    }
}

/// `TestIterate`: the tiles that the iterator visits are the ones between the
/// expected indices, and they are all the tiles that intersect `rect`.
fn test_iterate(
    data: TilingData,
    rect: Rect,
    expect_left: i32,
    expect_top: i32,
    expect_right: i32,
    expect_bottom: i32,
    include_borders: bool,
) {
    assert!(expect_left >= 0);
    assert!(expect_top >= 0);
    assert!(expect_right < data.num_tiles_x());
    assert!(expect_bottom < data.num_tiles_y());

    let mut original_expected = Vec::new();
    for x in 0..data.num_tiles_x() {
        for y in 0..data.num_tiles_y() {
            let bounds = if include_borders {
                data.tile_bounds_with_border(x, y)
            } else {
                data.tile_bounds(x, y)
            };
            if x >= expect_left && x <= expect_right && y >= expect_top && y <= expect_bottom {
                assert!(bounds.intersects(&rect));
                original_expected.push((x, y));
            } else {
                assert!(!bounds.intersects(&rect));
            }
        }
    }

    // Verify with vanilla iterator.
    {
        let mut expected = original_expected.clone();
        let mut iter = TileIterator::new(&data, rect, include_borders);
        while iter.is_valid() {
            take_found(&mut expected, iter.index());
            iter.advance();
        }
        assert_eq!(0, expected.len());
    }

    // Make sure this also works with a difference iterator and an empty ignore.
    // The difference iterator never includes borders, so ignore it otherwise.
    if !include_borders {
        let mut expected = original_expected.clone();
        let mut iter = DifferenceIterator::new(&data, rect, Rect::default());
        while iter.is_valid() {
            take_found(&mut expected, iter.index());
            iter.advance();
        }
        assert_eq!(0, expected.len());
    }
}

fn test_iterate_borders(
    data: TilingData,
    rect: Rect,
    expect_left: i32,
    expect_top: i32,
    expect_right: i32,
    expect_bottom: i32,
) {
    test_iterate(
        data,
        rect,
        expect_left,
        expect_top,
        expect_right,
        expect_bottom,
        true,
    );
}

fn test_iterate_no_borders(
    data: TilingData,
    rect: Rect,
    expect_left: i32,
    expect_top: i32,
    expect_right: i32,
    expect_bottom: i32,
) {
    test_iterate(
        data,
        rect,
        expect_left,
        expect_top,
        expect_right,
        expect_bottom,
        false,
    );
}

fn test_iterate_all(
    data: TilingData,
    rect: Rect,
    expect_left: i32,
    expect_top: i32,
    expect_right: i32,
    expect_bottom: i32,
) {
    test_iterate_borders(
        data,
        rect,
        expect_left,
        expect_top,
        expect_right,
        expect_bottom,
    );
    test_iterate_no_borders(
        data,
        rect,
        expect_left,
        expect_top,
        expect_right,
        expect_bottom,
    );
}

/// `TestDiff`: the difference iterator visits exactly the tiles that intersect
/// `consider` and not `ignore`, and there are `num_tiles` of them.
fn test_diff(data: TilingData, consider: Rect, ignore: Rect, num_tiles: usize) {
    let mut expected = Vec::new();
    for y in 0..data.num_tiles_y() {
        for x in 0..data.num_tiles_x() {
            let bounds = data.tile_bounds(x, y);
            if bounds.intersects(&consider) && !bounds.intersects(&ignore) {
                expected.push((x, y));
            }
        }
    }

    // Sanity check the test.
    assert_eq!(num_tiles, expected.len());

    let mut iter = DifferenceIterator::new(&data, consider, ignore);
    while iter.is_valid() {
        take_found(&mut expected, iter.index());
        iter.advance();
    }
    assert_eq!(0, expected.len());
}

#[test]
fn num_tiles_no_tiling() {
    for offset in OFFSETS {
        assert_eq!(1, num_tiles(Size::new(16, 16), ofs2(offset, 16, 16), 0));
        assert_eq!(1, num_tiles(Size::new(16, 16), ofs2(offset, 15, 15), 1));
        assert_eq!(1, num_tiles(Size::new(16, 16), ofs2(offset, 16, 16), 1));
        assert_eq!(1, num_tiles(Size::new(16, 16), ofs2(offset, 1, 16), 0));
        assert_eq!(1, num_tiles(Size::new(15, 15), ofs2(offset, 15, 15), 1));
        assert_eq!(1, num_tiles(Size::new(32, 16), ofs2(offset, 32, 16), 0));
        assert_eq!(1, num_tiles(Size::new(32, 16), ofs2(offset, 32, 16), 1));
    }
}

#[test]
fn num_tiles_tiling_no_borders() {
    for offset in OFFSETS {
        assert_eq!(0, num_tiles(Size::new(0, 0), ofs2(offset, 0, 0), 0));
        assert_eq!(0, num_tiles(Size::new(0, 0), ofs2(offset, 4, 0), 0));
        assert_eq!(0, num_tiles(Size::new(0, 0), ofs2(offset, 0, 4), 0));
        assert_eq!(0, num_tiles(Size::new(4, 4), ofs2(offset, 4, 0), 0));
        assert_eq!(0, num_tiles(Size::new(4, 4), ofs2(offset, 0, 4), 0));
        assert_eq!(0, num_tiles(Size::new(0, 0), ofs2(offset, 1, 1), 0));

        assert_eq!(1, num_tiles(Size::new(1, 1), ofs2(offset, 1, 1), 0));
        assert_eq!(2, num_tiles(Size::new(1, 1), ofs2(offset, 1, 2), 0));
        assert_eq!(2, num_tiles(Size::new(1, 1), ofs2(offset, 2, 1), 0));
        assert_eq!(1, num_tiles(Size::new(2, 2), ofs2(offset, 1, 1), 0));
        assert_eq!(1, num_tiles(Size::new(2, 2), ofs2(offset, 1, 2), 0));
        assert_eq!(1, num_tiles(Size::new(2, 2), ofs2(offset, 2, 1), 0));
        assert_eq!(1, num_tiles(Size::new(2, 2), ofs2(offset, 2, 2), 0));
        assert_eq!(1, num_tiles(Size::new(3, 3), ofs2(offset, 3, 3), 0));

        assert_eq!(1, num_tiles(Size::new(4, 4), ofs2(offset, 1, 4), 0));
        assert_eq!(1, num_tiles(Size::new(4, 4), ofs2(offset, 2, 4), 0));
        assert_eq!(1, num_tiles(Size::new(4, 4), ofs2(offset, 3, 4), 0));
        assert_eq!(1, num_tiles(Size::new(4, 4), ofs2(offset, 4, 4), 0));
        assert_eq!(2, num_tiles(Size::new(4, 4), ofs2(offset, 5, 4), 0));
        assert_eq!(2, num_tiles(Size::new(4, 4), ofs2(offset, 6, 4), 0));
        assert_eq!(2, num_tiles(Size::new(4, 4), ofs2(offset, 7, 4), 0));
        assert_eq!(2, num_tiles(Size::new(4, 4), ofs2(offset, 8, 4), 0));
        assert_eq!(3, num_tiles(Size::new(4, 4), ofs2(offset, 9, 4), 0));
        assert_eq!(3, num_tiles(Size::new(4, 4), ofs2(offset, 10, 4), 0));
        assert_eq!(3, num_tiles(Size::new(4, 4), ofs2(offset, 11, 4), 0));

        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 1, 5), 0));
        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 2, 5), 0));
        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 3, 5), 0));
        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 4, 5), 0));
        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 5, 5), 0));
        assert_eq!(2, num_tiles(Size::new(5, 5), ofs2(offset, 6, 5), 0));
        assert_eq!(2, num_tiles(Size::new(5, 5), ofs2(offset, 7, 5), 0));
        assert_eq!(2, num_tiles(Size::new(5, 5), ofs2(offset, 8, 5), 0));
        assert_eq!(2, num_tiles(Size::new(5, 5), ofs2(offset, 9, 5), 0));
        assert_eq!(2, num_tiles(Size::new(5, 5), ofs2(offset, 10, 5), 0));
        assert_eq!(3, num_tiles(Size::new(5, 5), ofs2(offset, 11, 5), 0));

        assert_eq!(1, num_tiles(Size::new(16, 16), ofs2(offset, 16, 16), 0));
        assert_eq!(1, num_tiles(Size::new(17, 17), ofs2(offset, 16, 16), 0));
        assert_eq!(4, num_tiles(Size::new(15, 15), ofs2(offset, 16, 16), 0));
        assert_eq!(4, num_tiles(Size::new(8, 8), ofs2(offset, 16, 16), 0));
        assert_eq!(6, num_tiles(Size::new(8, 8), ofs2(offset, 17, 16), 0));

        assert_eq!(8, num_tiles(Size::new(5, 8), ofs2(offset, 17, 16), 0));
    }
}

#[test]
fn num_tiles_tiling_with_borders() {
    for offset in OFFSETS {
        assert_eq!(0, num_tiles(Size::new(0, 0), ofs2(offset, 0, 0), 1));
        assert_eq!(0, num_tiles(Size::new(0, 0), ofs2(offset, 4, 0), 1));
        assert_eq!(0, num_tiles(Size::new(0, 0), ofs2(offset, 0, 4), 1));
        assert_eq!(0, num_tiles(Size::new(4, 4), ofs2(offset, 4, 0), 1));
        assert_eq!(0, num_tiles(Size::new(4, 4), ofs2(offset, 0, 4), 1));
        assert_eq!(0, num_tiles(Size::new(0, 0), ofs2(offset, 1, 1), 1));

        assert_eq!(1, num_tiles(Size::new(1, 1), ofs2(offset, 1, 1), 1));
        assert_eq!(0, num_tiles(Size::new(1, 1), ofs2(offset, 1, 2), 1));
        assert_eq!(0, num_tiles(Size::new(1, 1), ofs2(offset, 2, 1), 1));
        assert_eq!(1, num_tiles(Size::new(2, 2), ofs2(offset, 1, 1), 1));
        assert_eq!(1, num_tiles(Size::new(2, 2), ofs2(offset, 1, 2), 1));
        assert_eq!(1, num_tiles(Size::new(2, 2), ofs2(offset, 2, 1), 1));
        assert_eq!(1, num_tiles(Size::new(2, 2), ofs2(offset, 2, 2), 1));

        assert_eq!(1, num_tiles(Size::new(3, 3), ofs2(offset, 1, 3), 1));
        assert_eq!(1, num_tiles(Size::new(3, 3), ofs2(offset, 2, 3), 1));
        assert_eq!(1, num_tiles(Size::new(3, 3), ofs2(offset, 3, 3), 1));
        assert_eq!(2, num_tiles(Size::new(3, 3), ofs2(offset, 4, 3), 1));
        assert_eq!(3, num_tiles(Size::new(3, 3), ofs2(offset, 5, 3), 1));
        assert_eq!(4, num_tiles(Size::new(3, 3), ofs2(offset, 6, 3), 1));
        assert_eq!(5, num_tiles(Size::new(3, 3), ofs2(offset, 7, 3), 1));

        assert_eq!(1, num_tiles(Size::new(4, 4), ofs2(offset, 1, 4), 1));
        assert_eq!(1, num_tiles(Size::new(4, 4), ofs2(offset, 2, 4), 1));
        assert_eq!(1, num_tiles(Size::new(4, 4), ofs2(offset, 3, 4), 1));
        assert_eq!(1, num_tiles(Size::new(4, 4), ofs2(offset, 4, 4), 1));
        assert_eq!(2, num_tiles(Size::new(4, 4), ofs2(offset, 5, 4), 1));
        assert_eq!(2, num_tiles(Size::new(4, 4), ofs2(offset, 6, 4), 1));
        assert_eq!(3, num_tiles(Size::new(4, 4), ofs2(offset, 7, 4), 1));
        assert_eq!(3, num_tiles(Size::new(4, 4), ofs2(offset, 8, 4), 1));
        assert_eq!(4, num_tiles(Size::new(4, 4), ofs2(offset, 9, 4), 1));
        assert_eq!(4, num_tiles(Size::new(4, 4), ofs2(offset, 10, 4), 1));
        assert_eq!(5, num_tiles(Size::new(4, 4), ofs2(offset, 11, 4), 1));

        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 1, 5), 1));
        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 2, 5), 1));
        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 3, 5), 1));
        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 4, 5), 1));
        assert_eq!(1, num_tiles(Size::new(5, 5), ofs2(offset, 5, 5), 1));
        assert_eq!(2, num_tiles(Size::new(5, 5), ofs2(offset, 6, 5), 1));
        assert_eq!(2, num_tiles(Size::new(5, 5), ofs2(offset, 7, 5), 1));
        assert_eq!(2, num_tiles(Size::new(5, 5), ofs2(offset, 8, 5), 1));
        assert_eq!(3, num_tiles(Size::new(5, 5), ofs2(offset, 9, 5), 1));
        assert_eq!(3, num_tiles(Size::new(5, 5), ofs2(offset, 10, 5), 1));
        assert_eq!(3, num_tiles(Size::new(5, 5), ofs2(offset, 11, 5), 1));

        assert_eq!(30, num_tiles(Size::new(8, 5), ofs2(offset, 16, 32), 1));
    }
}

#[test]
fn tile_x_index_from_src_coord() {
    for offset in OFFSETS {
        assert_eq!(
            0,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 0)
            )
        );
        assert_eq!(
            0,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 1)
            )
        );
        assert_eq!(
            0,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 2)
            )
        );
        assert_eq!(
            1,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 3)
            )
        );
        assert_eq!(
            1,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 4)
            )
        );
        assert_eq!(
            1,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 5)
            )
        );
        assert_eq!(
            2,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 6)
            )
        );
        assert_eq!(
            2,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 7)
            )
        );
        assert_eq!(
            2,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 8)
            )
        );
        assert_eq!(
            3,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 9)
            )
        );
        assert_eq!(
            3,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 10)
            )
        );
        assert_eq!(
            3,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 11)
            )
        );

        assert_eq!(
            0,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 0)
            )
        );
        assert_eq!(
            0,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 1)
            )
        );
        assert_eq!(
            1,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 2)
            )
        );
        assert_eq!(
            2,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 3)
            )
        );
        assert_eq!(
            3,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 4)
            )
        );
        assert_eq!(
            4,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 5)
            )
        );
        assert_eq!(
            5,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 6)
            )
        );
        assert_eq!(
            6,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 7)
            )
        );
        assert_eq!(
            7,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 8)
            )
        );
        assert_eq!(
            7,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 9)
            )
        );
        assert_eq!(
            7,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 10)
            )
        );
        assert_eq!(
            7,
            x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 11)
            )
        );

        assert_eq!(
            0,
            x_index(Size::new(1, 1), ofs2(offset, 1, 1), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            x_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            x_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_x(offset, 2))
        );

        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 2))
        );
        assert_eq!(
            1,
            x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 3))
        );

        assert_eq!(
            0,
            x_index(Size::new(1, 1), ofs2(offset, 1, 1), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            x_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            x_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_x(offset, 2))
        );

        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 1))
        );
        assert_eq!(
            1,
            x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 2))
        );
        assert_eq!(
            1,
            x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 3))
        );
    }
}

#[test]
fn first_border_tile_x_index_from_src_coord() {
    for offset in OFFSETS {
        assert_eq!(
            0,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 0)
            )
        );
        assert_eq!(
            0,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 1)
            )
        );
        assert_eq!(
            0,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 2)
            )
        );
        assert_eq!(
            1,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 3)
            )
        );
        assert_eq!(
            1,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 4)
            )
        );
        assert_eq!(
            1,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 5)
            )
        );
        assert_eq!(
            2,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 6)
            )
        );
        assert_eq!(
            2,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 7)
            )
        );
        assert_eq!(
            2,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 8)
            )
        );
        assert_eq!(
            3,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 9)
            )
        );
        assert_eq!(
            3,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 10)
            )
        );
        assert_eq!(
            3,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 11)
            )
        );

        assert_eq!(
            0,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 0)
            )
        );
        assert_eq!(
            0,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 1)
            )
        );
        assert_eq!(
            0,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 2)
            )
        );
        assert_eq!(
            1,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 3)
            )
        );
        assert_eq!(
            2,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 4)
            )
        );
        assert_eq!(
            3,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 5)
            )
        );
        assert_eq!(
            4,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 6)
            )
        );
        assert_eq!(
            5,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 7)
            )
        );
        assert_eq!(
            6,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 8)
            )
        );
        assert_eq!(
            7,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 9)
            )
        );
        assert_eq!(
            7,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 10)
            )
        );
        assert_eq!(
            7,
            min_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 11)
            )
        );

        assert_eq!(
            0,
            min_border_x_index(Size::new(1, 1), ofs2(offset, 1, 1), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_x(offset, 2))
        );

        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 2))
        );
        assert_eq!(
            1,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 3))
        );

        assert_eq!(
            0,
            min_border_x_index(Size::new(1, 1), ofs2(offset, 1, 1), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_x(offset, 2))
        );

        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 2))
        );
        assert_eq!(
            1,
            min_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 3))
        );
    }
}

#[test]
fn last_border_tile_x_index_from_src_coord() {
    for offset in OFFSETS {
        assert_eq!(
            0,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 0)
            )
        );
        assert_eq!(
            0,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 1)
            )
        );
        assert_eq!(
            0,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 2)
            )
        );
        assert_eq!(
            1,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 3)
            )
        );
        assert_eq!(
            1,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 4)
            )
        );
        assert_eq!(
            1,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 5)
            )
        );
        assert_eq!(
            2,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 6)
            )
        );
        assert_eq!(
            2,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 7)
            )
        );
        assert_eq!(
            2,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 8)
            )
        );
        assert_eq!(
            3,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 9)
            )
        );
        assert_eq!(
            3,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 10)
            )
        );
        assert_eq!(
            3,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_x(offset, 11)
            )
        );

        assert_eq!(
            0,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 0)
            )
        );
        assert_eq!(
            1,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 1)
            )
        );
        assert_eq!(
            2,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 2)
            )
        );
        assert_eq!(
            3,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 3)
            )
        );
        assert_eq!(
            4,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 4)
            )
        );
        assert_eq!(
            5,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 5)
            )
        );
        assert_eq!(
            6,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 6)
            )
        );
        assert_eq!(
            7,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 7)
            )
        );
        assert_eq!(
            7,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 8)
            )
        );
        assert_eq!(
            7,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 9)
            )
        );
        assert_eq!(
            7,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 10)
            )
        );
        assert_eq!(
            7,
            max_border_x_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_x(offset, 11)
            )
        );

        assert_eq!(
            0,
            max_border_x_index(Size::new(1, 1), ofs2(offset, 1, 1), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_x(offset, 2))
        );

        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 2))
        );
        assert_eq!(
            1,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 0, offset_x(offset, 3))
        );

        assert_eq!(
            0,
            max_border_x_index(Size::new(1, 1), ofs2(offset, 1, 1), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_x(offset, 0))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_x(offset, 1))
        );
        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_x(offset, 2))
        );

        assert_eq!(
            0,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 0))
        );
        assert_eq!(
            1,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 1))
        );
        assert_eq!(
            1,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 2))
        );
        assert_eq!(
            1,
            max_border_x_index(Size::new(3, 3), ofs2(offset, 4, 3), 1, offset_x(offset, 3))
        );
    }
}

#[test]
fn tile_y_index_from_src_coord() {
    for offset in OFFSETS {
        assert_eq!(
            0,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 0)
            )
        );
        assert_eq!(
            0,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 1)
            )
        );
        assert_eq!(
            0,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 2)
            )
        );
        assert_eq!(
            1,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 3)
            )
        );
        assert_eq!(
            1,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 4)
            )
        );
        assert_eq!(
            1,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 5)
            )
        );
        assert_eq!(
            2,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 6)
            )
        );
        assert_eq!(
            2,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 7)
            )
        );
        assert_eq!(
            2,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 8)
            )
        );
        assert_eq!(
            3,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 9)
            )
        );
        assert_eq!(
            3,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 10)
            )
        );
        assert_eq!(
            3,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 11)
            )
        );

        assert_eq!(
            0,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 0)
            )
        );
        assert_eq!(
            0,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 1)
            )
        );
        assert_eq!(
            1,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 2)
            )
        );
        assert_eq!(
            2,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 3)
            )
        );
        assert_eq!(
            3,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 4)
            )
        );
        assert_eq!(
            4,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 5)
            )
        );
        assert_eq!(
            5,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 6)
            )
        );
        assert_eq!(
            6,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 7)
            )
        );
        assert_eq!(
            7,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 8)
            )
        );
        assert_eq!(
            7,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 9)
            )
        );
        assert_eq!(
            7,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 10)
            )
        );
        assert_eq!(
            7,
            y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 11)
            )
        );

        assert_eq!(
            0,
            y_index(Size::new(1, 1), ofs2(offset, 1, 1), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            y_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            y_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_y(offset, 2))
        );

        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 2))
        );
        assert_eq!(
            1,
            y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 3))
        );

        assert_eq!(
            0,
            y_index(Size::new(1, 1), ofs2(offset, 1, 1), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            y_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            y_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_y(offset, 2))
        );

        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 1))
        );
        assert_eq!(
            1,
            y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 2))
        );
        assert_eq!(
            1,
            y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 3))
        );
    }
}

#[test]
fn first_border_tile_y_index_from_src_coord() {
    for offset in OFFSETS {
        assert_eq!(
            0,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 0)
            )
        );
        assert_eq!(
            0,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 1)
            )
        );
        assert_eq!(
            0,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 2)
            )
        );
        assert_eq!(
            1,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 3)
            )
        );
        assert_eq!(
            1,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 4)
            )
        );
        assert_eq!(
            1,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 5)
            )
        );
        assert_eq!(
            2,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 6)
            )
        );
        assert_eq!(
            2,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 7)
            )
        );
        assert_eq!(
            2,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 8)
            )
        );
        assert_eq!(
            3,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 9)
            )
        );
        assert_eq!(
            3,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 10)
            )
        );
        assert_eq!(
            3,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 11)
            )
        );

        assert_eq!(
            0,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 0)
            )
        );
        assert_eq!(
            0,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 1)
            )
        );
        assert_eq!(
            0,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 2)
            )
        );
        assert_eq!(
            1,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 3)
            )
        );
        assert_eq!(
            2,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 4)
            )
        );
        assert_eq!(
            3,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 5)
            )
        );
        assert_eq!(
            4,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 6)
            )
        );
        assert_eq!(
            5,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 7)
            )
        );
        assert_eq!(
            6,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 8)
            )
        );
        assert_eq!(
            7,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 9)
            )
        );
        assert_eq!(
            7,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 10)
            )
        );
        assert_eq!(
            7,
            min_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 11)
            )
        );

        assert_eq!(
            0,
            min_border_y_index(Size::new(1, 1), ofs2(offset, 1, 1), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_y(offset, 2))
        );

        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 2))
        );
        assert_eq!(
            1,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 3))
        );

        assert_eq!(
            0,
            min_border_y_index(Size::new(1, 1), ofs2(offset, 1, 1), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_y(offset, 2))
        );

        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 2))
        );
        assert_eq!(
            1,
            min_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 3))
        );
    }
}

#[test]
fn last_border_tile_y_index_from_src_coord() {
    for offset in OFFSETS {
        assert_eq!(
            0,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 0)
            )
        );
        assert_eq!(
            0,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 1)
            )
        );
        assert_eq!(
            0,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 2)
            )
        );
        assert_eq!(
            1,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 3)
            )
        );
        assert_eq!(
            1,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 4)
            )
        );
        assert_eq!(
            1,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 5)
            )
        );
        assert_eq!(
            2,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 6)
            )
        );
        assert_eq!(
            2,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 7)
            )
        );
        assert_eq!(
            2,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 8)
            )
        );
        assert_eq!(
            3,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 9)
            )
        );
        assert_eq!(
            3,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 10)
            )
        );
        assert_eq!(
            3,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                0,
                offset_y(offset, 11)
            )
        );

        assert_eq!(
            0,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 0)
            )
        );
        assert_eq!(
            1,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 1)
            )
        );
        assert_eq!(
            2,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 2)
            )
        );
        assert_eq!(
            3,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 3)
            )
        );
        assert_eq!(
            4,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 4)
            )
        );
        assert_eq!(
            5,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 5)
            )
        );
        assert_eq!(
            6,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 6)
            )
        );
        assert_eq!(
            7,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 7)
            )
        );
        assert_eq!(
            7,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 8)
            )
        );
        assert_eq!(
            7,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 9)
            )
        );
        assert_eq!(
            7,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 10)
            )
        );
        assert_eq!(
            7,
            max_border_y_index(
                Size::new(3, 3),
                ofs2(offset, 10, 10),
                1,
                offset_y(offset, 11)
            )
        );

        assert_eq!(
            0,
            max_border_y_index(Size::new(1, 1), ofs2(offset, 1, 1), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(2, 2), ofs2(offset, 2, 2), 0, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 0, offset_y(offset, 2))
        );

        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 2))
        );
        assert_eq!(
            1,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 0, offset_y(offset, 3))
        );

        assert_eq!(
            0,
            max_border_y_index(Size::new(1, 1), ofs2(offset, 1, 1), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(2, 2), ofs2(offset, 2, 2), 1, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_y(offset, 0))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_y(offset, 1))
        );
        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 3), 1, offset_y(offset, 2))
        );

        assert_eq!(
            0,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 0))
        );
        assert_eq!(
            1,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 1))
        );
        assert_eq!(
            1,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 2))
        );
        assert_eq!(
            1,
            max_border_y_index(Size::new(3, 3), ofs2(offset, 3, 4), 1, offset_y(offset, 3))
        );
    }
}

#[test]
fn tile_size_x() {
    for offset in OFFSETS {
        assert_eq!(5, size_x(Size::new(5, 5), ofs2(offset, 5, 5), 0, 0));
        assert_eq!(5, size_x(Size::new(5, 5), ofs2(offset, 5, 5), 1, 0));

        assert_eq!(5, size_x(Size::new(5, 5), ofs2(offset, 6, 6), 0, 0));
        assert_eq!(1, size_x(Size::new(5, 5), ofs2(offset, 6, 6), 0, 1));
        assert_eq!(4, size_x(Size::new(5, 5), ofs2(offset, 6, 6), 1, 0));
        assert_eq!(2, size_x(Size::new(5, 5), ofs2(offset, 6, 6), 1, 1));

        assert_eq!(5, size_x(Size::new(5, 5), ofs2(offset, 8, 8), 0, 0));
        assert_eq!(3, size_x(Size::new(5, 5), ofs2(offset, 8, 8), 0, 1));
        assert_eq!(4, size_x(Size::new(5, 5), ofs2(offset, 8, 8), 1, 0));
        assert_eq!(4, size_x(Size::new(5, 5), ofs2(offset, 8, 8), 1, 1));

        assert_eq!(5, size_x(Size::new(5, 5), ofs2(offset, 10, 10), 0, 0));
        assert_eq!(5, size_x(Size::new(5, 5), ofs2(offset, 10, 10), 0, 1));
        assert_eq!(4, size_x(Size::new(5, 5), ofs2(offset, 10, 10), 1, 0));
        assert_eq!(3, size_x(Size::new(5, 5), ofs2(offset, 10, 10), 1, 1));
        assert_eq!(3, size_x(Size::new(5, 5), ofs2(offset, 10, 10), 1, 2));

        assert_eq!(4, size_x(Size::new(5, 5), ofs2(offset, 11, 11), 1, 2));
        assert_eq!(3, size_x(Size::new(5, 5), ofs2(offset, 12, 12), 1, 2));

        assert_eq!(3, size_x(Size::new(5, 9), ofs2(offset, 12, 17), 1, 2));
    }
}

#[test]
fn tile_size_y() {
    for offset in OFFSETS {
        assert_eq!(5, size_y(Size::new(5, 5), ofs2(offset, 5, 5), 0, 0));
        assert_eq!(5, size_y(Size::new(5, 5), ofs2(offset, 5, 5), 1, 0));

        assert_eq!(5, size_y(Size::new(5, 5), ofs2(offset, 6, 6), 0, 0));
        assert_eq!(1, size_y(Size::new(5, 5), ofs2(offset, 6, 6), 0, 1));
        assert_eq!(4, size_y(Size::new(5, 5), ofs2(offset, 6, 6), 1, 0));
        assert_eq!(2, size_y(Size::new(5, 5), ofs2(offset, 6, 6), 1, 1));

        assert_eq!(5, size_y(Size::new(5, 5), ofs2(offset, 8, 8), 0, 0));
        assert_eq!(3, size_y(Size::new(5, 5), ofs2(offset, 8, 8), 0, 1));
        assert_eq!(4, size_y(Size::new(5, 5), ofs2(offset, 8, 8), 1, 0));
        assert_eq!(4, size_y(Size::new(5, 5), ofs2(offset, 8, 8), 1, 1));

        assert_eq!(5, size_y(Size::new(5, 5), ofs2(offset, 10, 10), 0, 0));
        assert_eq!(5, size_y(Size::new(5, 5), ofs2(offset, 10, 10), 0, 1));
        assert_eq!(4, size_y(Size::new(5, 5), ofs2(offset, 10, 10), 1, 0));
        assert_eq!(3, size_y(Size::new(5, 5), ofs2(offset, 10, 10), 1, 1));
        assert_eq!(3, size_y(Size::new(5, 5), ofs2(offset, 10, 10), 1, 2));

        assert_eq!(4, size_y(Size::new(5, 5), ofs2(offset, 11, 11), 1, 2));
        assert_eq!(3, size_y(Size::new(5, 5), ofs2(offset, 12, 12), 1, 2));

        assert_eq!(3, size_y(Size::new(9, 5), ofs2(offset, 17, 12), 1, 2));
    }
}

#[test]
fn tile_size_x_and_tile_position_x() {
    for offset in OFFSETS {
        // Single tile cases:
        assert_eq!(1, size_x(Size::new(3, 3), ofs2(offset, 1, 1), 0, 0));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 1, 1), 0, 0)
        );
        assert_eq!(1, size_x(Size::new(3, 3), ofs2(offset, 1, 100), 0, 0));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 1, 100), 0, 0)
        );
        assert_eq!(3, size_x(Size::new(3, 3), ofs2(offset, 3, 1), 0, 0));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 3, 1), 0, 0)
        );
        assert_eq!(3, size_x(Size::new(3, 3), ofs2(offset, 3, 100), 0, 0));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 3, 100), 0, 0)
        );
        assert_eq!(1, size_x(Size::new(3, 3), ofs2(offset, 1, 1), 1, 0));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 1, 1), 1, 0)
        );
        assert_eq!(1, size_x(Size::new(3, 3), ofs2(offset, 1, 100), 1, 0));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 1, 100), 1, 0)
        );
        assert_eq!(3, size_x(Size::new(3, 3), ofs2(offset, 3, 1), 1, 0));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 3, 1), 1, 0)
        );
        assert_eq!(3, size_x(Size::new(3, 3), ofs2(offset, 3, 100), 1, 0));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 3, 100), 1, 0)
        );

        // Multiple tiles:
        // no border
        // positions 0, 3
        assert_eq!(2, num_tiles(Size::new(3, 3), ofs2(offset, 6, 1), 0));
        assert_eq!(3, size_x(Size::new(3, 3), ofs2(offset, 6, 1), 0, 0));
        assert_eq!(3, size_x(Size::new(3, 3), ofs2(offset, 6, 1), 0, 1));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 6, 1), 0, 0)
        );
        assert_eq!(
            offset_x(offset, 3),
            pos_x(Size::new(3, 3), ofs2(offset, 6, 1), 0, 1)
        );
        assert_eq!(3, size_x(Size::new(3, 3), ofs2(offset, 6, 100), 0, 0));
        assert_eq!(3, size_x(Size::new(3, 3), ofs2(offset, 6, 100), 0, 1));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 6, 100), 0, 0)
        );
        assert_eq!(
            offset_x(offset, 3),
            pos_x(Size::new(3, 3), ofs2(offset, 6, 100), 0, 1)
        );

        // Multiple tiles:
        // with border
        // positions 0, 2, 3, 4
        assert_eq!(4, num_tiles(Size::new(3, 3), ofs2(offset, 6, 1), 1));
        assert_eq!(2, size_x(Size::new(3, 3), ofs2(offset, 6, 1), 1, 0));
        assert_eq!(1, size_x(Size::new(3, 3), ofs2(offset, 6, 1), 1, 1));
        assert_eq!(1, size_x(Size::new(3, 3), ofs2(offset, 6, 1), 1, 2));
        assert_eq!(2, size_x(Size::new(3, 3), ofs2(offset, 6, 1), 1, 3));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 3), ofs2(offset, 6, 1), 1, 0)
        );
        assert_eq!(
            offset_x(offset, 2),
            pos_x(Size::new(3, 3), ofs2(offset, 6, 1), 1, 1)
        );
        assert_eq!(
            offset_x(offset, 3),
            pos_x(Size::new(3, 3), ofs2(offset, 6, 1), 1, 2)
        );
        assert_eq!(
            offset_x(offset, 4),
            pos_x(Size::new(3, 3), ofs2(offset, 6, 1), 1, 3)
        );
        assert_eq!(2, size_x(Size::new(3, 7), ofs2(offset, 6, 100), 1, 0));
        assert_eq!(1, size_x(Size::new(3, 7), ofs2(offset, 6, 100), 1, 1));
        assert_eq!(1, size_x(Size::new(3, 7), ofs2(offset, 6, 100), 1, 2));
        assert_eq!(2, size_x(Size::new(3, 7), ofs2(offset, 6, 100), 1, 3));
        assert_eq!(
            offset_x(offset, 0),
            pos_x(Size::new(3, 7), ofs2(offset, 6, 100), 1, 0)
        );
        assert_eq!(
            offset_x(offset, 2),
            pos_x(Size::new(3, 7), ofs2(offset, 6, 100), 1, 1)
        );
        assert_eq!(
            offset_x(offset, 3),
            pos_x(Size::new(3, 7), ofs2(offset, 6, 100), 1, 2)
        );
        assert_eq!(
            offset_x(offset, 4),
            pos_x(Size::new(3, 7), ofs2(offset, 6, 100), 1, 3)
        );
    }
}

#[test]
fn tile_size_y_and_tile_position_y() {
    for offset in OFFSETS {
        // Single tile cases:
        assert_eq!(1, size_y(Size::new(3, 3), ofs2(offset, 1, 1), 0, 0));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 1), 0, 0)
        );
        assert_eq!(1, size_y(Size::new(3, 3), ofs2(offset, 100, 1), 0, 0));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 100, 1), 0, 0)
        );
        assert_eq!(3, size_y(Size::new(3, 3), ofs2(offset, 1, 3), 0, 0));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 3), 0, 0)
        );
        assert_eq!(3, size_y(Size::new(3, 3), ofs2(offset, 100, 3), 0, 0));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 100, 3), 0, 0)
        );
        assert_eq!(1, size_y(Size::new(3, 3), ofs2(offset, 1, 1), 1, 0));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 1), 1, 0)
        );
        assert_eq!(1, size_y(Size::new(3, 3), ofs2(offset, 100, 1), 1, 0));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 100, 1), 1, 0)
        );
        assert_eq!(3, size_y(Size::new(3, 3), ofs2(offset, 1, 3), 1, 0));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 3), 1, 0)
        );
        assert_eq!(3, size_y(Size::new(3, 3), ofs2(offset, 100, 3), 1, 0));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 100, 3), 1, 0)
        );

        // Multiple tiles:
        // no border
        // positions 0, 3
        assert_eq!(2, num_tiles(Size::new(3, 3), ofs2(offset, 1, 6), 0));
        assert_eq!(3, size_y(Size::new(3, 3), ofs2(offset, 1, 6), 0, 0));
        assert_eq!(3, size_y(Size::new(3, 3), ofs2(offset, 1, 6), 0, 1));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 6), 0, 0)
        );
        assert_eq!(
            offset_y(offset, 3),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 6), 0, 1)
        );
        assert_eq!(3, size_y(Size::new(3, 3), ofs2(offset, 100, 6), 0, 0));
        assert_eq!(3, size_y(Size::new(3, 3), ofs2(offset, 100, 6), 0, 1));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 100, 6), 0, 0)
        );
        assert_eq!(
            offset_y(offset, 3),
            pos_y(Size::new(3, 3), ofs2(offset, 100, 6), 0, 1)
        );

        // Multiple tiles:
        // with border
        // positions 0, 2, 3, 4
        assert_eq!(4, num_tiles(Size::new(3, 3), ofs2(offset, 1, 6), 1));
        assert_eq!(2, size_y(Size::new(3, 3), ofs2(offset, 1, 6), 1, 0));
        assert_eq!(1, size_y(Size::new(3, 3), ofs2(offset, 1, 6), 1, 1));
        assert_eq!(1, size_y(Size::new(3, 3), ofs2(offset, 1, 6), 1, 2));
        assert_eq!(2, size_y(Size::new(3, 3), ofs2(offset, 1, 6), 1, 3));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 6), 1, 0)
        );
        assert_eq!(
            offset_y(offset, 2),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 6), 1, 1)
        );
        assert_eq!(
            offset_y(offset, 3),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 6), 1, 2)
        );
        assert_eq!(
            offset_y(offset, 4),
            pos_y(Size::new(3, 3), ofs2(offset, 1, 6), 1, 3)
        );
        assert_eq!(2, size_y(Size::new(7, 3), ofs2(offset, 100, 6), 1, 0));
        assert_eq!(1, size_y(Size::new(7, 3), ofs2(offset, 100, 6), 1, 1));
        assert_eq!(1, size_y(Size::new(7, 3), ofs2(offset, 100, 6), 1, 2));
        assert_eq!(2, size_y(Size::new(7, 3), ofs2(offset, 100, 6), 1, 3));
        assert_eq!(
            offset_y(offset, 0),
            pos_y(Size::new(7, 3), ofs2(offset, 100, 6), 1, 0)
        );
        assert_eq!(
            offset_y(offset, 2),
            pos_y(Size::new(7, 3), ofs2(offset, 100, 6), 1, 1)
        );
        assert_eq!(
            offset_y(offset, 3),
            pos_y(Size::new(7, 3), ofs2(offset, 100, 6), 1, 2)
        );
        assert_eq!(
            offset_y(offset, 4),
            pos_y(Size::new(7, 3), ofs2(offset, 100, 6), 1, 3)
        );
    }
}

#[test]
fn set_tiling_size() {
    for offset in OFFSETS {
        let mut data = TilingData::new(Size::new(5, 5), ofs2(offset, 5, 5), 0);
        assert_eq!(ofs2(offset, 5, 5), data.tiling_rect());
        assert_eq!(1, data.num_tiles_x());
        assert_eq!(5, data.tile_size_x(0));
        assert_eq!(1, data.num_tiles_y());
        assert_eq!(5, data.tile_size_y(0));

        data.set_tiling_rect(ofs2(offset, 6, 5));
        assert_eq!(ofs2(offset, 6, 5), data.tiling_rect());
        assert_eq!(2, data.num_tiles_x());
        assert_eq!(5, data.tile_size_x(0));
        assert_eq!(1, data.tile_size_x(1));
        assert_eq!(1, data.num_tiles_y());
        assert_eq!(5, data.tile_size_y(0));

        data.set_tiling_rect(ofs2(offset, 5, 12));
        assert_eq!(ofs2(offset, 5, 12), data.tiling_rect());
        assert_eq!(1, data.num_tiles_x());
        assert_eq!(5, data.tile_size_x(0));
        assert_eq!(3, data.num_tiles_y());
        assert_eq!(5, data.tile_size_y(0));
        assert_eq!(5, data.tile_size_y(1));
        assert_eq!(2, data.tile_size_y(2));
    }
}

#[test]
fn set_max_texture_size_no_borders() {
    for offset in OFFSETS {
        let mut data = TilingData::new(Size::new(8, 8), ofs2(offset, 16, 32), 0);
        assert_eq!(2, data.num_tiles_x());
        assert_eq!(4, data.num_tiles_y());

        data.set_max_texture_size(Size::new(32, 32));
        assert_eq!(Size::new(32, 32), data.max_texture_size());
        assert_eq!(1, data.num_tiles_x());
        assert_eq!(1, data.num_tiles_y());

        data.set_max_texture_size(Size::new(2, 2));
        assert_eq!(Size::new(2, 2), data.max_texture_size());
        assert_eq!(8, data.num_tiles_x());
        assert_eq!(16, data.num_tiles_y());

        data.set_max_texture_size(Size::new(5, 5));
        assert_eq!(Size::new(5, 5), data.max_texture_size());
        assert_eq!(4, data.num_tiles_x());
        assert_eq!(7, data.num_tiles_y());

        data.set_max_texture_size(Size::new(8, 5));
        assert_eq!(Size::new(8, 5), data.max_texture_size());
        assert_eq!(2, data.num_tiles_x());
        assert_eq!(7, data.num_tiles_y());
    }
}

#[test]
fn set_max_texture_size_borders() {
    for offset in OFFSETS {
        let mut data = TilingData::new(Size::new(8, 8), ofs2(offset, 16, 32), 1);
        assert_eq!(3, data.num_tiles_x());
        assert_eq!(5, data.num_tiles_y());

        data.set_max_texture_size(Size::new(32, 32));
        assert_eq!(Size::new(32, 32), data.max_texture_size());
        assert_eq!(1, data.num_tiles_x());
        assert_eq!(1, data.num_tiles_y());

        data.set_max_texture_size(Size::new(2, 2));
        assert_eq!(Size::new(2, 2), data.max_texture_size());
        assert_eq!(0, data.num_tiles_x());
        assert_eq!(0, data.num_tiles_y());

        data.set_max_texture_size(Size::new(5, 5));
        assert_eq!(Size::new(5, 5), data.max_texture_size());
        assert_eq!(5, data.num_tiles_x());
        assert_eq!(10, data.num_tiles_y());

        data.set_max_texture_size(Size::new(8, 5));
        assert_eq!(Size::new(8, 5), data.max_texture_size());
        assert_eq!(3, data.num_tiles_x());
        assert_eq!(10, data.num_tiles_y());
    }
}

#[test]
fn expand_rect_to_tile_bounds() {
    for offset in OFFSETS {
        let data = TilingData::new(Size::new(4, 4), ofs2(offset, 16, 32), 1);

        // Small rect at tiling rect origin rounds up to tile 0, 0.
        let at_origin_src = ofs2(offset, 1, 1);
        let at_origin_result = data.tile_bounds(0, 0);
        assert_ne!(at_origin_src, at_origin_result);
        assert_eq!(
            at_origin_result,
            data.expand_rect_to_tile_bounds(at_origin_src)
        );

        // Arbitrary internal rect.
        let rect_src = ofs4(offset, 6, 6, 1, 3);
        // Tile 2, 2 => Rect::from_xywh(4, 4, 4, 4)
        // Tile 3, 4 => Rect::from_xywh(6, 8, 4, 4)
        let rect_result = union_rects_of(data.tile_bounds(2, 2), data.tile_bounds(3, 4));
        assert_ne!(rect_src, rect_result);
        assert_eq!(rect_result, data.expand_rect_to_tile_bounds(rect_src));

        // On tile bounds rounds up to next tile (since border overlaps).
        let border_rect_src = union_rects_of(data.tile_bounds(1, 2), data.tile_bounds(3, 4));
        let border_rect_result = union_rects_of(data.tile_bounds(0, 1), data.tile_bounds(4, 5));
        assert_eq!(
            border_rect_result,
            data.expand_rect_to_tile_bounds(border_rect_src)
        );

        // Equal to tiling rect.
        assert_eq!(
            data.tiling_rect(),
            data.expand_rect_to_tile_bounds(data.tiling_rect())
        );

        // Containing, but larger than tiling rect.
        assert_eq!(
            data.tiling_rect(),
            data.expand_rect_to_tile_bounds(ofs2(offset, 100, 100))
        );

        // Non-intersecting with tiling rect.
        let non_intersect = ofs4(offset, 200, 200, 100, 100);
        assert!(!(non_intersect.intersects(&data.tiling_rect())));
        assert_eq!(
            Rect::default(),
            data.expand_rect_to_tile_bounds(non_intersect)
        );

        let data2 = TilingData::new(Size::new(8, 8), ofs2(offset, 32, 64), 1);

        // Inside other tile border texels doesn't include other tiles.
        let mut inner_rect_src = data2.tile_bounds(1, 1);
        inner_rect_src.inset(Insets::vh(data.border_texels(), data2.border_texels()));
        let inner_rect_result = data2.tile_bounds(1, 1);
        let expanded = data2.expand_rect_to_tile_bounds(inner_rect_src);
        assert_eq!(inner_rect_result.to_string(), expanded.to_string());
    }
}

#[test]
fn assignment() {
    for offset in OFFSETS {
        {
            let source = TilingData::new(Size::new(8, 8), ofs2(offset, 16, 32), 1);
            let dest = source;
            assert_eq!(source.border_texels(), dest.border_texels());
            assert_eq!(source.max_texture_size(), dest.max_texture_size());
            assert_eq!(source.num_tiles_x(), dest.num_tiles_x());
            assert_eq!(source.num_tiles_y(), dest.num_tiles_y());
            assert_eq!(source.tiling_rect(), dest.tiling_rect());
        }
        {
            let source = TilingData::new(Size::new(7, 3), ofs2(offset, 6, 100), 0);
            let dest = source;
            assert_eq!(source.border_texels(), dest.border_texels());
            assert_eq!(source.max_texture_size(), dest.max_texture_size());
            assert_eq!(source.num_tiles_x(), dest.num_tiles_x());
            assert_eq!(source.num_tiles_y(), dest.num_tiles_y());
            assert_eq!(source.tiling_rect(), dest.tiling_rect());
        }
    }
}

#[test]
fn large_borders() {
    for offset in OFFSETS {
        let data = TilingData::new(Size::new(100, 80), ofs2(offset, 200, 145), 30);
        assert_eq!(30, data.border_texels());

        assert_eq!(70, data.tile_size_x(0));
        assert_eq!(40, data.tile_size_x(1));
        assert_eq!(40, data.tile_size_x(2));
        assert_eq!(50, data.tile_size_x(3));
        assert_eq!(4, data.num_tiles_x());

        assert_eq!(50, data.tile_size_y(0));
        assert_eq!(20, data.tile_size_y(1));
        assert_eq!(20, data.tile_size_y(2));
        assert_eq!(20, data.tile_size_y(3));
        assert_eq!(35, data.tile_size_y(4));
        assert_eq!(5, data.num_tiles_y());

        assert_eq!(ofs2(offset, 70, 50), data.tile_bounds(0, 0));
        assert_eq!(ofs4(offset, 70, 50, 40, 20), data.tile_bounds(1, 1));
        assert_eq!(ofs4(offset, 110, 110, 40, 35), data.tile_bounds(2, 4));
        assert_eq!(ofs4(offset, 150, 70, 50, 20), data.tile_bounds(3, 2));
        assert_eq!(ofs4(offset, 150, 110, 50, 35), data.tile_bounds(3, 4));

        assert_eq!(ofs2(offset, 100, 80), data.tile_bounds_with_border(0, 0));
        assert_eq!(
            ofs4(offset, 40, 20, 100, 80),
            data.tile_bounds_with_border(1, 1)
        );
        assert_eq!(
            ofs4(offset, 80, 80, 100, 65),
            data.tile_bounds_with_border(2, 4)
        );
        assert_eq!(
            ofs4(offset, 120, 40, 80, 80),
            data.tile_bounds_with_border(3, 2)
        );
        assert_eq!(
            ofs4(offset, 120, 80, 80, 65),
            data.tile_bounds_with_border(3, 4)
        );

        assert_eq!(0, data.tile_x_index_from_src_coord(offset_x(offset, 0)));
        assert_eq!(0, data.tile_x_index_from_src_coord(offset_x(offset, 69)));
        assert_eq!(1, data.tile_x_index_from_src_coord(offset_x(offset, 70)));
        assert_eq!(1, data.tile_x_index_from_src_coord(offset_x(offset, 109)));
        assert_eq!(2, data.tile_x_index_from_src_coord(offset_x(offset, 110)));
        assert_eq!(2, data.tile_x_index_from_src_coord(offset_x(offset, 149)));
        assert_eq!(3, data.tile_x_index_from_src_coord(offset_x(offset, 150)));
        assert_eq!(3, data.tile_x_index_from_src_coord(offset_x(offset, 199)));

        assert_eq!(0, data.tile_y_index_from_src_coord(offset_y(offset, 0)));
        assert_eq!(0, data.tile_y_index_from_src_coord(offset_y(offset, 49)));
        assert_eq!(1, data.tile_y_index_from_src_coord(offset_y(offset, 50)));
        assert_eq!(1, data.tile_y_index_from_src_coord(offset_y(offset, 69)));
        assert_eq!(2, data.tile_y_index_from_src_coord(offset_y(offset, 70)));
        assert_eq!(2, data.tile_y_index_from_src_coord(offset_y(offset, 89)));
        assert_eq!(3, data.tile_y_index_from_src_coord(offset_y(offset, 90)));
        assert_eq!(3, data.tile_y_index_from_src_coord(offset_y(offset, 109)));
        assert_eq!(4, data.tile_y_index_from_src_coord(offset_y(offset, 110)));
        assert_eq!(4, data.tile_y_index_from_src_coord(offset_y(offset, 144)));

        assert_eq!(
            0,
            data.first_border_tile_x_index_from_src_coord(offset_x(offset, 0))
        );
        assert_eq!(
            0,
            data.first_border_tile_x_index_from_src_coord(offset_x(offset, 99))
        );
        assert_eq!(
            1,
            data.first_border_tile_x_index_from_src_coord(offset_x(offset, 100))
        );
        assert_eq!(
            1,
            data.first_border_tile_x_index_from_src_coord(offset_x(offset, 139))
        );
        assert_eq!(
            2,
            data.first_border_tile_x_index_from_src_coord(offset_x(offset, 140))
        );
        assert_eq!(
            2,
            data.first_border_tile_x_index_from_src_coord(offset_x(offset, 179))
        );
        assert_eq!(
            3,
            data.first_border_tile_x_index_from_src_coord(offset_x(offset, 180))
        );
        assert_eq!(
            3,
            data.first_border_tile_x_index_from_src_coord(offset_x(offset, 199))
        );

        assert_eq!(
            0,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 0))
        );
        assert_eq!(
            0,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 79))
        );
        assert_eq!(
            1,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 80))
        );
        assert_eq!(
            1,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 99))
        );
        assert_eq!(
            2,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 100))
        );
        assert_eq!(
            2,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 119))
        );
        assert_eq!(
            3,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 120))
        );
        assert_eq!(
            3,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 139))
        );
        assert_eq!(
            4,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 140))
        );
        assert_eq!(
            4,
            data.first_border_tile_y_index_from_src_coord(offset_y(offset, 144))
        );

        assert_eq!(
            0,
            data.last_border_tile_x_index_from_src_coord(offset_x(offset, 0))
        );
        assert_eq!(
            0,
            data.last_border_tile_x_index_from_src_coord(offset_x(offset, 39))
        );
        assert_eq!(
            1,
            data.last_border_tile_x_index_from_src_coord(offset_x(offset, 40))
        );
        assert_eq!(
            1,
            data.last_border_tile_x_index_from_src_coord(offset_x(offset, 79))
        );
        assert_eq!(
            2,
            data.last_border_tile_x_index_from_src_coord(offset_x(offset, 80))
        );
        assert_eq!(
            2,
            data.last_border_tile_x_index_from_src_coord(offset_x(offset, 119))
        );
        assert_eq!(
            3,
            data.last_border_tile_x_index_from_src_coord(offset_x(offset, 120))
        );
        assert_eq!(
            3,
            data.last_border_tile_x_index_from_src_coord(offset_x(offset, 199))
        );

        assert_eq!(
            0,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 0))
        );
        assert_eq!(
            0,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 19))
        );
        assert_eq!(
            1,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 20))
        );
        assert_eq!(
            1,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 39))
        );
        assert_eq!(
            2,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 40))
        );
        assert_eq!(
            2,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 59))
        );
        assert_eq!(
            3,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 60))
        );
        assert_eq!(
            3,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 79))
        );
        assert_eq!(
            4,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 80))
        );
        assert_eq!(
            4,
            data.last_border_tile_y_index_from_src_coord(offset_y(offset, 144))
        );
    }
}

#[test]
fn iterator_no_border_texels() {
    for offset in OFFSETS {
        let data = TilingData::new(Size::new(10, 10), ofs2(offset, 40, 25), 0);
        // X border index by src coord: [0-10), [10-20), [20, 30), [30, 40)
        // Y border index by src coord: [0-10), [10-20), [20, 25)
        test_iterate_all(data, ofs2(offset, 40, 25), 0, 0, 3, 2);
        test_iterate_all(data, ofs4(offset, 15, 15, 8, 8), 1, 1, 2, 2);

        // Oversized.
        test_iterate_all(data, ofs4(offset, -100, -100, 1000, 1000), 0, 0, 3, 2);
        test_iterate_all(data, ofs4(offset, -100, 20, 1000, 1), 0, 2, 3, 2);
        test_iterate_all(data, ofs4(offset, 29, -100, 31, 1000), 2, 0, 3, 2);
        // Nonintersecting.
        test_iterate_all(data, ofs4(offset, 60, 80, 100, 100), 0, 0, -1, -1);
    }
}

#[test]
fn borders_iterator_one_border_texel() {
    for offset in OFFSETS {
        let data = TilingData::new(Size::new(10, 20), ofs2(offset, 25, 45), 1);
        // X border index by src coord: [0-10), [8-18), [16-25)
        // Y border index by src coord: [0-20), [18-38), [36-45)
        test_iterate_borders(data, ofs2(offset, 25, 45), 0, 0, 2, 2);
        test_iterate_borders(data, ofs4(offset, 18, 19, 3, 17), 2, 0, 2, 1);
        test_iterate_borders(data, ofs4(offset, 10, 20, 6, 16), 1, 1, 1, 1);
        test_iterate_borders(data, ofs4(offset, 9, 19, 8, 18), 0, 0, 2, 2);
        // Oversized.
        test_iterate_borders(data, ofs4(offset, -100, -100, 1000, 1000), 0, 0, 2, 2);
        test_iterate_borders(data, ofs4(offset, -100, 20, 1000, 1), 0, 1, 2, 1);
        test_iterate_borders(data, ofs4(offset, 18, -100, 6, 1000), 2, 0, 2, 2);
        // Nonintersecting.
        test_iterate_borders(data, ofs4(offset, 60, 80, 100, 100), 0, 0, -1, -1);
    }
}

#[test]
fn no_borders_iterator_one_border_texel() {
    for offset in OFFSETS {
        let data = TilingData::new(Size::new(10, 20), ofs2(offset, 25, 45), 1);
        // X index by src coord: [0-9), [9-17), [17-25)
        // Y index by src coord: [0-19), [19-37), [37-45)
        test_iterate_no_borders(data, ofs2(offset, 25, 45), 0, 0, 2, 2);
        test_iterate_no_borders(data, ofs4(offset, 17, 19, 3, 18), 2, 1, 2, 1);
        test_iterate_no_borders(data, ofs4(offset, 17, 19, 3, 19), 2, 1, 2, 2);
        test_iterate_no_borders(data, ofs4(offset, 8, 18, 9, 19), 0, 0, 1, 1);
        test_iterate_no_borders(data, ofs4(offset, 9, 19, 9, 19), 1, 1, 2, 2);
        // Oversized.
        test_iterate_no_borders(data, ofs4(offset, -100, -100, 1000, 1000), 0, 0, 2, 2);
        test_iterate_no_borders(data, ofs4(offset, -100, 20, 1000, 1), 0, 1, 2, 1);
        test_iterate_no_borders(data, ofs4(offset, 18, -100, 6, 1000), 2, 0, 2, 2);
        // Nonintersecting.
        test_iterate_no_borders(data, ofs4(offset, 60, 80, 100, 100), 0, 0, -1, -1);
    }
}

#[test]
fn borders_iterator_many_border_texels() {
    for offset in OFFSETS {
        let data = TilingData::new(Size::new(50, 60), ofs2(offset, 65, 110), 20);
        // X border index by src coord: [0-50), [10-60), [20-65)
        // Y border index by src coord: [0-60), [20-80), [40-100), [60-110)
        test_iterate_borders(data, ofs2(offset, 65, 110), 0, 0, 2, 3);
        test_iterate_borders(data, ofs4(offset, 50, 60, 15, 65), 1, 1, 2, 3);
        test_iterate_borders(data, ofs4(offset, 60, 30, 2, 10), 2, 0, 2, 1);
        // Oversized.
        test_iterate_borders(data, ofs4(offset, -100, -100, 1000, 1000), 0, 0, 2, 3);
        test_iterate_borders(data, ofs4(offset, -100, 10, 1000, 10), 0, 0, 2, 0);
        test_iterate_borders(data, ofs4(offset, 10, -100, 10, 1000), 0, 0, 1, 3);
        // Nonintersecting.
        test_iterate_borders(data, ofs4(offset, 65, 110, 100, 100), 0, 0, -1, -1);
    }
}

#[test]
fn no_borders_iterator_many_border_texels() {
    for offset in OFFSETS {
        let data = TilingData::new(Size::new(50, 60), ofs2(offset, 65, 110), 20);
        // X index by src coord: [0-30), [30-40), [40, 65)
        // Y index by src coord: [0-40), [40-60), [60, 80), [80-110)
        test_iterate_no_borders(data, ofs2(offset, 65, 110), 0, 0, 2, 3);
        test_iterate_no_borders(data, ofs4(offset, 30, 40, 15, 65), 1, 1, 2, 3);
        test_iterate_no_borders(data, ofs4(offset, 60, 20, 2, 21), 2, 0, 2, 1);
        // Oversized.
        test_iterate_no_borders(data, ofs4(offset, -100, -100, 1000, 1000), 0, 0, 2, 3);
        test_iterate_no_borders(data, ofs4(offset, -100, 10, 1000, 10), 0, 0, 2, 0);
        test_iterate_no_borders(data, ofs4(offset, 10, -100, 10, 1000), 0, 0, 0, 3);
        // Nonintersecting.
        test_iterate_no_borders(data, ofs4(offset, 65, 110, 100, 100), 0, 0, -1, -1);
    }
}

#[test]
fn iterator_one_tile() {
    for offset in OFFSETS {
        let no_border = TilingData::new(Size::new(1000, 1000), ofs2(offset, 30, 40), 0);
        test_iterate_all(no_border, ofs2(offset, 30, 40), 0, 0, 0, 0);
        test_iterate_all(no_border, ofs4(offset, 10, 10, 20, 20), 0, 0, 0, 0);
        test_iterate_all(no_border, ofs4(offset, 30, 40, 100, 100), 0, 0, -1, -1);

        let one_border = TilingData::new(Size::new(1000, 1000), ofs2(offset, 30, 40), 1);
        test_iterate_all(one_border, ofs2(offset, 30, 40), 0, 0, 0, 0);
        test_iterate_all(one_border, ofs4(offset, 10, 10, 20, 20), 0, 0, 0, 0);
        test_iterate_all(one_border, ofs4(offset, 30, 40, 100, 100), 0, 0, -1, -1);

        let big_border = TilingData::new(Size::new(1000, 1000), ofs2(offset, 30, 40), 50);
        test_iterate_all(big_border, ofs2(offset, 30, 40), 0, 0, 0, 0);
        test_iterate_all(big_border, ofs4(offset, 10, 10, 20, 20), 0, 0, 0, 0);
        test_iterate_all(big_border, ofs4(offset, 30, 40, 100, 100), 0, 0, -1, -1);
    }
}

#[test]
fn iterator_no_tiles() {
    for offset in OFFSETS {
        let data = TilingData::new(Size::new(100, 100), ofs2(offset, 0, 0), 0);
        test_iterate_all(data, ofs2(offset, 100, 100), 0, 0, -1, -1);
    }
}

#[test]
fn difference_iterator_ignore_geometry() {
    for offset in OFFSETS {
        // This test is checking that the iterator can handle different geometries of
        // ignore rects relative to the consider rect.  The consider rect indices
        // themselves are mostly tested by the non-difference iterator tests, so the
        // full rect is mostly used here for simplicity.

        // X border index by src coord: [0-10), [10-20), [20, 30), [30, 40)
        // Y border index by src coord: [0-10), [10-20), [20, 25)
        let data = TilingData::new(Size::new(10, 10), ofs2(offset, 40, 25), 0);

        // Fully ignored
        test_diff(data, ofs2(offset, 40, 25), ofs2(offset, 40, 25), 0);
        test_diff(
            data,
            ofs2(offset, 40, 25),
            ofs4(offset, -100, -100, 200, 200),
            0,
        );
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 9, 9, 30, 15), 0);
        test_diff(
            data,
            ofs4(offset, 15, 15, 8, 8),
            ofs4(offset, 15, 15, 8, 8),
            0,
        );

        // Fully un-ignored
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, -30, -20, 8, 8), 12);
        test_diff(data, ofs2(offset, 40, 25), ofs2(offset, 0, 0), 12);

        // Top left, remove 2x2 tiles
        test_diff(data, ofs2(offset, 40, 25), ofs2(offset, 20, 19), 8);
        // Bottom right, remove 2x2 tiles
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 20, 15, 20, 6), 8);
        // Bottom left, remove 2x2 tiles
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 0, 15, 20, 6), 8);
        // Top right, remove 2x2 tiles
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 20, 0, 20, 19), 8);
        // Center, remove only one tile
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 10, 10, 5, 5), 11);

        // Left column, flush left, removing two columns
        test_diff(data, ofs2(offset, 40, 25), ofs2(offset, 11, 25), 6);
        // Middle column, removing two columns
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 11, 0, 11, 25), 6);
        // Right column, flush right, removing one column
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 30, 0, 2, 25), 9);

        // Top row, flush top, removing one row
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 0, 5, 40, 5), 8);
        // Middle row, removing one row
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 0, 13, 40, 5), 8);
        // Bottom row, flush bottom, removing two rows
        test_diff(data, ofs2(offset, 40, 25), ofs4(offset, 0, 13, 40, 12), 4);

        // Non-intersecting, but still touching two of the same tiles.
        test_diff(
            data,
            ofs4(offset, 8, 0, 32, 25),
            ofs4(offset, 0, 12, 5, 12),
            10,
        );

        // Intersecting, but neither contains the other. 2x3 with one overlap.
        test_diff(
            data,
            ofs4(offset, 5, 2, 20, 10),
            ofs4(offset, 25, 15, 5, 10),
            5,
        );
    }
}

#[test]
fn difference_iterator_many_border_texels() {
    for offset in OFFSETS {
        // X border index by src coord: [0-50), [10-60), [20-65)
        // Y border index by src coord: [0-60), [20-80), [40-100), [60-110)
        // X tile bounds by src coord: [0-30), [30-40), [40-65)
        // Y tile bounds by src coord: [0-40), [40-60), [60-80), [80-110)
        let data = TilingData::new(Size::new(50, 60), ofs2(offset, 65, 110), 20);

        // Knock out two rows, but not the left column.
        test_diff(
            data,
            ofs4(offset, 10, 30, 55, 80),
            ofs4(offset, 30, 59, 20, 2),
            8,
        );

        // Knock out one row.
        test_diff(
            data,
            ofs4(offset, 10, 30, 55, 80),
            ofs4(offset, 29, 59, 20, 1),
            9,
        );

        // Overlap all tiles with ignore rect.
        test_diff(data, ofs2(offset, 65, 110), ofs4(offset, 29, 39, 12, 42), 0);

        let tile = data.tile_bounds(1, 1);

        // Ignore one tile.
        test_diff(data, ofs4(offset, 20, 30, 45, 80), tile, 11);

        // Include one tile.
        test_diff(data, tile, ofs2(offset, 0, 0), 1);
    }
}

#[test]
fn difference_iterator_one_tile() {
    for offset in OFFSETS {
        let no_border = TilingData::new(Size::new(1000, 1000), ofs2(offset, 30, 40), 0);
        test_diff(no_border, ofs2(offset, 30, 40), ofs2(offset, 0, 0), 1);
        test_diff(
            no_border,
            ofs4(offset, 5, 5, 100, 100),
            ofs4(offset, 5, 5, 1, 1),
            0,
        );

        let one_border = TilingData::new(Size::new(1000, 1000), ofs2(offset, 30, 40), 1);
        test_diff(one_border, ofs2(offset, 30, 40), ofs2(offset, 0, 0), 1);
        test_diff(
            one_border,
            ofs4(offset, 5, 5, 100, 100),
            ofs4(offset, 5, 5, 1, 1),
            0,
        );

        let big_border = TilingData::new(Size::new(1000, 1000), ofs2(offset, 30, 40), 50);
        test_diff(big_border, ofs2(offset, 30, 40), ofs2(offset, 0, 0), 1);
        test_diff(
            big_border,
            ofs4(offset, 5, 5, 100, 100),
            ofs4(offset, 5, 5, 1, 1),
            0,
        );
    }
}

#[test]
fn difference_iterator_no_tiles() {
    for offset in OFFSETS {
        let data = TilingData::new(Size::new(100, 100), ofs2(offset, 0, 0), 0);
        test_diff(data, ofs2(offset, 100, 100), ofs2(offset, 5, 5), 0);
    }
}
