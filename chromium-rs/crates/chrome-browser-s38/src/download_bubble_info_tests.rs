// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/download/download_bubble_info_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use crate::download_bubble_info::DownloadBubbleInfo;

#[derive(Default)]
struct MockObserver {
    received_messages: RefCell<Vec<String>>,
}

impl MockObserver {
    fn on_message(&self, message: String) {
        self.received_messages.borrow_mut().push(message);
    }
}

/// `TestDownloadBubbleInfo`: exposes `NotifyObservers`.
#[derive(Default)]
struct TestDownloadBubbleInfo {
    info: DownloadBubbleInfo<MockObserver>,
}

impl TestDownloadBubbleInfo {
    fn notify_observers(&self, method: impl FnMut(&MockObserver)) {
        self.info.notify_observers(method);
    }
}

// Regression test to ensure that NotifyObservers forwards parameters correctly.
#[test]
fn notify_observers_moves_rvalue() {
    let info = TestDownloadBubbleInfo::default();
    let obs1 = Rc::new(MockObserver::default());
    let obs2 = Rc::new(MockObserver::default());
    info.info.add_observer(&obs1);
    info.info.add_observer(&obs2);

    let msg = String::from("hello");
    info.notify_observers(|observer| observer.on_message(msg.clone()));

    assert_eq!(obs1.received_messages.borrow().len(), 1);
    assert_eq!(obs1.received_messages.borrow()[0], "hello");
    assert_eq!(obs2.received_messages.borrow().len(), 1);
    assert_eq!(obs2.received_messages.borrow()[0], "hello");
}
