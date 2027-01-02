// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `safe_castable_unittest.cc`.

use super::*;

// In C++, `SingletonBase` is an abstract base without a name of its own, so it
// is not a class here. Its subclasses implement the trait directly.
struct SingletonImpl1;
crate::safe_castable_class!(SingletonImpl1);

struct SingletonImpl2;
crate::safe_castable_class!(SingletonImpl2);

struct SubClassImpl1 {
    base: SingletonImpl1,
}
crate::safe_castable_subclass!(SubClassImpl1, base);

struct SubClassImpl2 {
    base: SingletonImpl1,
}
crate::safe_castable_subclass!(SubClassImpl2, base);

struct SubClassImpl3 {
    base: SingletonImpl2,
}
crate::safe_castable_subclass!(SubClassImpl3, base);

struct SubSubClass {
    base: SubClassImpl1,
}
crate::safe_castable_subclass!(SubSubClass, base);

fn objects() -> (SubClassImpl1, SubClassImpl2, SubClassImpl3, SubSubClass) {
    (
        SubClassImpl1 {
            base: SingletonImpl1,
        },
        SubClassImpl2 {
            base: SingletonImpl1,
        },
        SubClassImpl3 {
            base: SingletonImpl2,
        },
        SubSubClass {
            base: SubClassImpl1 {
                base: SingletonImpl1,
            },
        },
    )
}

#[test]
fn subclass_is_a() {
    let (sub1, sub2, sub3, subsub) = objects();

    assert!(sub1.is_a::<SingletonImpl1>());
    assert!(!sub1.is_a::<SingletonImpl2>());
    assert!(sub1.is_a::<SubClassImpl1>());
    assert!(!sub1.is_a::<SubClassImpl2>());
    assert!(!sub1.is_a::<SubClassImpl3>());
    assert!(!sub1.is_a::<SubSubClass>());

    assert!(sub2.is_a::<SingletonImpl1>());
    assert!(!sub2.is_a::<SingletonImpl2>());
    assert!(!sub2.is_a::<SubClassImpl1>());
    assert!(sub2.is_a::<SubClassImpl2>());
    assert!(!sub2.is_a::<SubClassImpl3>());

    assert!(!sub3.is_a::<SubSubClass>());
    assert!(!sub3.is_a::<SingletonImpl1>());
    assert!(sub3.is_a::<SingletonImpl2>());
    assert!(!sub3.is_a::<SubClassImpl1>());
    assert!(!sub3.is_a::<SubClassImpl2>());
    assert!(sub3.is_a::<SubClassImpl3>());
    assert!(!sub3.is_a::<SubSubClass>());

    assert!(subsub.is_a::<SingletonImpl1>());
    assert!(!subsub.is_a::<SingletonImpl2>());
    assert!(subsub.is_a::<SubClassImpl1>());
    assert!(!subsub.is_a::<SubClassImpl2>());
    assert!(!subsub.is_a::<SubClassImpl3>());
    assert!(subsub.is_a::<SubSubClass>());
}

/// `EXPECT_EQ(&object, found)`: the found view is the given object itself.
fn same<T>(found: Option<&T>, expected: &T) -> bool {
    found.is_some_and(|found| std::ptr::eq(found, expected))
}

#[test]
fn subclass_as_a() {
    let (sub1, sub2, sub3, subsub) = objects();

    // The base views are the base objects stored in the fields. The class views
    // are the objects themselves.
    assert!(same(sub1.as_a::<SingletonImpl1>(), &sub1.base));
    assert!(sub1.as_a::<SingletonImpl2>().is_none());
    assert!(same(sub1.as_a::<SubClassImpl1>(), &sub1));
    assert!(sub1.as_a::<SubClassImpl2>().is_none());
    assert!(sub1.as_a::<SubClassImpl3>().is_none());
    assert!(sub1.as_a::<SubSubClass>().is_none());

    assert!(same(sub2.as_a::<SingletonImpl1>(), &sub2.base));
    assert!(sub2.as_a::<SingletonImpl2>().is_none());
    assert!(sub2.as_a::<SubClassImpl1>().is_none());
    assert!(same(sub2.as_a::<SubClassImpl2>(), &sub2));
    assert!(sub2.as_a::<SubClassImpl3>().is_none());

    assert!(sub3.as_a::<SubSubClass>().is_none());
    assert!(sub3.as_a::<SingletonImpl1>().is_none());
    assert!(same(sub3.as_a::<SingletonImpl2>(), &sub3.base));
    assert!(sub3.as_a::<SubClassImpl1>().is_none());
    assert!(sub3.as_a::<SubClassImpl2>().is_none());
    assert!(same(sub3.as_a::<SubClassImpl3>(), &sub3));
    assert!(sub3.as_a::<SubSubClass>().is_none());

    assert!(same(subsub.as_a::<SingletonImpl1>(), &subsub.base.base));
    assert!(subsub.as_a::<SingletonImpl2>().is_none());
    assert!(same(subsub.as_a::<SubClassImpl1>(), &subsub.base));
    assert!(subsub.as_a::<SubClassImpl2>().is_none());
    assert!(subsub.as_a::<SubClassImpl3>().is_none());
    assert!(same(subsub.as_a::<SubSubClass>(), &subsub));
}
