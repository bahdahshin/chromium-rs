// Copyright 2010 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/base/tiling_data.h` and `tiling_data.cc`.
//!
//! A `TilingData` splits a rect of layer coordinates into tiles of at most
//! `max_texture_size`, with an optional border of `border_texels` on each
//! side of a tile. The iterators walk the tiles that a rect touches.

use std::cmp::max;

use cc_base_s2::index_rect::IndexRect;
use cc_base_s2::reverse_spiral_iterator::ReverseSpiralIterator;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::geometry::vector2d::Vector2d;
use ui_gfx_s2::geometry::rect::{union_rects, Rect};
use ui_gfx_s2::geometry::rect_f::RectF;

use crate::spiral_iterator::SpiralIterator;

/// The index rect at the left top corner of the positive quadrant, which means
/// "no index" (`kNonPositiveQuadrantIndexRect` in C++).
const NON_POSITIVE_QUADRANT_INDEX_RECT: IndexRect = IndexRect::new(-1, -1, -1, -1);

/// `ComputeNumTiles`: the number of tiles along one axis.
fn compute_num_tiles(max_texture_size: i32, total_size: i32, border_texels: i32) -> i32 {
    let inner = max_texture_size - 2 * border_texels;
    if inner <= 0 {
        return if total_size > 0 && max_texture_size >= total_size {
            1
        } else {
            0
        };
    }
    // `inner` is positive here, so the division cannot fail.
    let num_tiles = max(1, 1 + (total_size - 1 - 2 * border_texels) / inner);
    if total_size > 0 {
        num_tiles
    } else {
        0
    }
}

/// `cc::TilingData`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TilingData {
    max_texture_size: Size,
    tiling_rect: Rect,
    border_texels: i32,
    // These are computed values.
    num_tiles_x: i32,
    num_tiles_y: i32,
}

impl Default for TilingData {
    fn default() -> Self {
        // `TilingData()`: the border is 0, and the size and the rect are empty.
        TilingData {
            max_texture_size: Size::default(),
            tiling_rect: Rect::default(),
            border_texels: 0,
            num_tiles_x: 0,
            num_tiles_y: 0,
        }
        .recomputed()
    }
}

impl TilingData {
    /// `TilingData(max_texture_size, tiling_rect, border_texels)`.
    pub fn new(max_texture_size: Size, tiling_rect: Rect, border_texels: i32) -> Self {
        let mut tiling = TilingData {
            max_texture_size,
            tiling_rect,
            border_texels,
            num_tiles_x: 0,
            num_tiles_y: 0,
        };
        tiling.set_tiling_rect(tiling_rect);
        tiling
    }

    pub const fn tiling_rect(&self) -> Rect {
        self.tiling_rect
    }

    pub fn set_tiling_rect(&mut self, tiling_rect: Rect) {
        debug_assert!(tiling_rect.x() >= 0);
        debug_assert!(tiling_rect.y() >= 0);
        self.tiling_rect = tiling_rect;
        self.recompute_num_tiles();
    }

    pub const fn max_texture_size(&self) -> Size {
        self.max_texture_size
    }

    pub fn set_max_texture_size(&mut self, max_texture_size: Size) {
        self.max_texture_size = max_texture_size;
        self.recompute_num_tiles();
    }

    pub const fn border_texels(&self) -> i32 {
        self.border_texels
    }

    pub const fn has_empty_bounds(&self) -> bool {
        self.num_tiles_x == 0 || self.num_tiles_y == 0
    }

    pub const fn num_tiles_x(&self) -> i32 {
        self.num_tiles_x
    }

    pub const fn num_tiles_y(&self) -> i32 {
        self.num_tiles_y
    }

    // The following functions map between tile indices and tile geometries.
    // All positions and bounds of tiles are in layer coordinates. Tiles are
    // created within `tiling_rect`, so a tile with index 0 in x/y direction
    // means its x/y position is tiling_rect.x/y() (instead of 0).

    /// Returns the tile index whose non-border texels include `src_position`.
    pub fn tile_x_index_from_src_coord(&self, src_position: i32) -> i32 {
        if self.num_tiles_x <= 1 {
            return 0;
        }
        let x = (src_position - self.tiling_rect.x() - self.border_texels) / self.inner_width();
        x.clamp(0, self.num_tiles_x - 1)
    }

