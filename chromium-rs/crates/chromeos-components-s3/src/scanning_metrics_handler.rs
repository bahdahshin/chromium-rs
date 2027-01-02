// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/scanning/scanning_metrics_handler.h` and `.cc`.
//!
//! The ChromeOS Scan app sends its metrics to this handler as messages. Each
//! message has one argument, and the handler records it in a histogram.
//!
//! The C++ `UmaHistogram*` functions are global. Here the handler holds a
//! [`Histograms`], which records the samples. The enum values are recorded as
//! their numbers, as the C++ does. The number is recorded even when it is not
//! one of the enumerators.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use ash_webui_s1::scanning_uma::{get_resolution_enum_value, ScanJobSettingsResolution};
use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, List, Value};
use content_public_s7::web_ui::{MessageCallback, WebUI};
use content_public_s7::web_ui_message_handler::{WebUIMessageHandler, WebUIMessageHandlerState};

/// The keys of the scan job settings dictionary.
const SOURCE_TYPE: &str = "sourceType";
const FILE_TYPE: &str = "fileType";
const COLOR_MODE: &str = "colorMode";
const PAGE_SIZE: &str = "pageSize";
const RESOLUTION: &str = "resolution";

/// What the handler and its callbacks share. The callbacks keep a `Rc` to it,
/// as the C++ callbacks use `base::Unretained(this)`.
struct HandlerCore {
    /// `javascript_allowed_` of the handler.
    javascript_allowed: Cell<bool>,
    /// `web_ui_` of the handler: the WebUI, if it is set and still alive.
    web_ui: RefCell<Option<Weak<RefCell<dyn WebUI>>>>,
    /// The histograms that the `UmaHistogram*` functions record into.
    histograms: Histograms,
}

impl HandlerCore {
    fn web_ui(&self) -> Option<Rc<RefCell<dyn WebUI>>> {
        self.web_ui.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `AllowJavascript()`: does nothing when it is already allowed.
    ///
    /// # Panics
    ///
    /// Panics if JavaScript cannot be called after the change, as the C++
    /// `CHECK` does.
    fn allow_javascript(&self) {
        if self.javascript_allowed.get() {
            return;
        }
        self.javascript_allowed.set(true);
        let allowed = self.javascript_allowed.get()
            && self
                .web_ui()
                .is_some_and(|web_ui| web_ui.borrow().can_call_javascript());
        assert!(allowed, "AllowJavascript: the WebUI cannot call JavaScript");
    }

    /// `CHECK_EQ(1U, args.size())`, then the first argument.
    ///
    /// # Panics
    ///
    /// Panics if there is not exactly one argument.
    fn single_argument<'a>(&self, args: &'a List) -> &'a Value {
        assert_eq!(1, args.len(), "expected exactly one argument");
        &args[0]
    }

    /// `args[0].GetInt()`.
    ///
    /// # Panics
    ///
    /// Panics if the argument is not an int, as the C++ CHECK does.
    fn int_argument(&self, args: &List) -> i32 {
        self.single_argument(args)
            .as_int()
            .expect("the argument is an int")
    }

    /// `HandleRecordNumScanSettingChanges`.
    fn handle_record_num_scan_setting_changes(&self, args: &List) {
        self.allow_javascript();
        let value = self.int_argument(args);
        self.histograms
            .record("Scanning.NumScanSettingChanges", i64::from(value));
    }

    /// `HandleRecordScanCompleteAction`.
    fn handle_record_scan_complete_action(&self, args: &List) {
        self.allow_javascript();
        let value = self.int_argument(args);
        self.histograms
            .record("Scanning.ScanCompleteAction", i64::from(value));
    }

    /// `HandleRecordScanJobSettings`.
    ///
    /// # Panics
    ///
    /// Panics if the argument is not a dictionary, or if one of the settings
    /// is missing or is not an int, as the C++ `GetDict()` and `.value()` do.
    fn handle_record_scan_job_settings(&self, args: &List) {
        self.allow_javascript();
        let settings: &Dict = self
            .single_argument(args)
            .as_dict()
            .expect("the argument is a dictionary");
        let int_setting = |key: &str| -> i64 {
            let value = settings
                .get(key)
                .and_then(Value::as_int)
                .unwrap_or_else(|| panic!("the setting {key} is an int"));
            i64::from(value)
        };
        self.histograms
            .record("Scanning.ScanJobSettings.Source", int_setting(SOURCE_TYPE));
        self.histograms
            .record("Scanning.ScanJobSettings.FileType", int_setting(FILE_TYPE));
        self.histograms.record(
            "Scanning.ScanJobSettings.ColorMode",
            int_setting(COLOR_MODE),
        );
        self.histograms
            .record("Scanning.ScanJobSettings.PageSize", int_setting(PAGE_SIZE));
        let resolution = get_resolution_enum_value(int_setting(RESOLUTION) as i32);
        if resolution != ScanJobSettingsResolution::UnexpectedDpi {
            self.histograms
                .record("Scanning.ScanJobSettings.Resolution", resolution as i64);
        }
    }

    /// `HandleRecordNumCompletedScans`.
    fn handle_record_num_completed_scans(&self, args: &List) {
        self.allow_javascript();
        let value = self.int_argument(args);
        self.histograms
            .record("Scanning.NumCompletedScansInSession", i64::from(value));
    }
}

