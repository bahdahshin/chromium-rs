// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;

type Log = Rc<RefCell<Vec<String>>>;

fn make_promise<T: ResolveParameter + 'static>(log: &Log) -> CdmCallbackPromise<T> {
    let resolve_log = Rc::clone(log);
    let reject_log = Rc::clone(log);
    CdmCallbackPromise::new(
        Box::new(move |_result: T| resolve_log.borrow_mut().push("resolved".to_owned())),
        Box::new(move |exception, system_code, message: &str| {
            reject_log
                .borrow_mut()
                .push(format!("{exception:?} {system_code} {message}"));
        }),
    )
}

#[test]
fn resolve_runs_the_resolve_callback_once() {
    let log: Log = Rc::default();
    let mut promise = make_promise::<()>(&log);
    promise.resolve(());
    drop(promise);
    assert_eq!(*log.borrow(), vec!["resolved".to_owned()]);
}

#[test]
fn reject_runs_the_reject_callback() {
    let log: Log = Rc::default();
    let mut promise = make_promise::<String>(&log);
    promise.reject(Exception::TypeError, 7, "bad input");
    drop(promise);
    assert_eq!(*log.borrow(), vec!["TypeError 7 bad input".to_owned()]);
}

#[test]
fn unsettled_promise_is_rejected_on_destruction() {
    let log: Log = Rc::default();
    let promise = make_promise::<()>(&log);
    drop(promise);
    assert_eq!(
        *log.borrow(),
        vec![format!(
            "InvalidStateError {} {}",
            SystemCode::Aborted as u32,
            REJECT_ON_DESTRUCTION_MESSAGE
        )]
    );
}