    pub fn tile_y_index_from_src_coord(&self, src_position: i32) -> i32 {
        if self.num_tiles_y <= 1 {
            return 0;
        }
        let y = (src_position - self.tiling_rect.y() - self.border_texels) / self.inner_height();
        y.clamp(0, self.num_tiles_y - 1)
    }

    /// Returns the lowest tile index whose border texels include `src_position`.
    pub fn first_border_tile_x_index_from_src_coord(&self, src_position: i32) -> i32 {
        if self.num_tiles_x <= 1 {
            return 0;
        }
        let x = (src_position - self.tiling_rect.x() - 2 * self.border_texels) / self.inner_width();
        x.clamp(0, self.num_tiles_x - 1)
    }

    pub fn first_border_tile_y_index_from_src_coord(&self, src_position: i32) -> i32 {
        if self.num_tiles_y <= 1 {
            return 0;
        }
        let y =
            (src_position - self.tiling_rect.y() - 2 * self.border_texels) / self.inner_height();
        y.clamp(0, self.num_tiles_y - 1)
    }

    /// Returns the highest tile index whose border texels include `src_position`.
    pub fn last_border_tile_x_index_from_src_coord(&self, src_position: i32) -> i32 {
        if self.num_tiles_x <= 1 {
            return 0;
        }
        let x = (src_position - self.tiling_rect.x()) / self.inner_width();
        x.clamp(0, self.num_tiles_x - 1)
    }

    pub fn last_border_tile_y_index_from_src_coord(&self, src_position: i32) -> i32 {
        if self.num_tiles_y <= 1 {
            return 0;
        }
        let y = (src_position - self.tiling_rect.y()) / self.inner_height();
        y.clamp(0, self.num_tiles_y - 1)
    }

    /// Returns the tile indices around the given rect.
    pub fn tile_around_index_rect(&self, center_rect: Rect) -> IndexRect {
        let tiling = &self.tiling_rect;

        // Determine around left, such that it is between -1 and num_tiles_x.
        let around_left = if center_rect.x() < tiling.x() || center_rect.is_empty() {
            -1
        } else if center_rect.x() >= tiling.right() {
            self.num_tiles_x()
        } else {
            self.tile_x_index_from_src_coord(center_rect.x())
        };

        // Determine around top, such that it is between -1 and num_tiles_y.
        let around_top = if center_rect.y() < tiling.y() || center_rect.is_empty() {
            -1
        } else if center_rect.y() >= tiling.bottom() {
            self.num_tiles_y()
        } else {
            self.tile_y_index_from_src_coord(center_rect.y())
        };

        // Determine around right, such that it is between -1 and num_tiles_x.
        let right_src_coord = center_rect.right() - 1;
        let around_right = if right_src_coord < tiling.x() || center_rect.is_empty() {
            -1
        } else if right_src_coord >= tiling.right() {
            self.num_tiles_x()
        } else {
            self.tile_x_index_from_src_coord(right_src_coord)
        };

        // Determine around bottom, such that it is between -1 and num_tiles_y.
        let bottom_src_coord = center_rect.bottom() - 1;
        let around_bottom = if bottom_src_coord < tiling.y() || center_rect.is_empty() {
            -1
        } else if bottom_src_coord >= tiling.bottom() {
            self.num_tiles_y()
        } else {
            self.tile_y_index_from_src_coord(bottom_src_coord)
        };

        IndexRect::new(around_left, around_right, around_top, around_bottom)
    }

    pub fn expand_rect_to_tile_bounds(&self, rect: Rect) -> Rect {
        if rect.is_empty() || self.has_empty_bounds() {
            return Rect::default();
        }
        if rect.x() > self.tiling_rect.right() || rect.y() > self.tiling_rect.bottom() {
            return Rect::default();
        }

        let index_x = self.first_border_tile_x_index_from_src_coord(rect.x());
        let index_y = self.first_border_tile_y_index_from_src_coord(rect.y());
        let index_right = self.last_border_tile_x_index_from_src_coord(rect.right() - 1);
        let index_bottom = self.last_border_tile_y_index_from_src_coord(rect.bottom() - 1);

        let rect_top_left = self.tile_bounds(index_x, index_y);
        let rect_bottom_right = self.tile_bounds(index_right, index_bottom);
        union_rects(&rect_top_left, &rect_bottom_right)
    }

