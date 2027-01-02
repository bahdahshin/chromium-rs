// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The heap operations of `std::make_heap`, `std::push_heap` and
//! `std::pop_heap`, as libstdc++ implements them. The order of equal elements
//! depends on the algorithm, so the same algorithm is used here.
//!
//! In C++ the algorithms move a value through a hole. Here the value stays in
//! the slice, at the position of the hole, and is moved with `swap`. Each
//! comparison is made between the same elements as in C++.

/// `std::make_heap`: arranges `v` so that `less(a, b)` puts `b` nearer the top.
pub fn make_heap<T>(v: &mut [T], mut less: impl FnMut(&T, &T) -> bool) {
    let len = v.len();
    if len < 2 {
        return;
    }
    let mut parent = (len - 2) / 2;
    loop {
        adjust_heap(v, parent, &mut less);
        if parent == 0 {
            break;
        }
        parent -= 1;
    }
}

/// `std::push_heap`: `v` is a heap except for its last element.
pub fn push_heap<T>(v: &mut [T], mut less: impl FnMut(&T, &T) -> bool) {
    let hole = v.len().saturating_sub(1);
    sift_up(v, hole, 0, &mut less);
}

/// `std::pop_heap`: moves the top element to the end and restores the heap.
pub fn pop_heap<T>(v: &mut [T], mut less: impl FnMut(&T, &T) -> bool) {
    let len = v.len();
    if len < 2 {
        return;
    }
    v.swap(0, len - 1);
    let heap = &mut v[..len - 1];
    adjust_heap(heap, 0, &mut less);
}

/// `__adjust_heap`: the value at `hole` moves down to a leaf, then up to its
/// place. `v` is the heap.
fn adjust_heap<T>(v: &mut [T], mut hole: usize, less: &mut impl FnMut(&T, &T) -> bool) {
    let len = v.len();
    if len == 0 {
        return;
    }
    let top = hole;
    let mut second = hole;
    while second < (len - 1) / 2 {
        second = 2 * (second + 1);
        if less(&v[second], &v[second - 1]) {
            second -= 1;
        }
        v.swap(hole, second);
        hole = second;
    }
    if len.is_multiple_of(2) && second == (len - 2) / 2 {
        second = 2 * (second + 1);
        v.swap(hole, second - 1);
        hole = second - 1;
    }
    sift_up(v, hole, top, less);
}

/// `__push_heap`: moves the value at `hole` up while its parent is less.
fn sift_up<T>(v: &mut [T], mut hole: usize, top: usize, less: &mut impl FnMut(&T, &T) -> bool) {
    while hole > top {
        let parent = (hole - 1) / 2;
        if !less(&v[parent], &v[hole]) {
            break;
        }
        v.swap(parent, hole);
        hole = parent;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_heap(v: &[i32]) -> bool {
        (1..v.len()).all(|i| v[(i - 1) / 2] >= v[i])
    }

    #[test]
    fn make_push_and_pop_keep_the_heap() {
        let mut v = vec![3, 9, 1, 7, 7, 2, 8, 0, 5];
        make_heap(&mut v, |a, b| a < b);
        assert!(is_heap(&v));
        let mut popped = Vec::new();
        while !v.is_empty() {
            pop_heap(&mut v, |a, b| a < b);
            popped.push(v.pop());
        }
        assert_eq!(
            popped,
            vec![
                Some(9),
                Some(8),
                Some(7),
                Some(7),
                Some(5),
                Some(3),
                Some(2),
                Some(1),
                Some(0)
            ]
        );
        v.push(4);
        push_heap(&mut v, |a, b| a < b);
        v.push(10);
        push_heap(&mut v, |a, b| a < b);
        assert_eq!(v, vec![10, 4]);
    }
}
