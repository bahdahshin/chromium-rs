// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/solid_color_pool_base.{h,cc}`.
//!
//! The C++ pool hands out DComp content (`IUnknown*`) that is filled with a
//! solid colour. The bookkeeping is platform-neutral, so it is ported here
//! over a generic payload `P`. The C++ subclass supplies the payload and the
//! fill, which is the [`SolidColorFiller`] trait. The DComp device and the
//! surface types are the caller's, and only appear in `P` and in the filler.

use third_party_api::skia::Color4f;
use ui_gl_s1::dc_commit_error::CommitError;

/// The size of the surface in each entry (`kSolidColorSurfaceSize`). Any
/// non-empty size works, so 1x1 is the most efficient.
pub const SOLID_COLOR_SURFACE_SIZE: (i32, i32) = (1, 1);

/// Maximum number of entries (in use and free) the pool keeps across frames
/// (`SolidColorPoolBase::kMaxEntriesToRetain`).
pub const MAX_ENTRIES_TO_RETAIN: usize = 12;

/// One pool entry: the payload, which is what the C++ `GetContent()` returns,
/// and the colour the entry was last filled with.
#[derive(Debug)]
pub struct Entry<P> {
    /// The colour this entry was last successfully filled with, or `None` if
    /// it was never filled or the last fill attempt failed.
    color: Option<Color4f>,
    payload: P,
}

impl<P> Entry<P> {
    /// Creates an entry that has no colour yet.
    pub fn new(payload: P) -> Self {
        Self {
            color: None,
            payload,
        }
    }

    /// The colour this entry was last successfully filled with.
    pub fn color(&self) -> Option<Color4f> {
        self.color
    }

    /// The DComp content of the entry (`GetContent()`). It is stable for the
    /// lifetime of the entry.
    pub fn content(&self) -> &P {
        &self.payload
    }

    /// Mutable access to the payload, for the filler.
    pub fn content_mut(&mut self) -> &mut P {
        &mut self.payload
    }
}

/// The part of `SolidColorPoolBase` that subclasses override.
pub trait SolidColorFiller<P> {
    /// Fills an entry with `color` (`FillEntry`).
    ///
    /// With `Some(entry)`, the entry is refilled in place, and `Ok(None)` is
    /// returned. With `None`, a new payload is created and returned as
    /// `Ok(Some(payload))`. On failure, the entry must not be left partially
    /// filled.
    fn fill_entry(
        &mut self,
        entry: Option<&mut P>,
        color: Color4f,
    ) -> Result<Option<P>, CommitError>;

    /// Submits any pending fills before the commit (`FlushPendingFillsBeforeCommit`).
    /// The base class does nothing.
    fn flush_pending_fills_before_commit(&mut self) -> Result<(), CommitError> {
        Ok(())
    }
}

/// Pool of solid-colour entries (`SolidColorPoolBase`).
///
/// The `entries` vector has `num_used_this_frame` used entries first, then the
/// free entries.
#[derive(Debug)]
pub struct SolidColorPoolBase<P, F> {
    filler: F,
    /// Number of `get_solid_color_content` calls since the last trim.
    num_requested_since_trim: i32,
    /// Number of entries that were refilled since the last trim.
    num_recolored_since_trim: i32,
    /// Index that splits the entries into those used this frame and the free
    /// ones.
    num_used_this_frame: usize,
    entries: Vec<Entry<P>>,
}

impl<P, F: SolidColorFiller<P>> SolidColorPoolBase<P, F> {
    /// Creates an empty pool that fills entries with `filler`.
    pub fn new(filler: F) -> Self {
        Self {
            filler,
            num_requested_since_trim: 0,
            num_recolored_since_trim: 0,
            num_used_this_frame: 0,
            entries: Vec::new(),
        }
    }

    /// The filler, for the subclass state.
    pub fn filler(&self) -> &F {
        &self.filler
    }

    /// Mutable access to the filler.
    pub fn filler_mut(&mut self) -> &mut F {
        &mut self.filler
    }

    /// The entries: used this frame first, then free.
    pub fn entries(&self) -> &[Entry<P>] {
        &self.entries
    }

    /// Number of used-this-frame entries.
    pub fn num_used_this_frame(&self) -> usize {
        self.num_used_this_frame
    }

    /// Number of `get_solid_color_content` calls since the last trim.
    pub fn num_requested_since_trim(&self) -> i32 {
        self.num_requested_since_trim
    }

    /// Number of entries refilled since the last trim.
    pub fn num_recolored_since_trim(&self) -> i32 {
        self.num_recolored_since_trim
    }

