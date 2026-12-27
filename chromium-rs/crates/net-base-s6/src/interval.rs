// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/interval.h`: a half-open interval `[min, max)`.
//!
//! An interval with `min >= max` is empty. All empty intervals are equal.

use std::fmt;
use std::ops::Sub;

/// `net::Interval<T>`.
#[derive(Clone, Debug)]
pub struct Interval<T> {
    /// Inclusive lower bound.
    min: T,
    /// Exclusive upper bound.
    max: T,
}

impl<T: Default> Default for Interval<T> {
    /// `Interval()`: the empty interval with both bounds `T()`.
    fn default() -> Self {
        Self {
            min: T::default(),
            max: T::default(),
        }
    }
}

/// `std::max(a, b)`: returns `a` unless `a < b`.
fn max_of<T: PartialOrd + Clone>(a: &T, b: &T) -> T {
    if a < b {
        b.clone()
    } else {
        a.clone()
    }
}

/// `std::min(a, b)`: returns `a` unless `b < a`.
fn min_of<T: PartialOrd + Clone>(a: &T, b: &T) -> T {
    if b < a {
        b.clone()
    } else {
        a.clone()
    }
}

impl<T: PartialOrd + Clone> Interval<T> {
    /// `Interval(min, max)`: the interval `[min, max)`, empty if `min >= max`.
    pub fn new(min: T, max: T) -> Self {
        Self { min, max }
    }

    /// `min()`.
    pub fn min(&self) -> &T {
        &self.min
    }

    /// `max()`.
    pub fn max(&self) -> &T {
        &self.max
    }

    /// `SetMin(t)`.
    pub fn set_min(&mut self, t: T) {
        self.min = t;
    }

    /// `SetMax(t)`.
    pub fn set_max(&mut self, t: T) {
        self.max = t;
    }

    /// `Set(min, max)`.
    pub fn set(&mut self, min: T, max: T) {
        self.set_min(min);
        self.set_max(max);
    }

    /// `Empty()`: true if `min >= max`.
    pub fn empty(&self) -> bool {
        self.min >= self.max
    }

    /// `Clear()`: sets the interval to the empty interval `Interval()`.
    pub fn clear(&mut self)
    where
        T: Default,
    {
        *self = Self::default();
    }

    /// `CopyFrom(i)`: sets this interval to `i`.
    pub fn copy_from(&mut self, i: &Self) {
        *self = i.clone();
    }

    /// `Equals(i)`: the same as `==`.
    pub fn equals(&self, i: &Self) -> bool {
        self == i
    }

    /// `Length()`: `max - min`, or zero if the interval is empty.
    pub fn length(&self) -> T
    where
        T: Sub<Output = T>,
    {
        max_of(&self.min, &self.max) - self.min.clone()
    }

    /// `Contains(t)`: true iff `min <= t < max`.
    pub fn contains(&self, t: &T) -> bool {
        self.min <= *t && self.max > *t
    }

    /// `Contains(i)` for an interval: true iff both are non-empty and this
    /// interval includes `i`. Always false if `i` is empty.
    pub fn contains_interval(&self, i: &Self) -> bool {
        !self.empty() && !i.empty() && self.min <= i.min && self.max >= i.max
    }

    /// `Intersects(i)`: true iff both are non-empty and they overlap.
    pub fn intersects(&self, i: &Self) -> bool {
        !self.empty() && !i.empty() && self.min < i.max && self.max > i.min
    }

    /// `Intersects(i, out)`: as [`Interval::intersects`]. If they overlap and
    /// `out` is given, stores the intersection in it.
    pub fn intersects_into(&self, i: &Self, out: Option<&mut Self>) -> bool {
        if !self.intersects(i) {
            return false;
        }
        if let Some(out) = out {
            *out = Self::new(max_of(&self.min, &i.min), min_of(&self.max, &i.max));
        }
        true
    }