    pub fn tile_bounds(&self, i: i32, j: i32) -> Rect {
        self.assert_tile(i, j);
        let max_texture_size_x = self.inner_width();
        let max_texture_size_y = self.inner_height();

        let mut lo_x = max_texture_size_x * i;
        if i != 0 {
            lo_x += self.border_texels;
        }
        let mut lo_y = max_texture_size_y * j;
        if j != 0 {
            lo_y += self.border_texels;
        }

        let mut hi_x = max_texture_size_x * (i + 1) + self.border_texels;
        if i + 1 == self.num_tiles_x {
            hi_x += self.border_texels;
        }
        let mut hi_y = max_texture_size_y * (j + 1) + self.border_texels;
        if j + 1 == self.num_tiles_y {
            hi_y += self.border_texels;
        }

        hi_x = hi_x.min(self.tiling_rect.width());
        hi_y = hi_y.min(self.tiling_rect.height());

        self.rect_at(lo_x, lo_y, hi_x - lo_x, hi_y - lo_y)
    }

    pub fn tile_bounds_with_border(&self, i: i32, j: i32) -> Rect {
        self.assert_tile(i, j);
        let max_texture_size_x = self.inner_width();
        let max_texture_size_y = self.inner_height();

        let lo_x = max_texture_size_x * i;
        let lo_y = max_texture_size_y * j;
        let mut hi_x = lo_x + max_texture_size_x + 2 * self.border_texels;
        let mut hi_y = lo_y + max_texture_size_y + 2 * self.border_texels;

        hi_x = hi_x.min(self.tiling_rect.width());
        hi_y = hi_y.min(self.tiling_rect.height());

        self.rect_at(lo_x, lo_y, hi_x - lo_x, hi_y - lo_y)
    }

    pub fn tile_position_x(&self, x_index: i32) -> i32 {
        debug_assert!(x_index >= 0);
        debug_assert!(x_index < self.num_tiles_x);
        let mut pos = self.inner_width() * x_index;
        if x_index != 0 {
            pos += self.border_texels;
        }
        pos + self.tiling_rect.x()
    }

    pub fn tile_position_y(&self, y_index: i32) -> i32 {
        debug_assert!(y_index >= 0);
        debug_assert!(y_index < self.num_tiles_y);
        let mut pos = self.inner_height() * y_index;
        if y_index != 0 {
            pos += self.border_texels;
        }
        pos + self.tiling_rect.y()
    }

    pub fn tile_size_x(&self, x_index: i32) -> i32 {
        debug_assert!(x_index >= 0);
        debug_assert!(x_index < self.num_tiles_x);
        if x_index == 0 && self.num_tiles_x == 1 {
            return self.tiling_rect.width();
        }
        if x_index == 0 && self.num_tiles_x > 1 {
            return self.max_texture_size.width() - self.border_texels;
        }
        if x_index < self.num_tiles_x - 1 {
            return self.max_texture_size.width() - 2 * self.border_texels;
        }
        if x_index == self.num_tiles_x - 1 {
            return self.tiling_rect.right() - self.tile_position_x(x_index);
        }
        // NOTREACHED(): the index is outside the tiling.
        panic!("TilingData::TileSizeX: index {x_index} is outside the tiling");
    }

    pub fn tile_size_y(&self, y_index: i32) -> i32 {
        debug_assert!(y_index >= 0);
        debug_assert!(y_index < self.num_tiles_y);
        if y_index == 0 && self.num_tiles_y == 1 {
            return self.tiling_rect.height();
        }
        if y_index == 0 && self.num_tiles_y > 1 {
            return self.max_texture_size.height() - self.border_texels;
        }
        if y_index < self.num_tiles_y - 1 {
            return self.max_texture_size.height() - 2 * self.border_texels;
        }
        if y_index == self.num_tiles_y - 1 {
            return self.tiling_rect.bottom() - self.tile_position_y(y_index);
        }
        // NOTREACHED(): the index is outside the tiling.
        panic!("TilingData::TileSizeY: index {y_index} is outside the tiling");
    }

