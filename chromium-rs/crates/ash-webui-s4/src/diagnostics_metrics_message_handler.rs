// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/diagnostics_ui/diagnostics_metrics_message_handler.{h,cc}`.
//!
//! The handler is a `WebUIMessageHandler`. Its message callback keeps a `Weak`
//! pointer to the state of the handler, so that after the handler is dropped the
//! callback does nothing, as the C++ callback does not outlive the handler.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{List, Value};
use content_public_s7::web_ui::{MessageCallback, WebUI};
use content_public_s7::web_ui_message_handler::{WebUIMessageHandler, WebUIMessageHandlerState};

/// Handler names.
const RECORD_NAVIGATION: &str = "recordNavigation";

/// `ChromeOS.DiagnosticsUi.Connectivity.OpenDuration`.
const CONNECTIVITY_OPEN_DURATION_METRIC: &str = "ChromeOS.DiagnosticsUi.Connectivity.OpenDuration";
/// `ChromeOS.DiagnosticsUi.Input.OpenDuration`.
const INPUT_OPEN_DURATION_METRIC: &str = "ChromeOS.DiagnosticsUi.Input.OpenDuration";
/// `ChromeOS.DiagnosticsUi.System.OpenDuration`.
const SYSTEM_OPEN_DURATION_METRIC: &str = "ChromeOS.DiagnosticsUi.System.OpenDuration";

/// `metrics::NavigationView`. The enums are used in histograms, so do not
/// renumber the entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationView {
    System = 0,
    Connectivity = 1,
    Input = 2,
}

impl NavigationView {
    /// `NavigationView::kMaxValue`.
    pub const MAX_VALUE: i32 = NavigationView::Input as i32;
}

/// Checks Javascript input integrity before parsing.
fn is_valid_navigation_view_value(value: &Value) -> bool {
    matches!(value.as_int(), Some(number) if (0..=NavigationView::MAX_VALUE).contains(&number))
}

/// Converts a `base::Value<int>` to `NavigationView` based on enum values.
///
/// # Panics
///
/// Panics if the value is not a valid navigation view, as the C++ `DCHECK`
/// checks it.
fn convert_to_navigation_view(value: &Value) -> NavigationView {
    assert!(
        is_valid_navigation_view_value(value),
        "the value is a valid NavigationView"
    );
    match value.as_int() {
        Some(0) => NavigationView::System,
        Some(1) => NavigationView::Connectivity,
        _ => NavigationView::Input,
    }
}

/// `EmitScreenOpenDuration()`: records the time that `screen` was open.
fn emit_screen_open_duration(
    histograms: &Histograms,
    screen: NavigationView,
    time_elapsed: TimeDelta,
) {
    let name = match screen {
        NavigationView::Connectivity => CONNECTIVITY_OPEN_DURATION_METRIC,
        NavigationView::Input => INPUT_OPEN_DURATION_METRIC,
        NavigationView::System => SYSTEM_OPEN_DURATION_METRIC,
    };
    // `UmaHistogramLongTimes100` records milliseconds.
    histograms.record(name, time_elapsed.in_millis());
}

/// What the handler and its message callback share.
struct HandlerCore {
    /// `current_view_`.
    current_view: Cell<NavigationView>,
    /// `navigation_started_`.
    navigation_started: Cell<Time>,
    /// `base::Time::Now()`.
    clock: Rc<dyn Clock>,
    /// The histograms that the `UmaHistogramLongTimes100` calls record into.
    histograms: Histograms,
}

impl HandlerCore {
    /// `HandleRecordNavigation()`.
    fn handle_record_navigation(&self, args: &List) {
        // Ensure JS arguments received are valid before using in calls to metrics.
        if args.len() != 2
            || !is_valid_navigation_view_value(&args[0])
            || !is_valid_navigation_view_value(&args[1])
            || args[0] == args[1]
        {
            return;
        }

        let from_view = convert_to_navigation_view(&args[0]);
        let to_view = convert_to_navigation_view(&args[1]);
        let updated_start_time = self.clock.now();

        // Recordable navigation event occurred.
        emit_screen_open_duration(
            &self.histograms,
            from_view,
            updated_start_time - self.navigation_started.get(),
        );

        // `current_view_` updated to recorded `to_view` and reset timer.
        self.current_view.set(to_view);
        self.navigation_started.set(updated_start_time);
    }
}

/// `DiagnosticsMetricsMessageHandler`: records the navigation between the
/// screens of the Diagnostics app.
pub struct DiagnosticsMetricsMessageHandler {
    state: WebUIMessageHandlerState,
    core: Rc<HandlerCore>,
}

