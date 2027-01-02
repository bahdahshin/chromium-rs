// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `logs_page_handler.rs`. The C++ has no unit test for it.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::Time;
use components_omnibox_s2::logger::Logger;

use crate::logs_page_handler::{LogsPage, LogsPageHandler};

/// Tag, message, source line and proto type of a message.
type Recorded = (String, String, u32, Option<String>);

/// A page that records the messages it gets.
#[derive(Default)]
struct FakePage {
    messages: RefCell<Vec<Recorded>>,
}

impl LogsPage for FakePage {
    fn on_log_message_added(
        &self,
        _event_time: Time,
        tag: String,
        _source_file: String,
        source_line: u32,
        message: String,
        proto_type: Option<String>,
        _proto_base64: Option<String>,
    ) {
        self.messages
            .borrow_mut()
            .push((tag, message, source_line, proto_type));
    }
}

#[test]
fn forwards_each_logged_message_to_the_page() {
    let page = Rc::new(FakePage::default());
    let _handler = LogsPageHandler::new(page.clone());
    Logger::get_instance().on_log_message_added(
        Time::UNIX_EPOCH,
        "tag".to_string(),
        "file.cc".to_string(),
        7,
        "hello".to_string(),
        None,
        None,
    );
    assert_eq!(
        page.messages.borrow().as_slice(),
        &[("tag".to_string(), "hello".to_string(), 7, None)]
    );
}

#[test]
fn a_dropped_handler_is_not_called() {
    let page = Rc::new(FakePage::default());
    let handler = LogsPageHandler::new(page.clone());
    drop(handler);
    Logger::get_instance().on_log_message_added(
        Time::UNIX_EPOCH,
        "tag".to_string(),
        "file.cc".to_string(),
        1,
        "ignored".to_string(),
        None,
        None,
    );
    assert!(page.messages.borrow().is_empty());
}