/// `ScanningMetricsHandler`: records the metrics of the ChromeOS Scan app.
pub struct ScanningMetricsHandler {
    state: WebUIMessageHandlerState,
    core: Rc<HandlerCore>,
}

impl ScanningMetricsHandler {
    /// `ScanningMetricsHandler()`. The samples go to `histograms`.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            state: WebUIMessageHandlerState::default(),
            core: Rc::new(HandlerCore {
                javascript_allowed: Cell::new(false),
                web_ui: RefCell::new(None),
                histograms,
            }),
        }
    }
}

impl WebUIMessageHandler for ScanningMetricsHandler {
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
        let register = |name: &str, handle: fn(&HandlerCore, &List)| {
            let core = Rc::clone(&self.core);
            let callback: MessageCallback = Rc::new(move |args: &List| handle(&core, args));
            web_ui
                .borrow_mut()
                .register_message_callback(name, callback);
        };
        register(
            "recordNumScanSettingChanges",
            HandlerCore::handle_record_num_scan_setting_changes,
        );
        register(
            "recordScanCompleteAction",
            HandlerCore::handle_record_scan_complete_action,
        );
        register(
            "recordScanJobSettings",
            HandlerCore::handle_record_scan_job_settings,
        );
        register(
            "recordNumCompletedScans",
            HandlerCore::handle_record_num_completed_scans,
        );
    }

    fn web_ui(&self) -> Option<Rc<RefCell<dyn WebUI>>> {
        self.core.web_ui()
    }

    fn set_web_ui(&mut self, web_ui: Option<Weak<RefCell<dyn WebUI>>>) {
        *self.core.web_ui.borrow_mut() = web_ui;
    }

    fn allow_javascript(&mut self) {
        self.core.allow_javascript();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use content_public_s2::bindings_policy::BindingsPolicySet;
    use content_public_s7::stand_ins::{RenderFrameHost, WebContentsRef, WebUIController};
    use content_public_s7::web_ui::MessageCallback;
    use url_s2::gurl::GURL;

    /// A WebUI that keeps the message callbacks that are registered, so that a
    /// test can send messages through them, as the page does.
    #[derive(Default)]
    struct FakeWebUi {
        callbacks: Vec<(String, MessageCallback)>,
        title: Vec<u16>,
        schemes: Vec<String>,
        handlers: Vec<Box<dyn WebUIMessageHandler>>,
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
        fn call_javascript_function_unsafe(&mut self, _function_name: &str, _args: &[Value]) {}
        fn get_handlers_for_testing(&mut self) -> &mut Vec<Box<dyn WebUIMessageHandler>> {
            &mut self.handlers
        }
    }

    /// A handler with a WebUI whose messages are registered, and the histograms
    /// that it records into.
    struct Fixture {
        handler: ScanningMetricsHandler,
        web_ui: Rc<RefCell<FakeWebUi>>,
        histograms: Histograms,
    }

    fn fixture() -> Fixture {
        let histograms = Histograms::default();
        let mut handler = ScanningMetricsHandler::new(histograms.clone());
        let web_ui = Rc::new(RefCell::new(FakeWebUi::default()));
        let as_dyn: Rc<RefCell<dyn WebUI>> = web_ui.clone();
        handler.set_web_ui(Some(Rc::downgrade(&as_dyn)));
        handler.register_messages();
        Fixture {
            handler,
            web_ui,
            histograms,
        }
    }

    impl Fixture {
        /// Sends `args` to the callback registered for `message`, as the page does.
        fn send(&self, message: &str, args: List) {
            let callback = self
                .web_ui
                .borrow()
                .callbacks
                .iter()
                .find(|(name, _)| name == message)
                .map(|(_, callback)| Rc::clone(callback))
                .unwrap_or_else(|| panic!("no callback for {message}"));
            callback(&args);
        }
    }

    fn one(value: Value) -> List {
        vec![value]
    }

    fn settings(resolution: i32) -> Value {
        let mut settings = Dict::new();
        settings.insert(SOURCE_TYPE.to_owned(), Value::Int(1));
        settings.insert(FILE_TYPE.to_owned(), Value::Int(2));
        settings.insert(COLOR_MODE.to_owned(), Value::Int(0));
        settings.insert(PAGE_SIZE.to_owned(), Value::Int(4));
        settings.insert(RESOLUTION.to_owned(), Value::Int(resolution));
        Value::Dict(settings)
    }

    #[test]
    fn registers_the_four_messages() {
        let fixture = fixture();
        let names: Vec<String> = fixture
            .web_ui
            .borrow()
            .callbacks
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        assert_eq!(
            names,
            vec![
                "recordNumScanSettingChanges",
                "recordScanCompleteAction",
                "recordScanJobSettings",
                "recordNumCompletedScans",
            ]
        );
    }

    #[test]
    fn counts_and_actions_are_recorded_as_numbers() {
        let fixture = fixture();
        fixture.send("recordNumScanSettingChanges", one(Value::Int(3)));
        fixture.send("recordScanCompleteAction", one(Value::Int(2)));
        fixture.send("recordNumCompletedScans", one(Value::Int(5)));
        assert_eq!(
            fixture.histograms.samples("Scanning.NumScanSettingChanges"),
            vec![3]
        );
        assert_eq!(
            fixture.histograms.samples("Scanning.ScanCompleteAction"),
            vec![2]
        );
        assert_eq!(
            fixture
                .histograms
                .samples("Scanning.NumCompletedScansInSession"),
            vec![5]
        );
        assert!(fixture.handler.core.javascript_allowed.get());
    }

    #[test]
    fn scan_job_settings_record_each_setting() {
        let fixture = fixture();
        fixture.send("recordScanJobSettings", one(settings(300)));
        let h = &fixture.histograms;
        assert_eq!(h.samples("Scanning.ScanJobSettings.Source"), vec![1]);
        assert_eq!(h.samples("Scanning.ScanJobSettings.FileType"), vec![2]);
        assert_eq!(h.samples("Scanning.ScanJobSettings.ColorMode"), vec![0]);
        assert_eq!(h.samples("Scanning.ScanJobSettings.PageSize"), vec![4]);
        assert_eq!(
            h.samples("Scanning.ScanJobSettings.Resolution"),
            vec![ScanJobSettingsResolution::Dpi300 as i64]
        );
    }

    #[test]
    fn unexpected_resolution_is_not_recorded() {
        let fixture = fixture();
        fixture.send("recordScanJobSettings", one(settings(123)));
        assert!(fixture
            .histograms
            .samples("Scanning.ScanJobSettings.Resolution")
            .is_empty());
        assert_eq!(
            fixture
                .histograms
                .samples("Scanning.ScanJobSettings.Source"),
            vec![1]
        );
    }

    #[test]
    #[should_panic(expected = "expected exactly one argument")]
    fn two_arguments_fail_the_check() {
        let fixture = fixture();
        fixture.send(
            "recordNumCompletedScans",
            vec![Value::Int(1), Value::Int(2)],
        );
    }

    #[test]
    #[should_panic(expected = "the setting sourceType is an int")]
    fn a_missing_setting_fails_the_check() {
        let fixture = fixture();
        let mut dict = Dict::new();
        dict.insert(FILE_TYPE.to_owned(), Value::Int(1));
        fixture.send("recordScanJobSettings", one(Value::Dict(dict)));
    }

    #[test]
    fn allow_javascript_without_a_web_ui_fails_the_check() {
        let mut handler = ScanningMetricsHandler::new(Histograms::default());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            handler.allow_javascript();
        }));
        assert!(result.is_err());
    }
}
