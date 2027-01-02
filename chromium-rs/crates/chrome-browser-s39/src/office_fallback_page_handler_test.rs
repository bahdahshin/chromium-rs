// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `office_fallback_page_handler.rs`. The C++ has no unit test for it.

use std::cell::Cell;
use std::rc::Rc;

use crate::office_fallback_page_handler::{DialogChoice, OfficeFallbackPageHandler};

#[test]
fn close_runs_the_callback_once() {
    let calls = Rc::new(Cell::new(0));
    let seen = Rc::new(Cell::new(None));
    let handler = OfficeFallbackPageHandler::new({
        let calls = Rc::clone(&calls);
        let seen = Rc::clone(&seen);
        move |choice| {
            calls.set(calls.get() + 1);
            seen.set(Some(choice));
        }
    });
    handler.close(DialogChoice::QuickOffice);
    handler.close(DialogChoice::Cancel);
    assert_eq!(calls.get(), 1);
    assert_eq!(seen.get(), Some(DialogChoice::QuickOffice));
}