    pub fn texel_extent(&self, i: i32, j: i32) -> RectF {
        let mut result = RectF::from(self.tile_bounds_with_border(i, j));
        result.inset_uniform(0.5);
        result
    }

    /// The difference between the origins of `TileBounds` and
    /// `TileBoundsWithBorder`.
    pub fn texture_offset(&self, x_index: i32, y_index: i32) -> Vector2d {
        let left = if x_index == 0 || self.num_tiles_x == 1 {
            0
        } else {
            self.border_texels
        };
        let top = if y_index == 0 || self.num_tiles_y == 1 {
            0
        } else {
            self.border_texels
        };
        Vector2d::new(left, top)
    }

    fn recompute_num_tiles(&mut self) {
        self.num_tiles_x = compute_num_tiles(
            self.max_texture_size.width(),
            self.tiling_rect.width(),
            self.border_texels,
        );
        self.num_tiles_y = compute_num_tiles(
            self.max_texture_size.height(),
            self.tiling_rect.height(),
            self.border_texels,
        );
    }

    fn recomputed(mut self) -> Self {
        self.recompute_num_tiles();
        self
    }

    /// The tile size without its borders, along x.
    fn inner_width(&self) -> i32 {
        self.max_texture_size.width() - 2 * self.border_texels
    }

    /// The tile size without its borders, along y.
    fn inner_height(&self) -> i32 {
        self.max_texture_size.height() - 2 * self.border_texels
    }

    /// `gfx::Rect(x + tiling_rect.x, y + tiling_rect.y, width, height)`.
    fn rect_at(&self, x: i32, y: i32, width: i32, height: i32) -> Rect {
        debug_assert!(x >= 0);
        debug_assert!(y >= 0);
        debug_assert!(width >= 0);
        debug_assert!(height >= 0);
        debug_assert!(x <= self.tiling_rect.width());
        debug_assert!(y <= self.tiling_rect.height());
        Rect::from_xywh(
            x + self.tiling_rect.x(),
            y + self.tiling_rect.y(),
            width,
            height,
        )
    }

    fn assert_tile(&self, i: i32, j: i32) {
        debug_assert!(i >= 0);
        debug_assert!(i < self.num_tiles_x);
        debug_assert!(j >= 0);
        debug_assert!(j < self.num_tiles_y);
    }
}

/// `TilingData::BaseIterator`: the index of the current tile. Both indices are
/// -1 once the iterator is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaseIterator {
    index_x: i32,
    index_y: i32,
}

impl Default for BaseIterator {
    fn default() -> Self {
        BaseIterator {
            index_x: -1,
            index_y: -1,
        }
    }
}

impl BaseIterator {
    /// `operator bool`.
    pub const fn is_valid(&self) -> bool {
        self.index_x != -1 && self.index_y != -1
    }

    pub const fn index_x(&self) -> i32 {
        self.index_x
    }

    pub const fn index_y(&self) -> i32 {
        self.index_y
    }

    pub const fn index(&self) -> (i32, i32) {
        (self.index_x, self.index_y)
    }

    fn done(&mut self) {
        self.index_x = -1;
        self.index_y = -1;
    }
}

/// Defines the index accessors of an iterator whose field `base` has them.
macro_rules! index_accessors {
    ($ty:ty) => {
        impl $ty {
            /// `operator bool`: true while the iterator points at a tile.
            pub const fn is_valid(&self) -> bool {
                self.base.is_valid()
            }

            pub const fn index_x(&self) -> i32 {
                self.base.index_x()
            }

            pub const fn index_y(&self) -> i32 {
                self.base.index_y()
            }

            pub const fn index(&self) -> (i32, i32) {
                self.base.index()
            }
        }
    };
}

/// `TilingData::Iterator`: the tiles whose bounds, with the border if
/// `include_borders`, intersect the consider rect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileIterator {
    base: BaseIterator,
    index_rect: IndexRect,
}

