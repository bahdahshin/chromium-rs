// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/interval_test.cc`: the five `TEST_F` cases of
//! `IntervalTest`, with the same inputs and expected values.

use crate::interval::Interval;
use chromium_base::time::TimeDelta;

type I32 = Interval<i32>;
type I64 = Interval<i64>;

/// `IntervalTest::TestIntersect`. Tries `i1.IntersectWith(i2)` and then
/// `i2.IntersectWith(i1)`. The first changes `i1` iff `changes_i1`, the second
/// changes `i2` iff `changes_i2`, and both results equal `result`.
fn test_intersect(i1: &I64, i2: &I64, changes_i1: bool, changes_i2: bool, result: &I64) {
    let mut i = i1.clone();
    assert!(i.intersect_with(i2) == changes_i1 && i.equals(result));
    let mut i = i2.clone();
    assert!(i.intersect_with(i1) == changes_i2 && i.equals(result));
}

#[test]
fn constructors_copy_and_clear() {
    let mut empty = I32::default();
    assert!(empty.empty());

    let d2 = I32::new(0, 100);
    assert_eq!(*d2.min(), 0);
    assert_eq!(*d2.max(), 100);
    assert_eq!(I32::new(0, 100), d2);
    assert_ne!(I32::new(0, 99), d2);

    empty.copy_from(&d2);
    assert_eq!(*d2.min(), 0);
    assert_eq!(*d2.max(), 100);
    assert!(empty.equals(&d2));
    assert_eq!(empty, d2);
    assert!(d2.equals(&empty));
    assert_eq!(d2, empty);

    let max_less_than_min = I32::new(40, 20);
    assert!(max_less_than_min.empty());
    assert_eq!(*max_less_than_min.min(), 40);
    assert_eq!(*max_less_than_min.max(), 20);

    let mut d3 = I32::new(10, 20);
    d3.clear();
    assert!(d3.empty());
}

#[test]
fn getters_setters() {
    let mut d1 = I32::new(100, 200);

    // SetMin:
    d1.set_min(30);
    assert_eq!(*d1.min(), 30);
    assert_eq!(*d1.max(), 200);

    // SetMax:
    d1.set_max(220);
    assert_eq!(*d1.min(), 30);
    assert_eq!(*d1.max(), 220);

    // Set:
    d1.clear();
    d1.set(30, 220);
    assert_eq!(*d1.min(), 30);
    assert_eq!(*d1.max(), 220);

    // SpanningUnion:
    let mut d2 = I32::default();
    assert!(!d1.spanning_union(&d2));
    assert_eq!(*d1.min(), 30);
    assert_eq!(*d1.max(), 220);

    assert!(d2.spanning_union(&d1));
    assert_eq!(*d2.min(), 30);
    assert_eq!(*d2.max(), 220);

    d2.set_min(40);
    d2.set_max(100);
    assert!(!d1.spanning_union(&d2));
    assert_eq!(*d1.min(), 30);
    assert_eq!(*d1.max(), 220);

    d2.set_min(20);
    d2.set_max(100);
    assert!(d1.spanning_union(&d2));
    assert_eq!(*d1.min(), 20);
    assert_eq!(*d1.max(), 220);

    d2.set_min(50);
    d2.set_max(300);
    assert!(d1.spanning_union(&d2));
    assert_eq!(*d1.min(), 20);
    assert_eq!(*d1.max(), 300);

    d2.set_min(0);
    d2.set_max(500);
    assert!(d1.spanning_union(&d2));
    assert_eq!(*d1.min(), 0);
    assert_eq!(*d1.max(), 500);

    d2.set_min(100);
    d2.set_max(0);
    assert!(!d1.spanning_union(&d2));
    assert_eq!(*d1.min(), 0);
    assert_eq!(*d1.max(), 500);
    assert!(d2.spanning_union(&d1));
    assert_eq!(*d2.min(), 0);
    assert_eq!(*d2.max(), 500);
}

