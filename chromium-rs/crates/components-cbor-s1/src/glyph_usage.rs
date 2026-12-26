// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/paint_preview/common/glyph_usage.h` and `.cc`: which
//! glyphs of a font are used, for subsetting.

use std::collections::BTreeSet;

/// `GlyphUsage`'s range of glyph ids. `first` and `last` are both 0 for an
/// empty range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlyphRange {
    first: u16,
    last: u16,
}

impl GlyphRange {
    /// `GlyphUsage::GlyphUsage()`: the empty range.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GlyphUsage::GlyphUsage(first, last)`. The C++ DCHECKs say `first` is 1
    /// and `first <= last`.
    ///
    /// # Panics
    ///
    /// If `first` is not 1 or `first` is greater than `last`, in debug builds.
    pub fn with_range(first: u16, last: u16) -> Self {
        debug_assert_eq!(first, 1);
        debug_assert!(first <= last);
        Self { first, last }
    }

    /// `GlyphUsage::ShouldSubset`.
    pub fn should_subset(&self) -> bool {
        self.first < self.last
    }

    /// `GlyphUsage::First`.
    pub fn first(&self) -> u16 {
        self.first
    }

    /// `GlyphUsage::Last`.
    pub fn last(&self) -> u16 {
        self.last
    }

    /// Whether a glyph id is accepted by `Set` and `IsSet`: subsetting is on,
    /// and the id is 0 or within the range.
    fn accepts(&self, glyph_id: u16) -> bool {
        self.should_subset() && (glyph_id == 0 || (glyph_id >= self.first && glyph_id <= self.last))
    }
}

/// `GlyphUsage`: tracks glyph usage for one font.
pub trait GlyphUsage {
    /// The range the usage is kept for.
    fn range(&self) -> GlyphRange;

    /// `Set`: marks a glyph as used. Ids outside the range are ignored.
    fn set(&mut self, glyph_id: u16);

    /// `IsSet`: whether a glyph is marked as used.
    fn is_set(&self, glyph_id: u16) -> bool;

    /// `ForEach`: calls `callback` with the id of each glyph that is set.
    fn for_each(&self, callback: &mut dyn FnMut(u16));

    /// `ShouldSubset`.
    fn should_subset(&self) -> bool {
        self.range().should_subset()
    }

    /// `First`.
    fn first(&self) -> u16 {
        self.range().first()
    }

    /// `Last`.
    fn last(&self) -> u16 {
        self.range().last()
    }
}

/// `DenseGlyphUsage`: for densely set glyphs, with one bit per glyph id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DenseGlyphUsage {
    range: GlyphRange,
    bitset: Vec<bool>,
}

impl DenseGlyphUsage {
    /// `DenseGlyphUsage()`: an empty range and no bits.
    pub fn new() -> Self {
        Self::default()
    }

    /// `DenseGlyphUsage(num_glyphs)`: glyphs 1 to `num_glyphs` are kept, and
    /// id 0 has a bit too.
    pub fn with_num_glyphs(num_glyphs: u16) -> Self {
        Self {
            range: GlyphRange::with_range(1, num_glyphs),
            bitset: vec![false; usize::from(num_glyphs) + 1],
        }
    }
}

impl GlyphUsage for DenseGlyphUsage {
    fn range(&self) -> GlyphRange {
        self.range
    }

    fn set(&mut self, glyph_id: u16) {
        if !self.range.accepts(glyph_id) {
            return;
        }
        if let Some(bit) = self.bitset.get_mut(usize::from(glyph_id)) {
            *bit = true;
        }
    }

    fn is_set(&self, glyph_id: u16) -> bool {
        if !self.range.accepts(glyph_id) {
            return false;
        }
        self.bitset
            .get(usize::from(glyph_id))
            .copied()
            .unwrap_or(false)
    }

    fn for_each(&self, callback: &mut dyn FnMut(u16)) {
        // This loop counts with a usize, where the C++ has a uint16_t.
        for (index, bit) in self.bitset.iter().enumerate() {
            if *bit {
                if let Ok(glyph_id) = u16::try_from(index) {
                    callback(glyph_id);
                }
            }
        }
    }
}

/// `SparseGlyphUsage`: for sparsely set glyphs, with the set ids kept in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SparseGlyphUsage {
    range: GlyphRange,
    glyph_ids: BTreeSet<u16>,
}