index_accessors!(TileIterator);

impl Default for TileIterator {
    fn default() -> Self {
        TileIterator {
            base: BaseIterator {
                index_x: -1,
                index_y: -1,
            },
            index_rect: NON_POSITIVE_QUADRANT_INDEX_RECT,
        }
    }
}

impl TileIterator {
    pub fn new(tiling_data: &TilingData, consider_rect: Rect, include_borders: bool) -> Self {
        let mut iterator = TileIterator::default();
        if tiling_data.num_tiles_x() <= 0 || tiling_data.num_tiles_y() <= 0 {
            iterator.base.done();
            return iterator;
        }

        let mut rect = consider_rect;
        rect.intersect(&tiling_data.tiling_rect());
        if rect.is_empty() {
            iterator.base.done();
            return iterator;
        }

        let top_left_tile;
        if include_borders {
            iterator.base.index_x = tiling_data.first_border_tile_x_index_from_src_coord(rect.x());
            iterator.base.index_y = tiling_data.first_border_tile_y_index_from_src_coord(rect.y());
            iterator.index_rect = IndexRect::new(
                iterator.base.index_x,
                tiling_data.last_border_tile_x_index_from_src_coord(rect.right() - 1),
                iterator.base.index_y,
                tiling_data.last_border_tile_y_index_from_src_coord(rect.bottom() - 1),
            );
            debug_assert!(iterator.index_rect.is_valid());
            top_left_tile =
                tiling_data.tile_bounds_with_border(iterator.base.index_x, iterator.base.index_y);
        } else {
            iterator.base.index_x = tiling_data.tile_x_index_from_src_coord(rect.x());
            iterator.base.index_y = tiling_data.tile_y_index_from_src_coord(rect.y());
            iterator.index_rect = IndexRect::new(
                iterator.base.index_x,
                tiling_data.tile_x_index_from_src_coord(rect.right() - 1),
                iterator.base.index_y,
                tiling_data.tile_y_index_from_src_coord(rect.bottom() - 1),
            );
            debug_assert!(iterator.index_rect.is_valid());
            top_left_tile = tiling_data.tile_bounds(iterator.base.index_x, iterator.base.index_y);
        }

        // Index functions always return valid indices, so explicitly check
        // for non-intersecting rects.
        if !top_left_tile.intersects(&rect) {
            iterator.base.done();
        }
        iterator
    }

    /// `operator++`.
    pub fn advance(&mut self) {
        if !self.is_valid() {
            return;
        }
        self.base.index_x += 1;
        if self.base.index_x > self.index_rect.right() {
            self.base.index_x = self.index_rect.left();
            self.base.index_y += 1;
            if self.base.index_y > self.index_rect.bottom() {
                self.base.done();
            }
        }
    }
}

/// `TilingData::BaseDifferenceIterator`: the index rects of the consider rect,
/// and of the ignore rect clamped to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaseDifferenceIterator {
    base: BaseIterator,
    consider_index_rect: IndexRect,
    ignore_index_rect: IndexRect,
}

index_accessors!(BaseDifferenceIterator);

impl Default for BaseDifferenceIterator {
    fn default() -> Self {
        BaseDifferenceIterator {
            base: BaseIterator {
                index_x: -1,
                index_y: -1,
            },
            consider_index_rect: NON_POSITIVE_QUADRANT_INDEX_RECT,
            ignore_index_rect: NON_POSITIVE_QUADRANT_INDEX_RECT,
        }
    }
}

