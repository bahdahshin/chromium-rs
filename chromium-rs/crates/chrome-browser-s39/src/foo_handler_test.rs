// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `foo_handler.rs`. The C++ has no unit test for it.

use std::cell::RefCell;

use crate::foo_handler::FooHandler;

#[test]
fn get_data_returns_the_four_tiles_in_order() {
    let answer = RefCell::new(Vec::new());
    FooHandler::new().get_data(|data| *answer.borrow_mut() = data);
    let answer = answer.into_inner();
    assert_eq!(answer.len(), 4);
    assert_eq!(answer[0].label, "item1");
    assert_eq!(answer[0].value, "foo");
    assert!(answer[0]
        .image_url
        .starts_with("https://lh4.googleusercontent.com/proxy/"));
    assert_eq!(answer[3].label, "item4");
    assert_eq!(answer[3].value, "foo");
}
