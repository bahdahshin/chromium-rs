// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::Cell;
use std::collections::LinkedList;

use super::*;

#[test]
fn concat_two_vectors() {
    let v1 = vec![1, 2];
    let v2 = vec![3, 4];
    let v12 = concat(vec![part(&v1), part(&v2)]);
    let actual: Vec<i32> = v12.iter().copied().collect();
    let expected = vec![1, 2, 3, 4];
    assert_eq!(actual, expected);
}

#[test]
fn concat_vec_and_list() {
    let v1 = vec![1, 2];
    let v2: LinkedList<i32> = [3, 4].into_iter().collect();
    let v12 = concat(vec![part(&v1), part(&v2)]);
    let actual: Vec<i32> = v12.iter().copied().collect();
    let expected = vec![1, 2, 3, 4];
    assert_eq!(actual, expected);
}

#[test]
fn concat_vec_and_sequence() {
    let v1 = vec![1, 2];
    let v2 = vec![3, 4];
    let v3 = vec![5, 6];
    let v12 = concat(vec![part(&v1), part(&v2)]);
    let v123 = concat(vec![part(&v12), part(&v3)]);
    let actual: Vec<i32> = v123.iter().copied().collect();
    let expected = vec![1, 2, 3, 4, 5, 6];
    assert_eq!(actual, expected);
}

#[test]
fn concat_handles_empty_sub_sequences() {
    let empty1: Vec<i32> = Vec::new();
    let val = vec![1];
    let empty2: Vec<i32> = Vec::new();
    let seq = concat(vec![part(&empty1), part(&val), part(&empty2)]);
    let mut it = seq.begin();
    assert_eq!(it.clone().next(), Some(&1));
    assert_eq!(it.next(), Some(&1));
    assert!(it == seq.end());
}

#[test]
fn concat_handles_move_only_types() {
    let v1 = vec![Box::new(1), Box::new(2)];
    let v2 = vec![Box::new(3), Box::new(4)];
    let mut actual = Vec::new();
    let expected = vec![1, 2, 3, 4];
    for ptr in concat(vec![part(&v1), part(&v2)]).iter() {
        actual.push(**ptr);
    }
    assert_eq!(actual, expected);
}

#[test]
fn concat_can_use_moved_types() {
    let v1 = vec![Box::new(1), Box::new(2)];
    let v2 = vec![Box::new(3), Box::new(4)];
    let mut actual = Vec::new();
    let expected = vec![1, 2, 3, 4];
    // The first part owns its vector, as the moved C++ vector does.
    for ptr in concat(vec![part(v1), part(&v2)]).iter() {
        actual.push(**ptr);
    }
    assert_eq!(actual, expected);
}

#[test]
fn concat_can_use_singlets() {
    let x = Box::new(1);
    let y = Box::new(2);
    let mut actual = Vec::new();
    let expected = vec![1, 2];
    for ptr in concat(vec![part(singlet_ref(&x)), part(singlet_ref(&y))]).iter() {
        actual.push(**ptr);
    }
    assert_eq!(actual, expected);
}

#[test]
fn check_iterator_comparisons() {
    let x = vec![1, 2, 3];
    let y = vec![4, 5, 6];
    let seq = concat(vec![part(&x), part(&y)]);
    let mut it1 = seq.begin();
    let mut it2 = seq.begin();
    assert_eq!(it1, it2);
    it1.next();
    assert_ne!(it1, it2);
    it2.next();
    assert_eq!(it1, it2);
    it1.next();
    it1.next();
    assert_ne!(it1, it2);
    it2.next();
    assert_ne!(it1, it2);
    it2.next();
    assert_eq!(it1, it2);
    assert_ne!(it1, seq.end());
    it1.next();
    it1.next();
    it1.next();
    it1.next();
    assert!(it1 == seq.end());
}

#[derive(Debug)]
struct UncopyableObject {
    value: bool,
}

struct UncopyableHolder {
    objs: LinkedList<UncopyableObject>,
}

impl UncopyableHolder {
    fn new() -> Self {
        let mut objs = LinkedList::new();
        objs.push_back(UncopyableObject { value: true });
        objs.push_back(UncopyableObject { value: true });
        Self { objs }
    }

    fn iterate(&self) -> &LinkedList<UncopyableObject> {
        reference(&self.objs)
    }
}

#[test]
fn list_of_uncopyable_objects() {
    let mut objs = LinkedList::new();
    objs.push_back(UncopyableObject { value: true });
    objs.push_back(UncopyableObject { value: true });
    for obj in reference(&objs).items() {
        assert!(obj.value);
    }
    let holder = UncopyableHolder::new();
    for obj in holder.iterate().items() {
        assert!(obj.value);
    }
}

thread_local! {
    static COPY_COUNT: Cell<usize> = const { Cell::new(0) };
}

#[derive(Debug, PartialEq)]
struct CopyableNum {
    n: i32,
}

impl Clone for CopyableNum {
    fn clone(&self) -> Self {
        COPY_COUNT.with(|count| count.set(count.get() + 1));
        Self { n: self.n }
    }
}

impl CopyableNum {
    fn get(&self) -> i32 {
        self.n
    }
}

#[test]
fn concat_avoids_copies_using_views() {
    COPY_COUNT.with(|count| count.set(0));
    let v1 = vec![CopyableNum { n: 1 }, CopyableNum { n: 2 }];
    let v2 = vec![CopyableNum { n: 3 }, CopyableNum { n: 4 }];
    assert_eq!(COPY_COUNT.with(Cell::get), 0);

    // Reset the counter.
    COPY_COUNT.with(|count| count.set(0));

    let mut actual = Vec::new();
    let expected = vec![1, 2, 3, 4];
    for item in concat(vec![part(&v1), part(&v2)]).iter() {
        actual.push(item.get());
    }
    // Because `concat` took references, nothing was copied. The items are
    // the ones in the vectors.
    assert_eq!(actual, expected);
    assert_eq!(COPY_COUNT.with(Cell::get), 0);
    {
        let first = concat(vec![part(&v1), part(&v2)]);
        let first_item = first.iter().next();
        assert!(first_item.is_some_and(|item| std::ptr::eq(item, &v1[0])));
    }

    actual.clear();
    for item in concat(vec![part(v1), part(&v2)]).iter() {
        actual.push(item.get());
    }
    // Still no copies: the owned vector moved without copying its items.
    assert_eq!(actual, expected);
    assert_eq!(COPY_COUNT.with(Cell::get), 0);
}

fn get_alternating_sequence(front: bool) -> Concat<'static, i32> {
    if front {
        concat(vec![
            part(singlet(1)),
            part(empty_singlet()),
            part(singlet(2)),
            part(empty_singlet()),
        ])
    } else {
        concat(vec![
            part(empty_singlet()),
            part(singlet(1)),
            part(empty_singlet()),
            part(singlet(2)),
        ])
    }
}

#[test]
fn singlets_and_empty_alternate() {
    let x = get_alternating_sequence(true);
    let y = get_alternating_sequence(false);
    let mut x_it = x.begin();
    let mut y_it = y.begin();
    while x_it != x.end() && y_it != y.end() {
        assert_eq!(x_it.clone().next(), y_it.clone().next());
        x_it.next();
        y_it.next();
    }
    assert!(x_it == x.end());
    assert!(y_it == y.end());
}
