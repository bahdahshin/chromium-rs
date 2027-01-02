// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `multidevice_internals_logs_handler.rs`. The C++ has no unit test
//! for this handler, so these check the dictionary that the page receives.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s1::log_buffer::{LogBuffer, LogMessage};
use chromeos_ash_s1::logging::LogSeverity;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{List, Value};
use content_public_s2::bindings_policy::BindingsPolicySet;
use content_public_s7::stand_ins::{RenderFrameHost, WebContentsRef, WebUIController};
use content_public_s7::web_ui::{MessageCallback, WebUI};
use content_public_s7::web_ui_message_handler::WebUIMessageHandler;
use url_s2::gurl::GURL;

use crate::multidevice_internals_logs_handler::{
    format_time_of_day_with_milliseconds, log_message_to_dictionary, MultideviceLogsHandler,
};

#[test]
fn dictionary_has_the_five_keys_of_the_page() {
    let message = LogMessage::new(
        "hello",
        Time::UNIX_EPOCH,
        "file.cc",
        12,
        LogSeverity::Warning,
    );
    let dict = log_message_to_dictionary(&message);
    assert_eq!(dict.len(), 5);
    assert_eq!(dict.get("text"), Some(&Value::from("hello")));
    assert_eq!(dict.get("file"), Some(&Value::from("file.cc")));
    assert_eq!(dict.get("line"), Some(&Value::Int(12)));
    assert_eq!(dict.get("severity"), Some(&Value::Int(1)));
    assert_eq!(dict.get("time"), Some(&Value::from("00:00:00.000")));
}

#[test]
fn time_of_day_has_milliseconds() {
    let time = Time::UNIX_EPOCH + TimeDelta::from_secs_f64(3_723.25);
    assert_eq!(format_time_of_day_with_milliseconds(time), "01:02:03.250");
}

/// A WebUI that keeps the message callbacks, and records the JavaScript calls.
#[derive(Default)]
struct FakeWebUi {
    title: Vec<u16>,
    schemes: Vec<String>,
    handlers: Vec<Box<dyn WebUIMessageHandler>>,
    callbacks: Vec<(String, MessageCallback)>,
    js_calls: Vec<(String, Vec<Value>)>,
}

impl WebUI for FakeWebUi {
    fn get_web_contents(&self) -> Option<&dyn WebContentsRef> {
        None
    }
    fn get_controller(&self) -> Option<&dyn WebUIController> {
        None
    }
    fn set_controller(&mut self, _controller: Box<dyn WebUIController>) {}
    fn get_render_frame_host(&self) -> Option<&dyn RenderFrameHost> {
        None
    }
    fn get_device_scale_factor(&self) -> f32 {
        1.0
    }
    fn get_overridden_title(&self) -> &[u16] {
        &self.title
    }
    fn override_title(&mut self, title: &[u16]) {
        self.title = title.to_vec();
    }
    fn get_bindings(&self) -> BindingsPolicySet {
        BindingsPolicySet::default()
    }
    fn set_bindings(&mut self, _bindings: BindingsPolicySet) {}
    fn get_requestable_schemes(&self) -> &[String] {
        &self.schemes
    }
    fn add_requestable_scheme(&mut self, scheme: &str) {
        self.schemes.push(scheme.to_owned());
    }
    fn add_message_handler(&mut self, handler: Box<dyn WebUIMessageHandler>) {
        self.handlers.push(handler);
    }
    fn register_message_callback(&mut self, message: &str, callback: MessageCallback) {
        self.callbacks.push((message.to_owned(), callback));
    }
    fn process_web_ui_message(&mut self, _source_url: &GURL, _message: &str, _args: List) {}
    fn can_call_javascript(&self) -> bool {
        true
    }
    fn call_javascript_function_unsafe(&mut self, function_name: &str, args: &[Value]) {
        self.js_calls
            .push((function_name.to_owned(), args.to_vec()));
    }
    fn get_handlers_for_testing(&mut self) -> &mut Vec<Box<dyn WebUIMessageHandler>> {
        &mut self.handlers
    }
}

/// The handler with its WebUI, which is kept alive by the test.
fn handler_with_web_ui() -> (MultideviceLogsHandler, Rc<RefCell<FakeWebUi>>) {
    let web_ui = Rc::new(RefCell::new(FakeWebUi::default()));
    let as_dyn: Rc<RefCell<dyn WebUI>> = web_ui.clone();
    let mut handler = MultideviceLogsHandler::new();
    handler.set_web_ui(Some(Rc::downgrade(&as_dyn)));
    handler.register_messages();
    (handler, web_ui)
}

/// The request of the page, `getMultideviceLogMessages`, answers its callback
/// id, and allows JavaScript, so that the later log messages reach the page.
/// Before this fix the answer panicked, because the allowed flag was never set.
#[test]
fn request_answers_and_later_messages_reach_the_page() {
    let (_handler, web_ui) = handler_with_web_ui();
    let callback = web_ui.borrow().callbacks[0].1.clone();
    callback(&vec![Value::from("callback-1")]);
    {
        let calls = web_ui.borrow();
        assert_eq!(calls.js_calls.len(), 1);
        assert_eq!(calls.js_calls[0].0, "cr.webUIResponse");
        assert_eq!(
            calls.js_calls[0].1,
            vec![
                Value::from("callback-1"),
                Value::Bool(true),
                Value::List(Vec::new())
            ]
        );
    }

    LogBuffer::get_instance().add_log_message(&LogMessage::new(
        "hello",
        Time::UNIX_EPOCH,
        "file.cc",
        3,
        LogSeverity::Warning,
    ));
    let calls = web_ui.borrow();
    assert_eq!(calls.js_calls.len(), 2);
    assert_eq!(calls.js_calls[1].0, "cr.webUIListenerCallback");
    assert_eq!(
        calls.js_calls[1].1[0],
        Value::from("multidevice-log-message-added")
    );
}

/// Destroying the handler stops the observation of the log buffer.
#[test]
fn dropped_handler_gets_no_more_messages() {
    let (handler, web_ui) = handler_with_web_ui();
    let callback = web_ui.borrow().callbacks[0].1.clone();
    callback(&vec![Value::from("callback-2")]);
    drop(handler);

    LogBuffer::get_instance().add_log_message(&LogMessage::new(
        "after the drop",
        Time::UNIX_EPOCH,
        "file.cc",
        4,
        LogSeverity::Warning,
    ));
    assert_eq!(web_ui.borrow().js_calls.len(), 1);
}