    /// `IntersectWith(i)`: sets this to the intersection. Returns true iff it
    /// changed. Does nothing for an empty interval.
    pub fn intersect_with(&mut self, i: &Self) -> bool {
        if self.empty() {
            return false;
        }
        let mut modified = false;
        if i.min > self.min {
            self.set_min(i.min.clone());
            modified = true;
        }
        if i.max < self.max {
            self.set_max(i.max.clone());
            modified = true;
        }
        modified
    }

    /// `SpanningUnion(i)`: sets this to the smallest interval that contains
    /// both. Returns true iff it changed.
    pub fn spanning_union(&mut self, i: &Self) -> bool {
        if i.empty() {
            return false;
        }
        if self.empty() {
            *self = i.clone();
            return true;
        }
        let mut modified = false;
        if i.min < self.min {
            self.set_min(i.min.clone());
            modified = true;
        }
        if i.max > self.max {
            self.set_max(i.max.clone());
            modified = true;
        }
        modified
    }

    /// `Difference(i, lo, hi)`: the parts of this interval that are not in `i`.
    /// If two parts remain, the one with the smaller min goes to `lo`. Unused
    /// outputs are set to the empty interval. Returns true iff the intersection
    /// is non-empty.
    pub fn difference(&self, i: &Self, lo: &mut Self, hi: &mut Self) -> bool
    where
        T: Default,
    {
        *lo = Self::default();
        *hi = Self::default();
        if self.empty() {
            return false;
        }
        if i.empty() {
            *lo = self.clone();
            return false;
        }
        if self.min < i.max && self.min >= i.min && self.max > i.max {
            // [------ this ------)
            // [------ i ------)
            //                 [-- result ---)
            *hi = Self::new(i.max.clone(), self.max.clone());
            return true;
        }
        if self.max > i.min && self.max <= i.max && self.min < i.min {
            // [------ this ------)
            //            [------ i ------)
            // [- result -)
            *lo = Self::new(self.min.clone(), i.min.clone());
            return true;
        }
        if self.min < i.min && self.max > i.max {
            // [------- this --------)
            //      [---- i ----)
            // [ R1 )           [ R2 )
            *lo = Self::new(self.min.clone(), i.min.clone());
            *hi = Self::new(i.max.clone(), self.max.clone());
            return true;
        }
        if self.min >= i.min && self.max <= i.max {
            // The intersection is this interval, so the difference is empty.
            return true;
        }
        *lo = self.clone();
        false
    }

    /// `operator<`: `a.min < b.min || (a.min == b.min && a.max > b.max)`.
    /// This is the C++ comparator, which is not a total order for empty
    /// intervals.
    pub fn less(&self, other: &Self) -> bool {
        self.min < other.min || (self.min == other.min && self.max > other.max)
    }
}

impl<T: PartialOrd + Clone> PartialEq for Interval<T> {
    /// `operator==`: all empty intervals are equal, and an empty interval is
    /// never equal to a non-empty one.
    fn eq(&self, other: &Self) -> bool {
        let ae = self.empty();
        let be = other.empty();
        if ae && be {
            return true;
        }
        if ae != be {
            return false;
        }
        self.min == other.min && self.max == other.max
    }
}

impl<T: fmt::Display> fmt::Display for Interval<T> {
    /// `operator<<`: writes `[min, max)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}, {})", self.min, self.max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type I = Interval<i32>;

    #[test]
    fn default_is_empty() {
        let i = I::default();
        assert!(i.empty());
        assert_eq!(*i.min(), 0);
        assert_eq!(*i.max(), 0);
    }

    #[test]
    fn clear_and_copy_from() {
        let mut i = I::new(1, 5);
        i.copy_from(&I::new(2, 3));
        assert_eq!(i, I::new(2, 3));
        i.clear();
        assert!(i.empty());
        assert_eq!(*i.min(), 0);
        assert_eq!(*i.max(), 0);
    }

    #[test]
    fn length_is_zero_when_empty() {
        assert_eq!(I::new(5, 3).length(), 0);
        assert_eq!(I::new(2, 9).length(), 7);
    }

    #[test]
    fn contains_is_half_open() {
        let i = I::new(1, 4);
        assert!(i.contains(&1));
        assert!(i.contains(&3));
        assert!(!i.contains(&4));
        assert!(!i.contains(&0));
    }

