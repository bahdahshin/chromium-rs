// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/metrics_handler.h` and `.cc`.
//!
//! The WebUI sends its metrics to this handler as messages. Each handler
//! function takes the argument list of a message.
//!
//! The C++ `UmaHistogram*` and `base::RecordComputedAction` functions are global.
//! Here the handler holds a [`Histograms`] and a log of computed actions, which
//! record the samples. The CHECKs of the C++ are `assert!`s with a panic.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_base::value::{List, Value};
use content_public_s7::web_ui::{MessageCallback, WebUI};
use content_public_s7::web_ui_message_handler::{WebUIMessageHandler, WebUIMessageHandlerState};

/// What the handler and its callbacks share. The callbacks keep an `Rc` to it,
/// as the C++ callbacks use `base::Unretained(this)`.
#[derive(Default)]
pub struct MetricsHandlerCore {
    /// The histograms that the `UmaHistogram*` functions record into.
    histograms: Histograms,
    /// The actions recorded by `base::RecordComputedAction()`, in order.
    computed_actions: RefCell<Vec<String>>,
    /// The number of messages handled, for tests.
    handled: Cell<u32>,
}

/// `MetricsHandler`.
pub struct MetricsHandler {
    state: WebUIMessageHandlerState,
    core: Rc<MetricsHandlerCore>,
}

/// `args[index]`, where the C++ `ListValue::operator[]` CHECKs the index.
fn arg(args: &List, index: usize) -> &Value {
    match args.get(index) {
        Some(value) => value,
        None => panic!("MetricsHandler: missing argument {index}"),
    }
}

/// `Value::GetString()`: the C++ CHECKs the type.
fn get_string(value: &Value) -> &str {
    match value.as_str() {
        Some(text) => text,
        None => panic!("MetricsHandler: argument is not a string"),
    }
}

/// `Value::GetDouble()`: the C++ CHECKs the type. Whole numbers are accepted.
fn get_double(value: &Value) -> f64 {
    match value.as_double() {
        Some(number) => number,
        None => panic!("MetricsHandler: argument is not a number"),
    }
}

/// `Value::GetInt()`: the C++ CHECKs the type.
fn get_int(value: &Value) -> i32 {
    match value.as_int() {
        Some(number) => number,
        None => panic!("MetricsHandler: argument is not an integer"),
    }
}

/// `Value::GetBool()`: the C++ CHECKs the type.
fn get_bool(value: &Value) -> bool {
    match value.as_bool() {
        Some(flag) => flag,
        None => panic!("MetricsHandler: argument is not a boolean"),
    }
}

/// `base::Milliseconds(value)` recorded as in milliseconds, as the UMA time
/// histograms do. The fraction is dropped, as `InMilliseconds()` truncates.
fn milliseconds_sample(value: f64) -> i64 {
    TimeDelta::from_micros((value * 1000.0) as i64).in_millis()
}

impl MetricsHandlerCore {
    /// The histograms that the handler records into.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// The actions recorded so far by `HandleRecordAction()`.
    pub fn computed_actions(&self) -> Vec<String> {
        self.computed_actions.borrow().clone()
    }

    /// `HandleRecordAction()`: records a user action.
    pub fn handle_record_action(&self, args: &List) {
        assert_eq!(args.len(), 1, "recordAction takes one argument");
        let string_action = get_string(arg(args, 0));
        self.computed_actions
            .borrow_mut()
            .push(string_action.to_owned());
    }

    /// `HandleRecordInHistogram()`: records into an exact linear histogram. The
    /// maximum is exclusive. It is checked, but not stored: [`Histograms`] keeps
    /// only the samples, not the bucket layout that C++ sets from the maximum.
    pub fn handle_record_in_histogram(&self, args: &List) {
        let histogram_name = get_string(arg(args, 0));
        // static_cast<int>() of a double: the Rust cast saturates instead.
        let int_value = get_double(arg(args, 1)) as i32;
        let int_exclusive_max = get_double(arg(args, 2)) as i32;
        assert!(int_value >= 0, "recordInHistogram: negative value");
        assert!(
            int_value < int_exclusive_max,
            "recordInHistogram: value is not below the maximum"
        );
        self.histograms.record(histogram_name, i64::from(int_value));
    }

    /// `HandleRecordBooleanHistogram()`.
    pub fn handle_record_boolean_histogram(&self, args: &List) {
        let is_valid = args.len() >= 2
            && args.first().is_some_and(|value| value.as_str().is_some())
            && args.get(1).is_some_and(|value| value.as_bool().is_some());
        if !is_valid {
            panic!("recordBooleanHistogram: NOTREACHED, bad arguments");
        }
        let histogram_name = get_string(arg(args, 0));
        let value = get_bool(arg(args, 1));
        self.histograms.record(histogram_name, i64::from(value));
    }

    /// `HandleRecordTime()`: a time in milliseconds, as `UMA_HISTOGRAM_TIMES`.
    pub fn handle_record_time(&self, args: &List) {
        let histogram_name = get_string(arg(args, 0));
        let value = get_double(arg(args, 1));
        debug_assert!(value >= 0.0, "recordTime: negative value");
        self.histograms
            .record(histogram_name, milliseconds_sample(value));
    }

