// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the instance of the Linux UI getter. The C++ file has no unit test
//! of its own.

use std::rc::Rc;

use super::*;

struct FakeGetter;

impl LinuxUiGetter for FakeGetter {
    fn get_for_window(&self, _window: Option<&dyn AuraWindow>) -> Option<&dyn LinuxUiTheme> {
        None
    }
}

#[test]
fn constructor_sets_and_destructor_clears_the_instance() {
    set_instance(None);
    assert!(instance().is_none());

    let getter: Rc<dyn LinuxUiGetter> = Rc::new(FakeGetter);
    let base = LinuxUiGetterBase::new(&getter);
    assert!(Rc::ptr_eq(
        &instance().expect("the getter is the instance"),
        &getter
    ));

    drop(base);
    assert!(instance().is_none());
}

#[test]
fn destructor_keeps_a_newer_instance() {
    set_instance(None);
    let first: Rc<dyn LinuxUiGetter> = Rc::new(FakeGetter);
    let first_base = LinuxUiGetterBase::new(&first);
    let second: Rc<dyn LinuxUiGetter> = Rc::new(FakeGetter);
    let second_base = LinuxUiGetterBase::new(&second);

    // The first getter is no longer the instance, so its destructor keeps the
    // second one.
    drop(first_base);
    assert!(Rc::ptr_eq(&instance().expect("the second getter"), &second));
    drop(second_base);
    assert!(instance().is_none());
}