    #[test]
    fn contains_interval_needs_non_empty_inputs() {
        let big = I::new(0, 10);
        assert!(big.contains_interval(&I::new(2, 5)));
        assert!(!big.contains_interval(&I::new(5, 5)));
        assert!(!I::new(5, 5).contains_interval(&I::new(5, 5)));
    }

    #[test]
    fn intersects_and_intersection() {
        let a = I::new(0, 5);
        let b = I::new(3, 9);
        assert!(a.intersects(&b));
        let mut out = I::default();
        assert!(a.intersects_into(&b, Some(&mut out)));
        assert_eq!(out, I::new(3, 5));
        // Touching intervals do not intersect.
        assert!(!a.intersects(&I::new(5, 7)));
        let mut untouched = I::new(9, 9);
        assert!(!a.intersects_into(&I::new(5, 7), Some(&mut untouched)));
        assert_eq!(untouched, I::new(9, 9));
    }

    #[test]
    fn intersect_with_reports_change() {
        let mut a = I::new(0, 10);
        assert!(a.intersect_with(&I::new(2, 20)));
        assert_eq!(a, I::new(2, 10));
        assert!(!a.intersect_with(&I::new(0, 20)));
        let mut empty = I::new(4, 4);
        assert!(!empty.intersect_with(&I::new(0, 20)));
    }

    #[test]
    fn spanning_union_covers_both() {
        let mut a = I::new(2, 4);
        assert!(a.spanning_union(&I::new(0, 3)));
        assert_eq!(a, I::new(0, 4));
        assert!(!a.spanning_union(&I::new(1, 2)));
        assert!(!a.spanning_union(&I::new(7, 7)));
        let mut e = I::new(7, 7);
        assert!(e.spanning_union(&I::new(1, 2)));
        assert_eq!(e, I::new(1, 2));
    }

    #[test]
    fn difference_cases() {
        let mut lo = I::default();
        let mut hi = I::default();
        // Cut from the right.
        assert!(I::new(0, 10).difference(&I::new(5, 20), &mut lo, &mut hi));
        assert_eq!(lo, I::new(0, 5));
        assert!(hi.empty());
        // Cut from the left.
        assert!(I::new(5, 10).difference(&I::new(0, 7), &mut lo, &mut hi));
        assert!(lo.empty());
        assert_eq!(hi, I::new(7, 10));
        // Two pieces.
        assert!(I::new(0, 10).difference(&I::new(3, 6), &mut lo, &mut hi));
        assert_eq!(lo, I::new(0, 3));
        assert_eq!(hi, I::new(6, 10));
        // Fully covered.
        assert!(I::new(3, 4).difference(&I::new(0, 10), &mut lo, &mut hi));
        assert!(lo.empty() && hi.empty());
        // No intersection: lo is this interval.
        assert!(!I::new(0, 2).difference(&I::new(5, 9), &mut lo, &mut hi));
        assert_eq!(lo, I::new(0, 2));
        // Empty other: lo is this interval, and the result is false.
        assert!(!I::new(0, 2).difference(&I::new(5, 5), &mut lo, &mut hi));
        assert_eq!(lo, I::new(0, 2));
        // Empty this: everything empty, false.
        assert!(!I::new(4, 4).difference(&I::new(0, 9), &mut lo, &mut hi));
        assert!(lo.empty() && hi.empty());
    }

    #[test]
    fn all_empty_intervals_are_equal() {
        assert_eq!(I::new(5, 5), I::new(9, 1));
        assert_ne!(I::new(5, 5), I::new(0, 1));
    }

    #[test]
    fn less_compares_min_then_max_descending() {
        assert!(I::new(0, 9).less(&I::new(1, 2)));
        assert!(I::new(0, 9).less(&I::new(0, 3)));
        assert!(!I::new(0, 3).less(&I::new(0, 9)));
    }

    #[test]
    fn display_writes_half_open_form() {
        assert_eq!(I::new(1, 3).to_string(), "[1, 3)");
    }
}
