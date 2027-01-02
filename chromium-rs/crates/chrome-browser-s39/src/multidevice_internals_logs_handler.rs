// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/multidevice_internals/multidevice_internals_logs_handler.{h,cc}`.
//!
//! The handler is a [`WebUIMessageHandler`]. It observes the multidevice log
//! buffer while JavaScript is allowed, as `base::ScopedObservation` does. The
//! buffer calls the observer, which holds only a `Weak` reference to the shared
//! core, so the observer does not keep the handler alive.
//!
//! Difference: `base::TimeFormatTimeOfDayWithMilliseconds` formats the time in
//! local time. `chromium-base` has no local time zone, so the time of day here
//! is in UTC, with milliseconds.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s1::log_buffer::{LogBuffer, LogBufferObserver, LogMessage};
use chromium_base::time::Time;
use chromium_base::value::{Dict, List, Value};
use content_public_s7::web_ui::WebUI;
use content_public_s7::web_ui_message_handler::{WebUIMessageHandler, WebUIMessageHandlerState};

// The keys of the dictionary that is sent to the page.
const LOG_MESSAGE_TEXT_KEY: &str = "text";
const LOG_MESSAGE_TIME_KEY: &str = "time";
const LOG_MESSAGE_FILE_KEY: &str = "file";
const LOG_MESSAGE_LINE_KEY: &str = "line";
const LOG_MESSAGE_SEVERITY_KEY: &str = "severity";

/// `LogMessageToDictionary`.
pub(crate) fn log_message_to_dictionary(log_message: &LogMessage) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        LOG_MESSAGE_TEXT_KEY.to_string(),
        Value::from(log_message.text.as_str()),
    );
    dict.insert(
        LOG_MESSAGE_TIME_KEY.to_string(),
        Value::from(format_time_of_day_with_milliseconds(log_message.time)),
    );
    dict.insert(
        LOG_MESSAGE_FILE_KEY.to_string(),
        Value::from(log_message.file.as_str()),
    );
    dict.insert(
        LOG_MESSAGE_LINE_KEY.to_string(),
        Value::Int(log_message.line),
    );
    dict.insert(
        LOG_MESSAGE_SEVERITY_KEY.to_string(),
        Value::Int(log_message.severity as i32),
    );
    dict
}

/// `base::TimeFormatTimeOfDayWithMilliseconds`, in UTC. The format is
/// `HH:MM:SS.mmm`.
pub(crate) fn format_time_of_day_with_milliseconds(time: Time) -> String {
    let micros = (time.since_origin() - Time::UNIX_EPOCH.since_origin()).in_micros();
    let millis_total = micros.div_euclid(1_000);
    let day_millis = millis_total.rem_euclid(86_400_000);
    let hours = day_millis / 3_600_000;
    let minutes = (day_millis / 60_000) % 60;
    let seconds = (day_millis / 1_000) % 60;
    let millis = day_millis % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

/// The state that the handler and its log observer share. The handler keeps
/// it in an `Rc`, and the observer keeps only a `Weak` to it.
struct HandlerCore {
    /// `javascript_allowed_`: true once JavaScript is allowed for this handler.
    javascript_allowed: Cell<bool>,
    /// `web_ui_`: the WebUI of the handler, as set by `RegisterMessages`.
    web_ui: RefCell<Option<Weak<RefCell<dyn WebUI>>>>,
    /// The observer that is added to the log buffer while JavaScript is allowed.
    observer: Rc<dyn LogBufferObserver>,
    /// Whether the log buffer is observed now (`observation_` of the C++).
    observing: Cell<bool>,
}

impl HandlerCore {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|core: &Weak<Self>| Self {
            javascript_allowed: Cell::new(false),
            web_ui: RefCell::new(None),
            observer: Rc::new(LogObserver { core: core.clone() }),
            observing: Cell::new(false),
        })
    }

    fn web_ui(&self) -> Option<Rc<RefCell<dyn WebUI>>> {
        self.web_ui.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `AllowJavascript()` and `OnJavascriptAllowed()`: observes the log buffer.
    fn allow_javascript(&self) {
        if self.javascript_allowed.get() {
            return;
        }
        self.javascript_allowed.set(true);
        if !self.observing.get() {
            LogBuffer::get_instance().add_observer(&self.observer);
            self.observing.set(true);
        }
    }

    /// `OnJavascriptDisallowed()`: stops observing the log buffer.
    fn disallow_javascript(&self) {
        if !self.javascript_allowed.get() {
            return;
        }
        self.javascript_allowed.set(false);
        if self.observing.get() {
            LogBuffer::get_instance().remove_observer(&self.observer);
            self.observing.set(false);
        }
    }

    /// `IsJavascriptAllowed()`.
    fn is_javascript_allowed(&self) -> bool {
        self.javascript_allowed.get()
            && self
                .web_ui()
                .is_some_and(|web_ui| web_ui.borrow().can_call_javascript())
    }

    /// `FireWebUIListener()`: calls the page's listener.
    fn fire_web_ui_listener(&self, event_name: &str, values: &[Value]) {
        assert!(
            self.is_javascript_allowed(),
            "Cannot FireWebUIListener before explicitly allowing JavaScript."
        );
        if let Some(web_ui) = self.web_ui() {
            let mut args = vec![Value::from(event_name)];
            args.extend(values.iter().cloned());
            web_ui
                .borrow_mut()
                .call_javascript_function_unsafe("cr.webUIListenerCallback", &args);
        }
    }

    /// `ResolveJavascriptCallback()`.
    fn resolve_javascript_callback(&self, callback_id: &Value, response: &Value) {
        assert!(
            self.is_javascript_allowed(),
            "Cannot CallJavascriptFunction before explicitly allowing JavaScript."
        );
        if let Some(web_ui) = self.web_ui() {
            web_ui.borrow_mut().call_javascript_function_unsafe(
                "cr.webUIResponse",
                &[callback_id.clone(), Value::Bool(true), response.clone()],
            );
        }
    }
}