impl BaseDifferenceIterator {
    pub fn new(tiling_data: &TilingData, consider_rect: Rect, ignore_rect: Rect) -> Self {
        let mut iterator = BaseDifferenceIterator::default();
        if tiling_data.num_tiles_x() <= 0 || tiling_data.num_tiles_y() <= 0 {
            iterator.base.done();
            return iterator;
        }

        let mut consider = consider_rect;
        consider.intersect(&tiling_data.tiling_rect());
        if consider.is_empty() {
            iterator.base.done();
            return iterator;
        }

        iterator.consider_index_rect = IndexRect::new(
            tiling_data.tile_x_index_from_src_coord(consider.x()),
            tiling_data.tile_x_index_from_src_coord(consider.right() - 1),
            tiling_data.tile_y_index_from_src_coord(consider.y()),
            tiling_data.tile_y_index_from_src_coord(consider.bottom() - 1),
        );
        debug_assert!(iterator.consider_index_rect.is_valid());

        let mut ignore = ignore_rect;
        ignore.intersect(&tiling_data.tiling_rect());
        if !ignore.is_empty() {
            iterator.ignore_index_rect = IndexRect::new(
                tiling_data.tile_x_index_from_src_coord(ignore.x()),
                tiling_data.tile_x_index_from_src_coord(ignore.right() - 1),
                tiling_data.tile_y_index_from_src_coord(ignore.y()),
                tiling_data.tile_y_index_from_src_coord(ignore.bottom() - 1),
            );
            debug_assert!(iterator.ignore_index_rect.is_valid());

            // Clamp ignore indices to consider indices.
            let consider_index_rect = iterator.consider_index_rect;
            iterator.ignore_index_rect.clamp_to(&consider_index_rect);

            // If ignore rect is invalid, reset.
            if !iterator.ignore_index_rect.is_valid() {
                iterator.ignore_index_rect = NON_POSITIVE_QUADRANT_INDEX_RECT;
            }

            if iterator.ignore_index_rect == iterator.consider_index_rect {
                iterator.consider_index_rect = NON_POSITIVE_QUADRANT_INDEX_RECT;
                iterator.base.done();
                return iterator;
            }
        }
        iterator
    }

    /// Whether the consider rect is not empty. Its indices are either all valid
    /// or all equal to -1.
    pub fn has_consider_rect(&self) -> bool {
        debug_assert!(
            self.consider_index_rect.is_in_positive_quadrant()
                || self.consider_index_rect == NON_POSITIVE_QUADRANT_INDEX_RECT
        );
        self.consider_index_rect.left() != -1
    }
}

/// `TilingData::DifferenceIterator`: the tiles whose bounds (without border)
/// intersect the consider rect, but not the ignore rect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DifferenceIterator {
    base: BaseDifferenceIterator,
}

index_accessors!(DifferenceIterator);

impl DifferenceIterator {
    pub fn new(tiling_data: &TilingData, consider_rect: Rect, ignore_rect: Rect) -> Self {
        let mut iterator = DifferenceIterator {
            base: BaseDifferenceIterator::new(tiling_data, consider_rect, ignore_rect),
        };
        if !iterator.base.has_consider_rect() {
            iterator.base.base.done();
            return iterator;
        }

        iterator.base.base.index_x = iterator.base.consider_index_rect.left();
        iterator.base.base.index_y = iterator.base.consider_index_rect.top();
        if iterator
            .base
            .ignore_index_rect
            .contains(iterator.index_x(), iterator.index_y())
        {
            iterator.advance();
        }
        iterator
    }

    /// `operator++`.
    pub fn advance(&mut self) {
        if !self.is_valid() {
            return;
        }
        let consider = self.base.consider_index_rect;
        let ignore = self.base.ignore_index_rect;
        let index = &mut self.base.base;

        index.index_x += 1;
        if ignore.contains(index.index_x, index.index_y) {
            index.index_x = ignore.right() + 1;
        }

        if index.index_x > consider.right() {
            index.index_x = consider.left();
            index.index_y += 1;
            if ignore.contains(index.index_x, index.index_y) {
                index.index_x = ignore.right() + 1;
                // If the ignore rect spans the whole consider rect horizontally,
                // then ignore_right + 1 will be out of bounds.
                if ignore.contains(index.index_x, index.index_y) || index.index_x > consider.right()
                {
                    index.index_y = ignore.bottom() + 1;
                    index.index_x = consider.left();
                }
            }
            if index.index_y > consider.bottom() {
                index.done();
            }
        }
    }
}

/// `TilingData::SpiralDifferenceIterator`: like `DifferenceIterator`, but in a
/// counterclockwise spiral around the center rect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpiralDifferenceIterator {
    base: BaseDifferenceIterator,
    spiral_iterator: SpiralIterator,
}