#[test]
fn covering_ops() {
    let empty = I64::default();
    let d = I64::new(100, 200);
    let d1 = I64::new(0, 50);
    let d2 = I64::new(50, 110);
    let d3 = I64::new(110, 180);
    let d4 = I64::new(180, 220);
    let d5 = I64::new(220, 300);
    let d6 = I64::new(100, 150);
    let d7 = I64::new(150, 200);
    let d8 = I64::new(0, 300);

    // Intersection:
    assert!(d.intersects(&d));
    assert!(!empty.intersects(&d) && !d.intersects(&empty));
    assert!(!d.intersects(&d1) && !d1.intersects(&d));
    assert!(d.intersects(&d2) && d2.intersects(&d));
    assert!(d.intersects(&d3) && d3.intersects(&d));
    assert!(d.intersects(&d4) && d4.intersects(&d));
    assert!(!d.intersects(&d5) && !d5.intersects(&d));
    assert!(d.intersects(&d6) && d6.intersects(&d));
    assert!(d.intersects(&d7) && d7.intersects(&d));
    assert!(d.intersects(&d8) && d8.intersects(&d));

    let mut i = I64::default();
    assert!(d.intersects_into(&d, Some(&mut i)) && d.equals(&i));
    assert!(!empty.intersects_into(&d, None) && !d.intersects_into(&empty, None));
    assert!(!d.intersects_into(&d1, None) && !d1.intersects_into(&d, None));
    assert!(d.intersects_into(&d2, Some(&mut i)) && i.equals(&I64::new(100, 110)));
    assert!(d2.intersects_into(&d, Some(&mut i)) && i.equals(&I64::new(100, 110)));
    assert!(d.intersects_into(&d3, Some(&mut i)) && i.equals(&d3));
    assert!(d3.intersects_into(&d, Some(&mut i)) && i.equals(&d3));
    assert!(d.intersects_into(&d4, Some(&mut i)) && i.equals(&I64::new(180, 200)));
    assert!(d4.intersects_into(&d, Some(&mut i)) && i.equals(&I64::new(180, 200)));
    assert!(!d.intersects_into(&d5, None) && !d5.intersects_into(&d, None));
    assert!(d.intersects_into(&d6, Some(&mut i)) && i.equals(&d6));
    assert!(d6.intersects_into(&d, Some(&mut i)) && i.equals(&d6));
    assert!(d.intersects_into(&d7, Some(&mut i)) && i.equals(&d7));
    assert!(d7.intersects_into(&d, Some(&mut i)) && i.equals(&d7));
    assert!(d.intersects_into(&d8, Some(&mut i)) && i.equals(&d));
    assert!(d8.intersects_into(&d, Some(&mut i)) && i.equals(&d));

    // IntersectWith(): arguments are (i1, i2, changes_i1, changes_i2, result).
    test_intersect(&empty, &d, false, true, &empty);
    test_intersect(&d, &d1, true, true, &empty);
    test_intersect(&d1, &d2, true, true, &empty);
    test_intersect(&d, &d2, true, true, &I64::new(100, 110));
    test_intersect(&d8, &d, true, false, &d);
    test_intersect(&d8, &d1, true, false, &d1);
    test_intersect(&d8, &d5, true, false, &d5);

    // Contains:
    assert!(!empty.contains_interval(&d) && !d.contains_interval(&empty));
    assert!(d.contains_interval(&d));
    assert!(!d.contains_interval(&d1) && !d1.contains_interval(&d));
    assert!(!d.contains_interval(&d2) && !d2.contains_interval(&d));
    assert!(d.contains_interval(&d3) && !d3.contains_interval(&d));
    assert!(!d.contains_interval(&d4) && !d4.contains_interval(&d));
    assert!(!d.contains_interval(&d5) && !d5.contains_interval(&d));
    assert!(d.contains_interval(&d6) && !d6.contains_interval(&d));
    assert!(d.contains_interval(&d7) && !d7.contains_interval(&d));
    assert!(!d.contains_interval(&d8) && d8.contains_interval(&d));

    assert!(d.contains(&100));
    assert!(!d.contains(&200));
    assert!(d.contains(&150));
    assert!(!d.contains(&99));
    assert!(!d.contains(&201));

    // Difference:
    let mut lo = I64::default();
    let mut hi = I64::default();

    assert!(d.difference(&d2, &mut lo, &mut hi));
    assert!(lo.empty());
    assert_eq!(*hi.min(), 110);
    assert_eq!(*hi.max(), 200);

    assert!(d.difference(&d3, &mut lo, &mut hi));
    assert_eq!(*lo.min(), 100);
    assert_eq!(*lo.max(), 110);
    assert_eq!(*hi.min(), 180);
    assert_eq!(*hi.max(), 200);

    assert!(d.difference(&d4, &mut lo, &mut hi));
    assert_eq!(*lo.min(), 100);
    assert_eq!(*lo.max(), 180);
    assert!(hi.empty());

    assert!(!d.difference(&d5, &mut lo, &mut hi));
    assert_eq!(*lo.min(), 100);
    assert_eq!(*lo.max(), 200);
    assert!(hi.empty());

    assert!(d.difference(&d6, &mut lo, &mut hi));
    assert!(lo.empty());
    assert_eq!(*hi.min(), 150);
    assert_eq!(*hi.max(), 200);

    assert!(d.difference(&d7, &mut lo, &mut hi));
    assert_eq!(*lo.min(), 100);
    assert_eq!(*lo.max(), 150);
    assert!(hi.empty());

    assert!(d.difference(&d8, &mut lo, &mut hi));
    assert!(lo.empty());
    assert!(hi.empty());
}

#[test]
fn length() {
    let empty1 = I32::default();
    let empty2 = I32::new(1, 1);
    let empty3 = I32::new(1, 0);
    let empty4 = Interval::new(TimeDelta::from_secs(1), TimeDelta::default());
    let d1 = I32::new(1, 2);
    let d2 = I32::new(0, 50);
    let d3 = Interval::new(TimeDelta::default(), TimeDelta::from_secs(1));
    let d4 = Interval::new(TimeDelta::from_hours(1), TimeDelta::from_minutes(90));

    assert_eq!(empty1.length(), 0);
    assert_eq!(empty2.length(), 0);
    assert_eq!(empty3.length(), 0);
    assert_eq!(empty4.length(), TimeDelta::default());
    assert_eq!(d1.length(), 1);
    assert_eq!(d2.length(), 50);
    assert_eq!(d3.length(), TimeDelta::from_secs(1));
    assert_eq!(d4.length(), TimeDelta::from_minutes(30));
}

#[test]
fn interval_of_type_with_no_operator_minus() {
    // Interval<T> works for a T without operator-(). Only length() needs it.
    let d1 = Interval::new(String::from("a"), String::from("b"));
    let d2 = Interval::new((1, 2), (4, 3));
    assert_eq!(d1.min().as_str(), "a");
    assert_eq!(d1.max().as_str(), "b");
    assert_eq!(*d2.min(), (1, 2));
    assert_eq!(*d2.max(), (4, 3));
}