impl DiagnosticsMetricsMessageHandler {
    /// The constructor. The time that the initial view was opened is the time
    /// of the clock now.
    pub fn new(initial_view: NavigationView, clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        let navigation_started = clock.now();
        Self {
            state: WebUIMessageHandlerState::default(),
            core: Rc::new(HandlerCore {
                current_view: Cell::new(initial_view),
                navigation_started: Cell::new(navigation_started),
                clock,
                histograms,
            }),
        }
    }

    /// `GetCurrentViewForTesting()`.
    pub fn get_current_view_for_testing(&self) -> NavigationView {
        self.core.current_view.get()
    }

    /// `GetElapsedNavigationTimeDeltaForTesting()`.
    pub fn get_elapsed_navigation_time_delta_for_testing(&self) -> TimeDelta {
        self.core.clock.now() - self.core.navigation_started.get()
    }

    /// `SetWebUiForTesting()`: attaches the WebUI, which the handler keeps as a
    /// weak reference, as `set_web_ui()` does.
    pub fn set_web_ui_for_testing(&mut self, web_ui: &Rc<std::cell::RefCell<dyn WebUI>>) {
        self.set_web_ui(Some(Rc::downgrade(web_ui)));
    }
}

impl Drop for DiagnosticsMetricsMessageHandler {
    /// The destructor emits the final navigation event.
    fn drop(&mut self) {
        emit_screen_open_duration(
            &self.core.histograms,
            self.core.current_view.get(),
            self.core.clock.now() - self.core.navigation_started.get(),
        );
    }
}