    /// Returns the content filled with `color` (`GetSolidColorContent`).
    ///
    /// An entry that already has `color` is shared. If it is in the free part,
    /// it becomes used this frame. Otherwise a free entry is refilled, or a new
    /// one is made. On failure the pool is unchanged, except that a refilled
    /// entry loses its colour.
    ///
    /// # Panics
    ///
    /// Panics if the filler returns `Ok(None)` for a new entry. The C++ code
    /// `CHECK`s that case.
    pub fn get_solid_color_content(&mut self, color: Color4f) -> Result<&P, CommitError> {
        self.num_requested_since_trim += 1;

        let first_unused = self.num_used_this_frame;

        // Look for an entry that is already filled with `color`.
        if let Some(found) = self
            .entries
            .iter()
            .position(|entry| entry.color == Some(color))
        {
            if found >= first_unused {
                // The entry is in the free part, so make it used this frame.
                self.entries.swap(first_unused, found);
                self.num_used_this_frame += 1;
                return Ok(self.entries[first_unused].content());
            }
            // Another overlay in this frame already uses it, so share it.
            return Ok(self.entries[found].content());
        }

        // No entry has `color`, so fill one.
        // Reuse path: refill a free entry in place. Its cached colour is
        // cleared first, so a failed fill cannot leave a stale cache hit.
        // Fresh path: the new payload joins the pool only after the fill
        // succeeds, so a failure leaves the pool as it was.
        let index = if first_unused < self.entries.len() {
            self.entries[first_unused].color = None;
            let filled = self
                .filler
                .fill_entry(Some(&mut self.entries[first_unused].payload), color)?;
            debug_assert!(filled.is_none());
            self.entries[first_unused].color = Some(color);
            first_unused
        } else {
            let fresh = self.filler.fill_entry(None, color)?;
            let Some(payload) = fresh else {
                panic!("SolidColorFiller::fill_entry must create an entry when given none");
            };
            let mut entry = Entry::new(payload);
            entry.color = Some(color);
            self.entries.push(entry);
            self.entries.len() - 1
        };

        self.num_used_this_frame += 1;
        self.num_recolored_since_trim += 1;
        Ok(self.entries[index].content())
    }

    /// Submits pending fills (`FlushPendingFillsBeforeCommit`).
    pub fn flush_pending_fills_before_commit(&mut self) -> Result<(), CommitError> {
        self.filler.flush_pending_fills_before_commit()
    }

    /// Trims the pool after a commit (`TrimAfterCommit`).
    ///
    /// Keeps up to [`MAX_ENTRIES_TO_RETAIN`] entries, or all the entries used
    /// this frame if there are more, then resets the per-frame counters. The
    /// C++ `DVLOG` statistics are not logged.
    pub fn trim_after_commit(&mut self) {
        let num_tracked = self.entries.len();
        let trim_target = self
            .num_used_this_frame
            .max(MAX_ENTRIES_TO_RETAIN)
            .min(num_tracked);
        self.entries.truncate(trim_target);

        self.num_used_this_frame = 0;
        self.num_requested_since_trim = 0;
        self.num_recolored_since_trim = 0;
    }