    /// `HandleRecordMediumTime()`: a time in milliseconds, as
    /// `UmaHistogramMediumTimes`.
    pub fn handle_record_medium_time(&self, args: &List) {
        let histogram_name = get_string(arg(args, 0));
        let value = get_double(arg(args, 1));
        assert!(value >= 0.0, "recordMediumTime: negative value");
        self.histograms
            .record(histogram_name, milliseconds_sample(value));
    }

    /// `HandleRecordSparseHistogram()`.
    pub fn handle_record_sparse_histogram(&self, args: &List) {
        let histogram_name = get_string(arg(args, 0));
        let sample = get_int(arg(args, 1));
        self.histograms.record(histogram_name, i64::from(sample));
    }
}

impl MetricsHandler {
    /// `MetricsHandler()`.
    pub fn new() -> Self {
        Self {
            state: WebUIMessageHandlerState::default(),
            core: Rc::new(MetricsHandlerCore::default()),
        }
    }

    /// The shared state, which holds the histograms and the computed actions.
    pub fn core(&self) -> &MetricsHandlerCore {
        &self.core
    }

    /// Registers one message, with the handler function that takes its
    /// arguments.
    fn register(
        &self,
        web_ui: &Rc<RefCell<dyn WebUI>>,
        message: &str,
        handle: fn(&MetricsHandlerCore, &List),
    ) {
        let core = Rc::clone(&self.core);
        let callback: MessageCallback = Rc::new(move |args: &List| {
            core.handled.set(core.handled.get() + 1);
            handle(&core, args);
        });
        web_ui
            .borrow_mut()
            .register_message_callback(message, callback);
    }
}

impl Default for MetricsHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl WebUIMessageHandler for MetricsHandler {
    fn state(&self) -> &WebUIMessageHandlerState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut WebUIMessageHandlerState {
        &mut self.state
    }

    /// `RegisterMessages()`.
    fn register_messages(&mut self) {
        let Some(web_ui) = self.web_ui() else {
            panic!("RegisterMessages without a WebUI");
        };
        self.register(
            &web_ui,
            "metricsHandler:recordAction",
            MetricsHandlerCore::handle_record_action,
        );
        self.register(
            &web_ui,
            "metricsHandler:recordInHistogram",
            MetricsHandlerCore::handle_record_in_histogram,
        );
        self.register(
            &web_ui,
            "metricsHandler:recordBooleanHistogram",
            MetricsHandlerCore::handle_record_boolean_histogram,
        );
        self.register(
            &web_ui,
            "metricsHandler:recordTime",
            MetricsHandlerCore::handle_record_time,
        );
        self.register(
            &web_ui,
            "metricsHandler:recordMediumTime",
            MetricsHandlerCore::handle_record_medium_time,
        );
        self.register(
            &web_ui,
            "metricsHandler:recordSparseHistogram",
            MetricsHandlerCore::handle_record_sparse_histogram,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Value {
        Value::String(value.to_owned())
    }

    #[test]
    fn record_action_logs_the_action() {
        let core = MetricsHandlerCore::default();
        core.handle_record_action(&vec![text("Tab_Close")]);
        assert_eq!(core.computed_actions(), vec!["Tab_Close".to_owned()]);
    }

    #[test]
    #[should_panic]
    fn record_action_needs_exactly_one_argument() {
        let core = MetricsHandlerCore::default();
        core.handle_record_action(&vec![text("a"), text("b")]);
    }

    #[test]
    fn record_in_histogram_records_the_value() {
        let core = MetricsHandlerCore::default();
        core.handle_record_in_histogram(&vec![
            text("Histogram"),
            Value::Double(3.0),
            Value::Double(10.0),
        ]);
        assert_eq!(core.histograms().samples("Histogram"), vec![3]);
    }

    #[test]
    #[should_panic]
    fn record_in_histogram_rejects_a_value_at_the_maximum() {
        let core = MetricsHandlerCore::default();
        core.handle_record_in_histogram(&vec![
            text("Histogram"),
            Value::Double(10.0),
            Value::Double(10.0),
        ]);
    }

    #[test]
    fn record_boolean_histogram_records_zero_or_one() {
        let core = MetricsHandlerCore::default();
        core.handle_record_boolean_histogram(&vec![text("B"), Value::Bool(true)]);
        assert_eq!(core.histograms().samples("B"), vec![1]);
    }

    #[test]
    fn record_time_records_milliseconds() {
        let core = MetricsHandlerCore::default();
        core.handle_record_time(&vec![text("T"), Value::Double(12.9)]);
        assert_eq!(core.histograms().samples("T"), vec![12]);
    }

    #[test]
    fn record_sparse_histogram_records_the_sample() {
        let core = MetricsHandlerCore::default();
        core.handle_record_sparse_histogram(&vec![text("S"), Value::Int(-4)]);
        assert_eq!(core.histograms().samples("S"), vec![-4]);
    }
}