impl WebUIMessageHandler for DiagnosticsMetricsMessageHandler {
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
    /// Panics if the handler has no WebUI, as the C++ `DCHECK(web_ui())` and
    /// `web_ui()->` assume one.
    fn register_messages(&mut self) {
        let web_ui = self
            .web_ui()
            .unwrap_or_else(|| panic!("RegisterMessages without a WebUI"));
        let weak_core: Weak<HandlerCore> = Rc::downgrade(&self.core);
        let callback: MessageCallback = Rc::new(move |args: &List| {
            if let Some(core) = weak_core.upgrade() {
                core.handle_record_navigation(args);
            }
        });
        web_ui
            .borrow_mut()
            .register_message_callback(RECORD_NAVIGATION, callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use content_public_s2::bindings_policy::BindingsPolicySet;
    use content_public_s7::stand_ins::{RenderFrameHost, WebContentsRef, WebUIController};
    use content_public_s7::web_ui::WebUI;
    use std::cell::RefCell;
    use url_s2::gurl::GURL;

    const DEFAULT_TIME_DELTA: TimeDelta = TimeDelta::from_minutes(1);

    /// A WebUI that keeps the registered message callbacks, so that a test can
    /// send messages through them, as the page does (`TestWebUI`).
    #[derive(Default)]
    struct FakeWebUi {
        callbacks: Vec<(String, MessageCallback)>,
        title: Vec<u16>,
        schemes: Vec<String>,
        handlers: Vec<Box<dyn WebUIMessageHandler>>,
    }

    impl FakeWebUi {
        /// `HandleReceivedMessage()`: runs the callback of `message`.
        fn handle_received_message(&self, message: &str, args: &List) {
            for (name, callback) in &self.callbacks {
                if name == message {
                    callback(args);
                }
            }
        }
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

    /// `DiagnosticsMetricsMessageHandlerTest`: the clock, the histograms, the
    /// WebUI and the handler, which is created by `initialize_handler`.
    struct Fixture {
        clock: TestClock,
        histograms: Histograms,
        web_ui: Rc<RefCell<FakeWebUi>>,
        handler: Option<DiagnosticsMetricsMessageHandler>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                clock: TestClock::default(),
                histograms: Histograms::default(),
                web_ui: Rc::new(RefCell::new(FakeWebUi::default())),
                handler: None,
            }
        }

        /// `InitializeHandler()`: creates the handler, sets its WebUI and
        /// registers its messages.
        fn initialize_handler(&mut self, view: NavigationView) {
            let mut handler = DiagnosticsMetricsMessageHandler::new(
                view,
                Rc::new(self.clock.clone()),
                self.histograms.clone(),
            );
            let as_dyn: Rc<RefCell<dyn WebUI>> = self.web_ui.clone();
            handler.set_web_ui(Some(Rc::downgrade(&as_dyn)));
            handler.register_messages();
            self.handler = Some(handler);
        }

        fn handler(&self) -> &DiagnosticsMetricsMessageHandler {
            self.handler.as_ref().expect("the handler is initialized")
        }

        /// `SendRecordNavigation()`.
        fn send_record_navigation(&self, from: NavigationView, to: NavigationView) {
            let args = vec![Value::Int(from as i32), Value::Int(to as i32)];
            self.web_ui
                .borrow()
                .handle_received_message(RECORD_NAVIGATION, &args);
        }

        /// `HandleReceivedMessage()` with arguments given as they are.
        fn send_message(&self, args: &List) {
            self.web_ui
                .borrow()
                .handle_received_message(RECORD_NAVIGATION, args);
        }

        fn advance_clock(&self, delta: TimeDelta) {
            self.clock.advance(delta);
        }

        fn count(&self, name: &str) -> usize {
            self.histograms.total(name)
        }
    }

    #[test]
    fn able_to_register_messages() {
        let mut fixture = Fixture::new();
        fixture.initialize_handler(NavigationView::Input);
        assert_eq!(
            1,
            fixture
                .web_ui
                .borrow()
                .callbacks
                .iter()
                .filter(|(name, _)| name == RECORD_NAVIGATION)
                .count()
        );
    }

    #[test]
    fn initialized_correctly() {
        let mut fixture = Fixture::new();
        let expected_view = NavigationView::System;
        fixture.initialize_handler(expected_view);
        fixture.advance_clock(DEFAULT_TIME_DELTA);

        assert_eq!(
            expected_view,
            fixture.handler().get_current_view_for_testing()
        );
        assert_eq!(
            DEFAULT_TIME_DELTA,
            fixture
                .handler()
                .get_elapsed_navigation_time_delta_for_testing()
        );
    }

    #[test]
    fn handle_no_record_navigation_message() {
        let mut fixture = Fixture::new();
        let expected_initial_view = NavigationView::System;
        fixture.initialize_handler(expected_initial_view);
        fixture.advance_clock(DEFAULT_TIME_DELTA);

        assert_eq!(0, fixture.count(CONNECTIVITY_OPEN_DURATION_METRIC));
        assert_eq!(0, fixture.count(CONNECTIVITY_OPEN_DURATION_METRIC));
        assert_eq!(0, fixture.count(INPUT_OPEN_DURATION_METRIC));
        assert_eq!(
            expected_initial_view,
            fixture.handler().get_current_view_for_testing()
        );
        assert_eq!(
            DEFAULT_TIME_DELTA,
            fixture
                .handler()
                .get_elapsed_navigation_time_delta_for_testing()
        );
        // Application shutdown should trigger metrics.
        fixture.handler = None;
        assert_eq!(
            1,
            fixture
                .histograms
                .count(SYSTEM_OPEN_DURATION_METRIC, DEFAULT_TIME_DELTA.in_millis())
        );

        assert_eq!(1, fixture.count(SYSTEM_OPEN_DURATION_METRIC));
        assert_eq!(0, fixture.count(CONNECTIVITY_OPEN_DURATION_METRIC));
        assert_eq!(0, fixture.count(INPUT_OPEN_DURATION_METRIC));
    }

    #[test]
    fn handle_record_navigation_message() {
        let mut fixture = Fixture::new();
        let expected_initial_view = NavigationView::System;
        fixture.initialize_handler(expected_initial_view);
        assert_eq!(
            expected_initial_view,
            fixture.handler().get_current_view_for_testing()
        );

        fixture.advance_clock(DEFAULT_TIME_DELTA);
        fixture.send_record_navigation(expected_initial_view, NavigationView::Connectivity);

        assert_eq!(
            NavigationView::Connectivity,
            fixture.handler().get_current_view_for_testing()
        );
        assert_eq!(
            TimeDelta::from_minutes(0),
            fixture
                .handler()
                .get_elapsed_navigation_time_delta_for_testing()
        );
    }

    #[test]
    fn handle_record_navigation_multiple_events() {
        let mut fixture = Fixture::new();
        let initial_view = NavigationView::Connectivity;
        fixture.initialize_handler(initial_view);
        fixture.advance_clock(DEFAULT_TIME_DELTA);

        assert_eq!(0, fixture.count(SYSTEM_OPEN_DURATION_METRIC));
        assert_eq!(0, fixture.count(CONNECTIVITY_OPEN_DURATION_METRIC));
        assert_eq!(0, fixture.count(INPUT_OPEN_DURATION_METRIC));
        assert_eq!(
            NavigationView::Connectivity,
            fixture.handler().get_current_view_for_testing()
        );
        assert_eq!(
            DEFAULT_TIME_DELTA,
            fixture
                .handler()
                .get_elapsed_navigation_time_delta_for_testing()
        );

        // Subsequent record navigations will trigger metric recording.
        fixture.send_record_navigation(NavigationView::Connectivity, NavigationView::Input);
        fixture.advance_clock(DEFAULT_TIME_DELTA);

        assert_eq!(
            1,
            fixture.histograms.count(
                CONNECTIVITY_OPEN_DURATION_METRIC,
                DEFAULT_TIME_DELTA.in_millis()
            )
        );
        assert_eq!(
            NavigationView::Input,
            fixture.handler().get_current_view_for_testing()
        );
        assert_eq!(
            DEFAULT_TIME_DELTA,
            fixture
                .handler()
                .get_elapsed_navigation_time_delta_for_testing()
        );

        fixture.send_record_navigation(NavigationView::Input, NavigationView::System);
        fixture.advance_clock(DEFAULT_TIME_DELTA);

        assert_eq!(
            1,
            fixture
                .histograms
                .count(INPUT_OPEN_DURATION_METRIC, DEFAULT_TIME_DELTA.in_millis())
        );
        assert_eq!(
            NavigationView::System,
            fixture.handler().get_current_view_for_testing()
        );
        assert_eq!(
            DEFAULT_TIME_DELTA,
            fixture
                .handler()
                .get_elapsed_navigation_time_delta_for_testing()
        );

        // Navigating to a screen you viewed before also updates metrics.
        fixture.send_record_navigation(NavigationView::System, NavigationView::Connectivity);
        fixture.advance_clock(DEFAULT_TIME_DELTA);

        assert_eq!(
            1,
            fixture
                .histograms
                .count(SYSTEM_OPEN_DURATION_METRIC, DEFAULT_TIME_DELTA.in_millis())
        );
        assert_eq!(
            NavigationView::Connectivity,
            fixture.handler().get_current_view_for_testing()
        );
        assert_eq!(
            DEFAULT_TIME_DELTA,
            fixture
                .handler()
                .get_elapsed_navigation_time_delta_for_testing()
        );

        // Application shutdown should trigger metrics.
        fixture.advance_clock(DEFAULT_TIME_DELTA);
        fixture.handler = None;
        assert_eq!(
            1,
            fixture.histograms.count(
                CONNECTIVITY_OPEN_DURATION_METRIC,
                DEFAULT_TIME_DELTA.in_millis()
            )
        );

        assert_eq!(1, fixture.count(SYSTEM_OPEN_DURATION_METRIC));
        assert_eq!(2, fixture.count(CONNECTIVITY_OPEN_DURATION_METRIC));
        assert_eq!(1, fixture.count(INPUT_OPEN_DURATION_METRIC));
    }

    #[test]
    fn handle_record_navigation_without_args() {
        let mut fixture = Fixture::new();
        let expected_view = NavigationView::System;
        fixture.initialize_handler(expected_view);

        fixture.send_message(&Vec::new());
        assert_eq!(
            expected_view,
            fixture.handler().get_current_view_for_testing()
        );
    }

    #[test]
    fn handle_record_navigation_with_one_arg() {
        let mut fixture = Fixture::new();
        let expected_view = NavigationView::System;
        fixture.initialize_handler(expected_view);

        fixture.send_message(&vec![Value::Int(0)]);
        assert_eq!(
            expected_view,
            fixture.handler().get_current_view_for_testing()
        );
    }

    #[test]
    fn handle_record_navigation_with_invalid_args() {
        let mut fixture = Fixture::new();
        let expected_view = NavigationView::System;
        fixture.initialize_handler(expected_view);

        fixture.send_message(&vec![Value::String("0".to_string()), Value::Null]);
        assert_eq!(
            expected_view,
            fixture.handler().get_current_view_for_testing()
        );
    }

    #[test]
    fn handle_record_navigation_with_matching_args() {
        let mut fixture = Fixture::new();
        let expected_view = NavigationView::System;
        fixture.initialize_handler(expected_view);

        fixture.send_message(&vec![Value::Int(1), Value::Int(1)]);
        assert_eq!(
            expected_view,
            fixture.handler().get_current_view_for_testing()
        );
    }

    #[test]
    fn handle_record_navigation_with_out_of_range_args() {
        let mut fixture = Fixture::new();
        let expected_view = NavigationView::System;
        fixture.initialize_handler(expected_view);

        fixture.send_message(&vec![Value::Int(-100), Value::Int(100)]);
        assert_eq!(
            expected_view,
            fixture.handler().get_current_view_for_testing()
        );
    }
}
