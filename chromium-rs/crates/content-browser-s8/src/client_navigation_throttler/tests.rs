// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::Cell;
use std::rc::Rc;

use super::*;

#[test]
fn empty() {
    let _unused = ClientNavigationThrottler::new();
}

#[test]
fn basic() {
    let throttler = ClientNavigationThrottler::new();
    let foo = Rc::new(Cell::new(1));
    let foo_in_nav = Rc::clone(&foo);
    throttler.dispatch_or_schedule_navigation(Box::new(move || {
        foo_in_nav.set(foo_in_nav.get() + 1);
    }));
    assert_eq!(foo.get(), 2);
}

#[test]
fn throttles() {
    let throttler = ClientNavigationThrottler::new();
    let foo = Rc::new(Cell::new(1));
    let throttle1 = throttler.defer_navigations();
    let throttle2 = throttler.defer_navigations();
    let foo_in_nav = Rc::clone(&foo);
    throttler.dispatch_or_schedule_navigation(Box::new(move || {
        foo_in_nav.set(foo_in_nav.get() + 1);
    }));
    assert_eq!(foo.get(), 1);

    // Releasing a handle does not run the navigations while another is alive.
    drop(throttle1);
    assert_eq!(foo.get(), 1);

    drop(throttle2);
    assert_eq!(foo.get(), 2);
}

#[test]
fn order() {
    let throttler = ClientNavigationThrottler::new();
    let foo = Rc::new(Cell::new(1));
    {
        let _handle = throttler.defer_navigations();
        let first = Rc::clone(&foo);
        throttler.dispatch_or_schedule_navigation(Box::new(move || {
            first.set(first.get() + 1);
        }));
        let second = Rc::clone(&foo);
        throttler.dispatch_or_schedule_navigation(Box::new(move || {
            second.set(second.get() << 1);
        }));
        assert_eq!(foo.get(), 1);
    }
    assert_eq!(foo.get(), 4);
}

#[test]
fn handle_outliving_throttler_does_nothing() {
    let handle = {
        let throttler = ClientNavigationThrottler::new();
        throttler.defer_navigations()
    };
    // The throttler is gone. Dropping its handle must not fail.
    drop(handle);
}