    /// Number of entries currently tracked (`GetNumEntriesForTesting`).
    ///
    /// # Panics
    ///
    /// Panics if `is_test` is false. The C++ guards this with `CHECK_IS_TEST()`.
    pub fn get_num_entries_for_testing(&self, is_test: bool) -> usize {
        assert!(is_test, "get_num_entries_for_testing is for tests only");
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color4f = Color4f {
        r: 1.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    const BLUE: Color4f = Color4f {
        r: 0.0,
        g: 0.0,
        b: 1.0,
        a: 1.0,
    };

    /// Fills entries with a fresh id, like the C++ FakeEntry. The id stands in
    /// for the content pointer, which the C++ test compares.
    #[derive(Debug, Default)]
    struct FakeFiller {
        fill_call_count: usize,
        fail_next: Option<CommitError>,
        next_id: usize,
    }

    impl SolidColorFiller<usize> for FakeFiller {
        fn fill_entry(
            &mut self,
            entry: Option<&mut usize>,
            _color: Color4f,
        ) -> Result<Option<usize>, CommitError> {
            self.fill_call_count += 1;
            if let Some(error) = self.fail_next.take() {
                return Err(error);
            }
            match entry {
                Some(_) => Ok(None),
                None => {
                    self.next_id += 1;
                    Ok(Some(self.next_id))
                }
            }
        }
    }

    type FakePool = SolidColorPoolBase<usize, FakeFiller>;

    fn new_pool() -> FakePool {
        SolidColorPoolBase::new(FakeFiller::default())
    }

    fn content(pool: &mut FakePool, color: Color4f) -> Option<usize> {
        pool.get_solid_color_content(color).ok().copied()
    }

    fn end_frame(pool: &mut FakePool) {
        assert_eq!(pool.flush_pending_fills_before_commit(), Ok(()));
        pool.trim_after_commit();
    }

    fn fail_next(pool: &mut FakePool) {
        pool.filler_mut().fail_next = Some(CommitError::default());
    }

    fn fill_calls(pool: &FakePool) -> usize {
        pool.filler().fill_call_count
    }

    // Fill a fresh entry, happy path.
    #[test]
    fn fresh_entry_allocates_and_fills() {
        let mut pool = new_pool();
        assert!(content(&mut pool, RED).is_some());
        assert_eq!(fill_calls(&pool), 1);
        assert_eq!(pool.get_num_entries_for_testing(true), 1);
    }

    // Same colour requested twice in one frame: one fill, same content.
    #[test]
    fn cache_hit_same_frame() {
        let mut pool = new_pool();
        let first = content(&mut pool, RED);
        let second = content(&mut pool, RED);
        assert_eq!(first, second);
        assert_eq!(fill_calls(&pool), 1);
        assert_eq!(pool.get_num_entries_for_testing(true), 1);
    }

    // The cached entry survives the trim and is reused on the next frame.
    #[test]
    fn cache_hit_across_frames() {
        let mut pool = new_pool();
        let first = content(&mut pool, RED);
        end_frame(&mut pool);
        let second = content(&mut pool, RED);
        assert_eq!(first, second);
        assert_eq!(fill_calls(&pool), 1);
        assert_eq!(pool.get_num_entries_for_testing(true), 1);
    }

    // The entry is reused for a new colour and keeps its content.
    #[test]
    fn reuse_entry_refills_with_new_color() {
        let mut pool = new_pool();
        let red = content(&mut pool, RED);
        end_frame(&mut pool);
        let blue = content(&mut pool, BLUE);
        assert_eq!(red, blue, "reuse path must keep the same slot and content");
        assert_eq!(fill_calls(&pool), 2);
        assert_eq!(pool.get_num_entries_for_testing(true), 1);
    }

    // A failure on the fresh path does not publish a partial entry.
    #[test]
    fn fresh_entry_failure_leaves_pool_empty() {
        let mut pool = new_pool();
        fail_next(&mut pool);
        assert_eq!(content(&mut pool, RED), None);
        assert_eq!(pool.get_num_entries_for_testing(true), 0);
    }

    // A failure on the reuse path invalidates the cached colour.
    #[test]
    fn reuse_entry_failure_invalidates_color_cache() {
        let mut pool = new_pool();
        content(&mut pool, RED);
        end_frame(&mut pool);
        fail_next(&mut pool);
        assert_eq!(content(&mut pool, BLUE), None);
        end_frame(&mut pool);

        // The failed entry stays in the pool, with no cached colour.
        assert_eq!(pool.get_num_entries_for_testing(true), 1);
        assert_eq!(pool.entries()[0].color(), None);

        // A later red request refills the entry, instead of a stale cache hit.
        content(&mut pool, RED);
        assert_eq!(fill_calls(&pool), 3);
        assert_eq!(pool.get_num_entries_for_testing(true), 1);
    }

    // Two colours in one frame give two filled entries.
    #[test]
    fn multiple_colors_in_one_frame() {
        let mut pool = new_pool();
        let red = content(&mut pool, RED);
        let blue = content(&mut pool, BLUE);
        assert_ne!(red, blue);
        assert_eq!(fill_calls(&pool), 2);
        assert_eq!(pool.get_num_entries_for_testing(true), 2);
    }

    // Trim keeps MAX_ENTRIES_TO_RETAIN entries, and drops the rest.
    #[test]
    fn trim_keeps_up_to_retain_cap() {
        let mut pool = new_pool();
        for index in 0..(MAX_ENTRIES_TO_RETAIN + 3) {
            let color = Color4f {
                r: index as f32,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            };
            content(&mut pool, color);
        }
        // All entries were used this frame, so the cap is ignored.
        end_frame(&mut pool);
        assert_eq!(
            pool.get_num_entries_for_testing(true),
            MAX_ENTRIES_TO_RETAIN + 3
        );

        // On a frame with no requests, only the cap is kept.
        end_frame(&mut pool);
        assert_eq!(
            pool.get_num_entries_for_testing(true),
            MAX_ENTRIES_TO_RETAIN
        );
        assert_eq!(pool.num_used_this_frame(), 0);
        assert_eq!(pool.num_requested_since_trim(), 0);
        assert_eq!(pool.num_recolored_since_trim(), 0);
    }
}