/// `LogBuffer::Observer` of the handler. It holds the core weakly.
struct LogObserver {
    core: Weak<HandlerCore>,
}

impl LogBufferObserver for LogObserver {
    /// `OnLogMessageAdded`.
    fn on_log_message_added(&self, log_message: &LogMessage) {
        if let Some(core) = self.core.upgrade() {
            core.fire_web_ui_listener(
                "multidevice-log-message-added",
                &[Value::Dict(log_message_to_dictionary(log_message))],
            );
        }
    }

    /// `OnLogBufferCleared`.
    fn on_log_buffer_cleared(&self) {
        if let Some(core) = self.core.upgrade() {
            core.fire_web_ui_listener("multidevice-log-buffer-cleared", &[]);
        }
    }
}

/// `MultideviceLogsHandler`.
pub struct MultideviceLogsHandler {
    state: WebUIMessageHandlerState,
    core: Rc<HandlerCore>,
}

impl MultideviceLogsHandler {
    /// `MultideviceLogsHandler()`.
    pub fn new() -> Self {
        Self {
            state: WebUIMessageHandlerState::default(),
            core: HandlerCore::new(),
        }
    }

    /// `HandleGetLogMessages`: allows JavaScript, and answers with the whole
    /// buffer, in order.
    fn handle_get_log_messages(core: &HandlerCore, args: &List) {
        core.allow_javascript();
        let callback_id = args.first().cloned().unwrap_or_default();
        let list: List = LogBuffer::get_instance()
            .logs()
            .iter()
            .map(|log| Value::Dict(log_message_to_dictionary(log)))
            .collect();
        core.resolve_javascript_callback(&callback_id, &Value::List(list));
    }

    /// Gives the core the WebUI of the handler, as `web_ui()` has it.
    fn sync_web_ui(&self) {
        let web_ui = self.web_ui().as_ref().map(Rc::downgrade);
        *self.core.web_ui.borrow_mut() = web_ui;
    }
}

impl Default for MultideviceLogsHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl WebUIMessageHandler for MultideviceLogsHandler {
    fn state(&self) -> &WebUIMessageHandlerState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut WebUIMessageHandlerState {
        &mut self.state
    }

    /// `RegisterMessages()`.
    ///
    /// # Panics
    ///
    /// Panics if the handler has no WebUI, as the C++ `web_ui()->` does.
    fn register_messages(&mut self) {
        let web_ui = self
            .web_ui()
            .unwrap_or_else(|| panic!("RegisterMessages without a WebUI"));
        self.sync_web_ui();
        let core = Rc::clone(&self.core);
        web_ui.borrow_mut().register_message_callback(
            "getMultideviceLogMessages",
            Rc::new(move |args: &List| {
                MultideviceLogsHandler::handle_get_log_messages(&core, args)
            }),
        );
    }

    /// `OnJavascriptAllowed()`: observes the log buffer.
    fn on_javascript_allowed(&mut self) {
        self.sync_web_ui();
        self.core.allow_javascript();
    }

    /// `OnJavascriptDisallowed()`: stops observing the log buffer.
    fn on_javascript_disallowed(&mut self) {
        self.core.disallow_javascript();
    }
}

impl Drop for MultideviceLogsHandler {
    /// Stops observing, as the `ScopedObservation` does.
    fn drop(&mut self) {
        self.core.disallow_javascript();
    }
}
