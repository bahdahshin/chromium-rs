// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::Cell;

use super::CallbackHolder;

fn set_bool(var: &Cell<bool>) {
    debug_assert!(!var.get());
    var.set(true);
}

fn copy_var(var1: i32, var2: &Cell<i32>) {
    debug_assert_ne!(var1, var2.get());
    var2.set(var1);
}

#[test]
fn set_after_hold_closure() {
    let closure_called = Cell::new(false);
    {
        let mut cb: CallbackHolder<'_, ()> = CallbackHolder::new();
        assert!(cb.is_null());

        cb.hold_callback();

        cb.set_callback(|()| set_bool(&closure_called));
        assert!(!cb.is_null());

        cb.run_or_hold(());
        assert!(!closure_called.get());

        assert!(!cb.is_null());
        cb.run_held_callback();
        assert!(cb.is_null());
    }
    assert!(closure_called.get());
}

#[test]
fn hold_after_set_closure() {
    let closure_called = Cell::new(false);
    {
        let mut cb: CallbackHolder<'_, ()> = CallbackHolder::new();
        assert!(cb.is_null());

        cb.set_callback(|()| set_bool(&closure_called));
        assert!(!cb.is_null());

        cb.hold_callback();

        cb.run_or_hold(());
        assert!(!closure_called.get());
        assert!(!cb.is_null());
        cb.run_held_callback();
        assert!(cb.is_null());
    }
    assert!(closure_called.get());
}

#[test]
fn not_hold_closure() {
    let closure_called = Cell::new(false);
    {
        let mut cb: CallbackHolder<'_, ()> = CallbackHolder::new();
        assert!(cb.is_null());

        cb.set_callback(|()| set_bool(&closure_called));
        assert!(!cb.is_null());

        cb.run_or_hold(());
        assert!(cb.is_null());
    }
    assert!(closure_called.get());
}

#[test]
fn set_after_hold_callback() {
    let var2 = Cell::new(0);
    let var1 = 100;
    {
        let mut cb: CallbackHolder<'_, (i32, &Cell<i32>)> = CallbackHolder::new();
        assert!(cb.is_null());
        cb.hold_callback();
        cb.set_callback(|(a, b)| copy_var(a, b));
        assert!(!cb.is_null());
        cb.run_or_hold((var1, &var2));
        assert!(!cb.is_null());
        // The held call has not run yet.
        assert_ne!(var1, var2.get());
        cb.run_held_callback();
        assert!(cb.is_null());
    }
    assert_eq!(var1, var2.get());
}

#[test]
fn hold_after_set_callback() {
    let var2 = Cell::new(0);
    let var1 = 100;
    {
        let mut cb: CallbackHolder<'_, (i32, &Cell<i32>)> = CallbackHolder::new();
        assert!(cb.is_null());
        cb.set_callback(|(a, b)| copy_var(a, b));
        assert!(!cb.is_null());
        cb.hold_callback();
        cb.run_or_hold((var1, &var2));
        assert!(!cb.is_null());
        assert_ne!(var1, var2.get());
        cb.run_held_callback();
        assert!(cb.is_null());
    }
    assert_eq!(var1, var2.get());
}

#[test]
fn not_hold_callback() {
    let var2 = Cell::new(0);
    let var1 = 100;
    {
        let mut cb: CallbackHolder<'_, (i32, &Cell<i32>)> = CallbackHolder::new();
        assert!(cb.is_null());
        cb.set_callback(|(a, b)| copy_var(a, b));
        assert!(!cb.is_null());
        cb.run_or_hold((var1, &var2));
        assert!(cb.is_null());
    }
    assert_eq!(var1, var2.get());
}
