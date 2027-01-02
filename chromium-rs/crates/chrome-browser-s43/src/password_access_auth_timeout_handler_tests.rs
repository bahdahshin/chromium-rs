// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `password_access_auth_timeout_handler_unittest.cc`.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_password_manager_s1::common::password_manager_constants::PASSWORD_MANAGER_AUTH_VALIDITY;

use crate::password_access_auth_timeout_handler::PasswordAccessAuthTimeoutHandler;

/// A callback that counts its calls.
fn counting_callback(count: &Rc<Cell<u32>>) -> Rc<dyn Fn()> {
    let count = Rc::clone(count);
    Rc::new(move || count.set(count.get() + 1))
}

/// `PasswordAccessAuthTimeoutHandlerTest.RestartAuthTimer`.
#[test]
fn restart_auth_timer() {
    let queue = TaskQueue::default();
    let count = Rc::new(Cell::new(0));
    let mut handler = PasswordAccessAuthTimeoutHandler::new(queue.clone());
    handler.init(counting_callback(&count));

    // The callback does not run, because the timer was not started.
    handler.restart_auth_timer();
    queue.fast_forward_by(PASSWORD_MANAGER_AUTH_VALIDITY + TimeDelta::from_secs(1));
    assert_eq!(count.get(), 0);

    // The callback does not run yet, because not enough time has passed.
    handler.start_auth_timer(counting_callback(&count));
    queue.fast_forward_by(PASSWORD_MANAGER_AUTH_VALIDITY - TimeDelta::from_secs(1));
    assert_eq!(count.get(), 0);

    // The callback runs once the restarted timer expires.
    handler.restart_auth_timer();
    queue.fast_forward_by(PASSWORD_MANAGER_AUTH_VALIDITY);
    assert_eq!(count.get(), 1);
}