impl SparseGlyphUsage {
    /// `SparseGlyphUsage()`: an empty range and no glyphs.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SparseGlyphUsage(num_glyphs)`: glyphs 1 to `num_glyphs` are kept.
    pub fn with_num_glyphs(num_glyphs: u16) -> Self {
        Self {
            range: GlyphRange::with_range(1, num_glyphs),
            glyph_ids: BTreeSet::new(),
        }
    }
}

impl GlyphUsage for SparseGlyphUsage {
    fn range(&self) -> GlyphRange {
        self.range
    }

    fn set(&mut self, glyph_id: u16) {
        if !self.range.accepts(glyph_id) {
            return;
        }
        self.glyph_ids.insert(glyph_id);
    }

    /// Unlike `Set`, this does not check the range, as in C++.
    fn is_set(&self, glyph_id: u16) -> bool {
        self.glyph_ids.contains(&glyph_id)
    }

    fn for_each(&self, callback: &mut dyn FnMut(u16)) {
        for glyph_id in &self.glyph_ids {
            callback(*glyph_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Port of `glyph_usage_unittest.cc`.

    #[test]
    fn test_empty() {
        let mut dense = DenseGlyphUsage::new();
        assert_eq!(dense.first(), 0);
        assert_eq!(dense.last(), 0);
        assert!(!dense.should_subset());
        dense.set(0);
        assert!(!dense.is_set(0));
        dense.set(5);
        assert!(!dense.is_set(5));
        dense.set(60);
        assert!(!dense.is_set(60));
        let mut counter = 0;
        dense.for_each(&mut |_| counter += 1);
        assert_eq!(counter, 0);

        let mut sparse = SparseGlyphUsage::new();
        assert_eq!(sparse.first(), 0);
        assert_eq!(sparse.last(), 0);
        assert!(!sparse.should_subset());
        sparse.set(0);
        assert!(!sparse.is_set(0));
        sparse.set(5);
        assert!(!sparse.is_set(5));
        sparse.set(60);
        assert!(!sparse.is_set(60));
        let mut counter = 0;
        sparse.for_each(&mut |_| counter += 1);
        assert_eq!(counter, 0);
    }

    #[test]
    fn test_dense() {
        const FIRST: u16 = 1;
        const NUM_GLYPHS: u16 = 70;
        let mut dense = DenseGlyphUsage::with_num_glyphs(NUM_GLYPHS);
        assert_eq!(dense.first(), FIRST);
        assert_eq!(dense.last(), NUM_GLYPHS);
        assert!(dense.should_subset());
        // 0 should be valid even though it is before "first".
        for gid in [0, 1, 24, 70, 68, 1, 9, 8] {
            dense.set(gid);
            assert!(dense.is_set(gid));
        }
        dense.set(NUM_GLYPHS + 1);
        assert!(!dense.is_set(NUM_GLYPHS + 1));
        dense.set(NUM_GLYPHS * 2);
        assert!(!dense.is_set(NUM_GLYPHS * 2));
        let mut set_gids = Vec::new();
        dense.for_each(&mut |glyph_id| set_gids.push(glyph_id));
        set_gids.sort_unstable();
        assert_eq!(set_gids, vec![0, 1, 8, 9, 24, 68, 70]);
    }

    #[test]
    fn test_sparse() {
        const FIRST: u16 = 1;
        const NUM_GLYPHS: u16 = 70;
        let mut sparse = SparseGlyphUsage::with_num_glyphs(NUM_GLYPHS);
        assert_eq!(sparse.first(), FIRST);
        assert_eq!(sparse.last(), NUM_GLYPHS);
        assert!(sparse.should_subset());
        // 0 should be valid even though it is before "first".
        for gid in [0, 1, 24, 70, 68, 1, 9, 8] {
            sparse.set(gid);
            assert!(sparse.is_set(gid));
        }
        sparse.set(NUM_GLYPHS + 1);
        assert!(!sparse.is_set(NUM_GLYPHS + 1));
        sparse.set(NUM_GLYPHS * 2);
        assert!(!sparse.is_set(NUM_GLYPHS * 2));
        let mut set_gids = Vec::new();
        sparse.for_each(&mut |glyph_id| set_gids.push(glyph_id));
        set_gids.sort_unstable();
        assert_eq!(set_gids, vec![0, 1, 8, 9, 24, 68, 70]);
    }
}