index_accessors!(SpiralDifferenceIterator);

impl Default for SpiralDifferenceIterator {
    fn default() -> Self {
        let mut iterator = SpiralDifferenceIterator {
            base: BaseDifferenceIterator::default(),
            spiral_iterator: SpiralIterator::default(),
        };
        iterator.base.base.done();
        iterator
    }
}

impl SpiralDifferenceIterator {
    pub fn new(
        tiling_data: &TilingData,
        consider_rect: Rect,
        ignore_rect: Rect,
        center_rect: Rect,
    ) -> Self {
        let mut iterator = SpiralDifferenceIterator {
            base: BaseDifferenceIterator::new(tiling_data, consider_rect, ignore_rect),
            spiral_iterator: SpiralIterator::default(),
        };
        if !iterator.base.has_consider_rect() {
            iterator.base.base.done();
            return iterator;
        }

        let around_index_rect = tiling_data.tile_around_index_rect(center_rect);
        debug_assert!(around_index_rect.is_valid());
        iterator.spiral_iterator = SpiralIterator::new(
            around_index_rect,
            iterator.base.consider_index_rect,
            iterator.base.ignore_index_rect,
        );
        if !iterator.spiral_iterator.is_valid() {
            iterator.base.base.done();
            return iterator;
        }

        iterator.base.base.index_x = iterator.spiral_iterator.index_x();
        iterator.base.base.index_y = iterator.spiral_iterator.index_y();
        iterator
    }

    /// `operator++`.
    pub fn advance(&mut self) {
        self.spiral_iterator.advance();
        if !self.spiral_iterator.is_valid() {
            self.base.base.done();
            return;
        }
        self.base.base.index_x = self.spiral_iterator.index_x();
        self.base.base.index_y = self.spiral_iterator.index_y();
    }
}

/// `TilingData::ReverseSpiralDifferenceIterator`: like
/// `SpiralDifferenceIterator`, but in the reverse order.
#[derive(Clone, Debug)]
pub struct ReverseSpiralDifferenceIterator {
    base: BaseDifferenceIterator,
    reverse_spiral_iterator: ReverseSpiralIterator,
}

index_accessors!(ReverseSpiralDifferenceIterator);

impl Default for ReverseSpiralDifferenceIterator {
    fn default() -> Self {
        let mut iterator = ReverseSpiralDifferenceIterator {
            base: BaseDifferenceIterator::default(),
            reverse_spiral_iterator: ReverseSpiralIterator::default(),
        };
        iterator.base.base.done();
        iterator
    }
}

impl ReverseSpiralDifferenceIterator {
    pub fn new(
        tiling_data: &TilingData,
        consider_rect: Rect,
        ignore_rect: Rect,
        center_rect: Rect,
    ) -> Self {
        let mut iterator = ReverseSpiralDifferenceIterator {
            base: BaseDifferenceIterator::new(tiling_data, consider_rect, ignore_rect),
            reverse_spiral_iterator: ReverseSpiralIterator::default(),
        };
        if !iterator.base.has_consider_rect() {
            iterator.base.base.done();
            return iterator;
        }

        let around_index_rect = tiling_data.tile_around_index_rect(center_rect);
        debug_assert!(around_index_rect.is_valid());
        iterator.reverse_spiral_iterator = ReverseSpiralIterator::new(
            around_index_rect,
            iterator.base.consider_index_rect,
            iterator.base.ignore_index_rect,
        );
        if !iterator.reverse_spiral_iterator.is_valid() {
            iterator.base.base.done();
            return iterator;
        }

        iterator.base.base.index_x = iterator.reverse_spiral_iterator.index_x();
        iterator.base.base.index_y = iterator.reverse_spiral_iterator.index_y();
        iterator
    }

    /// `operator++`.
    pub fn advance(&mut self) {
        self.reverse_spiral_iterator.advance();
        if !self.reverse_spiral_iterator.is_valid() {
            self.base.base.done();
            return;
        }
        self.base.base.index_x = self.reverse_spiral_iterator.index_x();
        self.base.base.index_y = self.reverse_spiral_iterator.index_y();
    }
}

#[cfg(test)]
mod tests;
