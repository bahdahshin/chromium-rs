// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `tracing_scenario_unittest.cc`. The C++ tests use a `RunLoop` that
//! quits when the delegate is told that the scenario is idle. Here
//! [`FakeHost::run_until_idle`] runs every posted task, which gives the same
//! result. The triggers `EmitNamedTrigger` are sent to the rules through the
//! fake named trigger manager of the host.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::metrics_hashes::hash_field_trial_name;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::token::Token;
use net_http_s9::background_tracing_rule::{
    BackgroundTracingRule, HistogramObserverId, HistogramSampleCallback, NamedTriggerObserver,
    RuleHost, TimerId, TriggerRule,
};
use net_http_s9::triggers_data_source::TriggerTraceSink;
use services_tracing_s2::chrome_trace_config::{ChromeTraceConfig, TracingServices};
use services_tracing_s2::perfetto_model::{
    ChromiumHistogramSamplesConfig, DataSource, DataSourceConfig, TraceConfig, TrackEventConfig,
};

use crate::tracing_scenario::*;

/// The tasks that the fake host runs, in order.
type TaskQueue = Rc<RefCell<VecDeque<Box<dyn FnOnce()>>>>;

/// A callback slot that a fake session fills in and a posted task calls.
type StartSlot = Rc<RefCell<Option<Box<dyn FnMut()>>>>;
type ErrorSlot = Rc<RefCell<Option<Box<dyn FnMut(TracingError)>>>>;

/// The services of the host. The scenarios in these tests have no track event
/// or histogram sample configs, so the services are not called.
#[derive(Default)]
struct FakeServices;

impl TracingServices for FakeServices {
    fn new_trace_config(&self, _: &str, _: &str) -> Box<dyn ChromeTraceConfig> {
        unreachable!("no trace config is created in these tests")
    }
    fn new_trace_config_from_dict(
        &self,
        _: &chromium_base::value::Dict,
    ) -> Box<dyn ChromeTraceConfig> {
        unreachable!("no trace config is created in these tests")
    }
    fn new_default_trace_config(&self) -> Box<dyn ChromeTraceConfig> {
        unreachable!("no trace config is created in these tests")
    }
    fn serialize_track_event_config(&self, _: &TrackEventConfig) -> Vec<u8> {
        unreachable!("no track event config is used in these tests")
    }
    fn parse_track_event_config(&self, _: &[u8]) -> Option<TrackEventConfig> {
        unreachable!("no track event config is used in these tests")
    }
    fn serialize_histogram_samples_config(&self, _: &ChromiumHistogramSamplesConfig) -> Vec<u8> {
        unreachable!("no histogram samples config is used in these tests")
    }
    fn parse_histogram_samples_config(&self, _: &[u8]) -> Option<ChromiumHistogramSamplesConfig> {
        unreachable!("no histogram samples config is used in these tests")
    }
    fn parse_trace_config(&self, _: &[u8]) -> Option<TraceConfig> {
        unreachable!("no serialized trace config is used in these tests")
    }
    fn snappy_uncompress(&self, _: &[u8]) -> Option<Vec<u8>> {
        unreachable!("no compressed data is used in these tests")
    }
    fn read_trace_config_handle(&self, _: &str) -> Option<Vec<u8>> {
        unreachable!("no trace config handle is used in these tests")
    }
}

/// The fake `perfetto::TracingSession`. Like the C++ `TestTracingSession`, it
/// reads its behaviour from the name of the first data source: "Invalid" makes
/// the start fail, and "Stop" stops the session as soon as it starts.
struct FakeSession {
    queue: TaskQueue,
    on_start: StartSlot,
    on_stop: StartSlot,
    on_error: ErrorSlot,
    start_should_fail: bool,
    should_spuriously_stop: bool,
}

/// `kClonedSessionId` of the C++ test: `Token(0xAB, 0xCD)`.
const CLONED_SESSION_HIGH: u64 = 0xAB;
const CLONED_SESSION_LOW: u64 = 0xCD;

impl FakeSession {
    fn post(&self, task: impl FnOnce() + 'static) {
        self.queue.borrow_mut().push_back(Box::new(task));
    }

    fn post_start(&self) {
        let slot = self.on_start.clone();
        self.post(move || {
            if let Some(callback) = slot.borrow_mut().as_mut() {
                callback();
            }
        });
    }

    fn post_stop(&self) {
        let slot = self.on_stop.clone();
        self.post(move || {
            if let Some(callback) = slot.borrow_mut().as_mut() {
                callback();
            }
        });
    }
}

impl TracingSession for FakeSession {
    fn setup(&mut self, config: &ScenarioTraceConfig) {
        if let Some(data_source) = config.config.data_sources.first() {
            self.start_should_fail = data_source.config.name == "Invalid";
            self.should_spuriously_stop = data_source.config.name == "Stop";
        }
    }

    fn set_on_start_callback(&mut self, callback: Option<Box<dyn FnMut()>>) {
        *self.on_start.borrow_mut() = callback;
    }

    fn set_on_stop_callback(&mut self, callback: Option<Box<dyn FnMut()>>) {
        *self.on_stop.borrow_mut() = callback;
    }

    fn set_on_error_callback(&mut self, callback: Option<Box<dyn FnMut(TracingError)>>) {
        *self.on_error.borrow_mut() = callback;
    }

    fn start(&mut self) {
        if self.start_should_fail {
            let slot = self.on_error.clone();
            self.post(move || {
                if let Some(callback) = slot.borrow_mut().as_mut() {
                    callback(TracingError {
                        code: TracingErrorCode::TracingFailed,
                        message: "error".to_string(),
                    });
                }
            });
            return;
        }
        if self.should_spuriously_stop {
            self.stop();
            return;
        }
        self.post_start();
    }

    fn start_blocking(&mut self) {
        // The C++ test session does not implement StartBlocking().
    }

    fn stop(&mut self) {
        self.post_stop();
    }

    fn read_trace(&mut self, mut callback: Box<dyn FnMut(&[u8], bool)>) {
        self.post(move || callback(b"this is a trace", false));
    }

    fn clone_trace(
        &mut self,
        _args: CloneTraceArgs,
        callback: Box<dyn FnOnce(CloneTraceCallbackArgs)>,
    ) {
        self.post(move || {
            callback(CloneTraceCallbackArgs {
                success: true,
                error: String::new(),
                uuid_lsb: CLONED_SESSION_HIGH,
                uuid_msb: CLONED_SESSION_LOW,
            })
        });
    }
}

/// The host of the tests. It is the process that the scenarios run in, with
/// the posted tasks, the named triggers and the sessions.
#[derive(Default)]
struct FakeHost {
    queue: TaskQueue,
    observers: RefCell<BTreeMap<String, Vec<Weak<dyn NamedTriggerObserver>>>>,
    sparse_histograms: RefCell<Vec<(String, i32)>>,
    backends: RefCell<Vec<BackendType>>,
    startup_setups: Cell<u32>,
    traced_process: Cell<bool>,
    system_backend: Cell<bool>,
    token_counter: Cell<u64>,
    services: FakeServices,
}

impl FakeHost {
    fn new() -> Rc<Self> {
        let host = FakeHost::default();
        host.traced_process.set(true);
        Rc::new(host)
    }

    /// Runs posted tasks until there are none left.
    fn run_until_idle(&self) {
        loop {
            // The borrow ends before the task runs, since a task posts more.
            let task = self.queue.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }

    /// `base::trace_event::EmitNamedTrigger(name)`. Returns true if an observer
    /// used the trigger.
    fn emit_named_trigger(&self, name: &str) -> bool {
        let observers = self
            .observers
            .borrow()
            .get(name)
            .cloned()
            .unwrap_or_default();
        let mut used = false;
        for observer in observers {
            if let Some(observer) = observer.upgrade() {
                used |= observer.on_named_trigger(None, 0);
            }
        }
        used
    }

    fn sparse_histogram_names(&self) -> Vec<String> {
        self.sparse_histograms
            .borrow()
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    }
}

impl ScenarioHost for FakeHost {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.queue.borrow_mut().push_back(task);
    }

    fn now(&self) -> TimeTicks {
        TimeTicks::default()
    }

    fn record_sparse_histogram(&self, name: &str, sample: i32) {
        self.sparse_histograms
            .borrow_mut()
            .push((name.to_string(), sample));
    }

    fn record_medium_time(&self, _name: &str, _delta: TimeDelta) {}

    fn random_token(&self) -> Token {
        let counter = self.token_counter.get() + 1;
        self.token_counter.set(counter);
        Token {
            high: 0x1000 + counter,
            low: 0x2000 + counter,
        }
    }

    fn new_unguessable_token_string(&self) -> String {
        let counter = self.token_counter.get() + 1;
        self.token_counter.set(counter);
        format!("unguessable-{counter}")
    }

    fn hash_field_trial_name(&self, name: &str) -> u32 {
        hash_field_trial_name(name)
    }

    fn trigger_sink(&self) -> Option<&dyn TriggerTraceSink> {
        None
    }

    fn system_background_tracing_enabled(&self) -> bool {
        self.system_backend.get()
    }

    fn has_perfetto_traced_process(&self) -> bool {
        self.traced_process.get()
    }

    fn perfetto_task_runner_is_on_other_sequence(&self) -> bool {
        false
    }

    fn new_tracing_session(&self, backend: BackendType) -> Box<dyn TracingSession> {
        self.backends.borrow_mut().push(backend);
        Box::new(FakeSession {
            queue: self.queue.clone(),
            on_start: Rc::new(RefCell::new(None)),
            on_stop: Rc::new(RefCell::new(None)),
            on_error: Rc::new(RefCell::new(None)),
            start_should_fail: false,
            should_spuriously_stop: false,
        })
    }

    fn setup_startup_tracing_blocking(&self, _config: &ScenarioTraceConfig, _timeout_ms: u32) {
        self.startup_setups.set(self.startup_setups.get() + 1);
    }

    fn services(&self) -> &dyn TracingServices {
        &self.services
    }
}

impl RuleHost for FakeHost {
    fn now(&self) -> TimeTicks {
        TimeTicks::default()
    }

    fn post_delayed(&self, _delay: TimeDelta, task: Box<dyn FnOnce()>) -> TimerId {
        self.queue.borrow_mut().push_back(task);
        0
    }

    fn cancel_timer(&self, _timer: TimerId) -> bool {
        false
    }

    fn next_global_trace_id(&self) -> u64 {
        0
    }

    fn new_unguessable_token_string(&self) -> String {
        "rule-token".to_string()
    }

    fn rand_double(&self) -> f64 {
        0.0
    }

    fn rand_generator(&self, _range: u64) -> u64 {
        0
    }

    fn hash_field_trial_name(&self, name: &str) -> u32 {
        hash_field_trial_name(name)
    }

    fn hash_metric_name(&self, name: &str) -> u64 {
        chromium_base::metrics_hashes::hash_metric_name(name)
    }

    fn add_named_trigger_observer(&self, name: &str, observer: Weak<dyn NamedTriggerObserver>) {
        self.observers
            .borrow_mut()
            .entry(name.to_string())
            .or_default()
            .push(observer);
    }

    fn remove_named_trigger_observer(&self, name: &str, observer: &Weak<dyn NamedTriggerObserver>) {
        if let Some(list) = self.observers.borrow_mut().get_mut(name) {
            list.retain(|candidate| !Weak::ptr_eq(candidate, observer));
        }
    }

    fn add_histogram_sample_observer(
        &self,
        _histogram_name: &str,
        _callback: HistogramSampleCallback,
    ) -> HistogramObserverId {
        0
    }

    fn remove_histogram_sample_observer(&self, _observer: HistogramObserverId) {}
}

/// What the delegate got for one saved trace.
#[derive(Debug, PartialEq, Eq)]
struct SavedTrace {
    uuid: Token,
    serialized: Vec<u8>,
}

/// The delegate of the scenario. The C++ tests use gmock expectations, and
/// here each expectation is a counter that the test checks.
struct TestDelegate {
    active_result: Cell<bool>,
    idle_result: Cell<bool>,
    cloned_result: Cell<bool>,
    active_calls: Cell<u32>,
    idle_calls: Cell<u32>,
    cloned_calls: Cell<u32>,
    recording_calls: Cell<u32>,
    errors: RefCell<Vec<TracingError>>,
    saved: RefCell<Vec<SavedTrace>>,
}

impl Default for TestDelegate {
    fn default() -> Self {
        TestDelegate {
            active_result: Cell::new(true),
            idle_result: Cell::new(true),
            cloned_result: Cell::new(true),
            active_calls: Cell::new(0),
            idle_calls: Cell::new(0),
            cloned_calls: Cell::new(0),
            recording_calls: Cell::new(0),
            errors: RefCell::new(Vec::new()),
            saved: RefCell::new(Vec::new()),
        }
    }
}

impl ScenarioDelegate for TestDelegate {
    fn on_scenario_active(&self, _scenario: &TracingScenario) -> bool {
        self.active_calls.set(self.active_calls.get() + 1);
        self.active_result.get()
    }

    fn on_scenario_idle(&self, _scenario: &TracingScenario) -> bool {
        self.idle_calls.set(self.idle_calls.get() + 1);
        self.idle_result.get()
    }

    fn on_scenario_cloned(&self, _scenario: &TracingScenario) -> bool {
        self.cloned_calls.set(self.cloned_calls.get() + 1);
        self.cloned_result.get()
    }

    fn on_scenario_recording(&self, _scenario: &TracingScenario) {
        self.recording_calls.set(self.recording_calls.get() + 1);
    }

    fn on_scenario_error(&self, _scenario: &TracingScenario, error: TracingError) {
        self.errors.borrow_mut().push(error);
    }

    fn save_trace(
        &self,
        _scenario: &TracingScenario,
        trace_uuid: Token,
        _triggered_rule: &BackgroundTracingRule,
        serialized_trace: Vec<u8>,
    ) {
        self.saved.borrow_mut().push(SavedTrace {
            uuid: trace_uuid,
            serialized: serialized_trace,
        });
    }
}

/// The delegate of a nested scenario, which counts the calls.
#[derive(Default)]
struct TestNestedDelegate {
    starts: Cell<u32>,
    stops: Cell<u32>,
    uploads: Cell<u32>,
}

impl NestedScenarioDelegate for TestNestedDelegate {
    fn on_nested_scenario_start(
        &self,
        _scenario: &Rc<NestedTracingScenario>,
        _triggered_rule: &BackgroundTracingRule,
    ) {
        self.starts.set(self.starts.get() + 1);
    }

    fn on_nested_scenario_stop(&self, _scenario: &Rc<NestedTracingScenario>) {
        self.stops.set(self.stops.get() + 1);
    }

    fn on_nested_scenario_upload(
        &self,
        _scenario: &Rc<NestedTracingScenario>,
        _triggered_rule: &BackgroundTracingRule,
    ) {
        self.uploads.set(self.uploads.get() + 1);
    }
}

/// A manual trigger rule, as the text protos write `manual_trigger_name`.
fn manual(name: &str) -> TriggerRule {
    TriggerRule {
        manual_trigger_name: Some(name.to_string()),
        ..Default::default()
    }
}

/// A trace config with one data source of `name`.
fn trace_config_with_source(name: &str) -> ScenarioTraceConfig {
    ScenarioTraceConfig {
        config: TraceConfig {
            data_sources: vec![DataSource {
                config: DataSourceConfig {
                    name: name.to_string(),
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    }
}

fn nested_config(name: &str, start: &str, stop: &str, upload: &str) -> NestedScenarioConfig {
    NestedScenarioConfig {
        scenario_name: name.to_string(),
        start_rules: vec![manual(start)],
        stop_rules: vec![manual(stop)],
        upload_rules: vec![manual(upload)],
    }
}

/// `kDefaultConfig` of the C++ test.
fn default_config() -> ScenarioConfig {
    ScenarioConfig {
        scenario_name: "test_scenario".to_string(),
        setup_rules: vec![manual("setup_trigger")],
        start_rules: vec![manual("start_trigger")],
        stop_rules: vec![manual("stop_trigger")],
        upload_rules: vec![manual("upload_trigger")],
        trace_config: trace_config_with_source("org.chromium.trace_metadata2"),
        nested_scenarios: vec![
            nested_config(
                "nested_scenario",
                "nested_start_trigger",
                "nested_stop_trigger",
                "nested_upload_trigger",
            ),
            nested_config(
                "other_nested_scenario",
                "other_nested_start_trigger",
                "other_nested_stop_trigger",
                "other_nested_upload_trigger",
            ),
        ],
        ..Default::default()
    }
}

struct Fixture {
    host: Rc<FakeHost>,
    delegate: Rc<TestDelegate>,
}

impl Fixture {
    fn new() -> Self {
        // `AdaptPerfettoConfigForChrome` reads the startup config of the
        // process, which is set up from an empty command line.
        services_tracing_s2::trace_startup_config::initialize_from_command_line(
            &chromium_base::command_line::CommandLine::default(),
            &FakeServices,
        );
        Fixture {
            host: FakeHost::new(),
            delegate: Rc::new(TestDelegate::default()),
        }
    }

    /// `TracingScenarioForTesting`: privacy filter off, local, no startup
    /// tracing, no package name filter.
    fn create(&self, config: &ScenarioConfig) -> Rc<TracingScenario> {
        let services = ScenarioServices {
            host: self.host.clone(),
            rule_host: self.host.clone(),
        };
        let weak_delegate: Weak<TestDelegate> = Rc::downgrade(&self.delegate);
        let delegate: Weak<dyn ScenarioDelegate> = weak_delegate;
        TracingScenario::create(config, services, false, true, false, false, delegate)
            .expect("the scenario config is valid")
    }
}

#[test]
fn init() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&ScenarioConfig {
        scenario_name: "test_scenario".to_string(),
        trace_config: trace_config_with_source("org.chromium.trace_metadata2"),
        ..Default::default()
    });
    assert_eq!(scenario.scenario_name(), "test_scenario");
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn disabled() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    assert_eq!(fixture.delegate.active_calls.get(), 0);
    assert!(!fixture.host.emit_named_trigger("setup_trigger"));
    assert!(!fixture.host.emit_named_trigger("start_trigger"));
    assert!(!fixture.host.emit_named_trigger("nested_start_trigger"));

    scenario.enable();
    assert_eq!(scenario.current_state(), ScenarioState::Enabled);
    scenario.disable();
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);

    assert!(!fixture.host.emit_named_trigger("setup_trigger"));
    assert!(!fixture.host.emit_named_trigger("start_trigger"));
    assert!(!fixture.host.emit_named_trigger("nested_start_trigger"));
    assert_eq!(fixture.delegate.active_calls.get(), 0);
}

#[test]
fn start_stop() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();
    assert_eq!(scenario.current_state(), ScenarioState::Enabled);

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(fixture.delegate.active_calls.get(), 1);
    fixture.host.run_until_idle();
    assert_eq!(scenario.current_state(), ScenarioState::Recording);
    assert_eq!(fixture.delegate.recording_calls.get(), 1);

    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn nested_start_stop() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();
    assert_eq!(scenario.current_state(), ScenarioState::Enabled);

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(fixture.delegate.active_calls.get(), 1);
    assert!(fixture.host.emit_named_trigger("nested_start_trigger"));
    assert!(fixture.host.emit_named_trigger("nested_stop_trigger"));

    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn unnested_stop() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();
    assert_eq!(scenario.current_state(), ScenarioState::Enabled);

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(fixture.delegate.active_calls.get(), 1);
    assert!(fixture.host.emit_named_trigger("nested_start_trigger"));

    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn unnested_stop_upload() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();
    assert_eq!(scenario.current_state(), ScenarioState::Enabled);

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(fixture.delegate.active_calls.get(), 1);
    assert!(fixture.host.emit_named_trigger("nested_start_trigger"));

    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    // The nested upload rule is uninstalled with the stop.
    assert!(!fixture.host.emit_named_trigger("nested_upload_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn start_fail() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&ScenarioConfig {
        scenario_name: "test_scenario".to_string(),
        start_rules: vec![TriggerRule {
            name: Some("start_trigger".to_string()),
            manual_trigger_name: Some("start_trigger".to_string()),
            ..Default::default()
        }],
        stop_rules: vec![TriggerRule {
            name: Some("stop_trigger".to_string()),
            manual_trigger_name: Some("stop_trigger".to_string()),
            ..Default::default()
        }],
        trace_config: trace_config_with_source("Invalid"),
        ..Default::default()
    });
    scenario.enable();
    assert_eq!(scenario.current_state(), ScenarioState::Enabled);

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
    assert!(!fixture.host.emit_named_trigger("stop_trigger"));
}

#[test]
fn spurious_stop() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&ScenarioConfig {
        scenario_name: "test_scenario".to_string(),
        start_rules: vec![TriggerRule {
            name: Some("start_trigger".to_string()),
            manual_trigger_name: Some("start_trigger".to_string()),
            ..Default::default()
        }],
        stop_rules: vec![TriggerRule {
            name: Some("stop_trigger".to_string()),
            manual_trigger_name: Some("stop_trigger".to_string()),
            ..Default::default()
        }],
        trace_config: trace_config_with_source("Stop"),
        ..Default::default()
    });
    scenario.enable();
    assert_eq!(scenario.current_state(), ScenarioState::Enabled);

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
    assert!(!fixture.host.emit_named_trigger("stop_trigger"));
}

#[test]
fn setup_stop() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("setup_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Setup);

    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn setup_upload() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("setup_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Setup);
    let trace_uuid = scenario.get_session_id();

    assert!(fixture.host.emit_named_trigger("upload_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert!(fixture.delegate.saved.borrow().is_empty());
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
    assert_ne!(trace_uuid, Token::default());
}

#[test]
fn setup_start_stop() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("setup_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Setup);
    assert_eq!(fixture.delegate.active_calls.get(), 1);

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(fixture.delegate.active_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Starting);

    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn setup_nested_start_stop() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("setup_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Setup);
    assert_eq!(fixture.delegate.active_calls.get(), 1);

    assert!(fixture.host.emit_named_trigger("nested_start_trigger"));
    assert_eq!(fixture.delegate.active_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Starting);

    assert!(!fixture
        .host
        .emit_named_trigger("other_nested_start_trigger"));
    assert!(fixture.host.emit_named_trigger("nested_stop_trigger"));

    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

/// `kClonedSessionId` of the C++ test, as the `Token` that its clone gives.
fn cloned_session_id() -> Token {
    Token {
        high: CLONED_SESSION_HIGH,
        low: CLONED_SESSION_LOW,
    }
}

#[test]
fn abort() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Starting);

    scenario.abort();
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
    assert!(!fixture.host.emit_named_trigger("stop_trigger"));
}

#[test]
fn abort_in_setup_state() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("setup_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Setup);

    scenario.abort();
    assert_eq!(scenario.current_state(), ScenarioState::Stopping);
    // A repeated Abort() while stopping is a no-op.
    scenario.abort();
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
    assert!(!fixture.host.emit_named_trigger("start_trigger"));
}

#[test]
fn abort_in_setup_state_destroyed_before_idle() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("setup_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Setup);

    scenario.abort();
    drop(scenario);
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 0);
}

#[test]
fn abort_in_finalizing_state() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.recording_calls.get(), 1);

    assert!(fixture.host.emit_named_trigger("upload_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Finalizing);

    scenario.abort();
    assert_eq!(scenario.current_state(), ScenarioState::Stopping);
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert!(fixture.delegate.saved.borrow().is_empty());
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn upload() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Starting);
    fixture.host.run_until_idle();
    assert_eq!(scenario.current_state(), ScenarioState::Recording);

    let trace_uuid = scenario.get_session_id();
    assert!(fixture.host.emit_named_trigger("upload_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(
        *fixture.delegate.saved.borrow(),
        vec![SavedTrace {
            uuid: trace_uuid,
            serialized: b"this is a trace".to_vec(),
        }]
    );
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn stop_upload() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(scenario.current_state(), ScenarioState::Recording);

    let trace_uuid = scenario.get_session_id();
    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    assert!(fixture.host.emit_named_trigger("upload_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(
        *fixture.delegate.saved.borrow(),
        vec![SavedTrace {
            uuid: trace_uuid,
            serialized: b"this is a trace".to_vec(),
        }]
    );
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn nested_upload() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert!(fixture.host.emit_named_trigger("nested_start_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(scenario.current_state(), ScenarioState::Recording);

    assert!(fixture.host.emit_named_trigger("nested_upload_trigger"));
    assert_eq!(fixture.delegate.cloned_calls.get(), 1);
    fixture.host.run_until_idle();
    assert_eq!(
        *fixture.delegate.saved.borrow(),
        vec![SavedTrace {
            uuid: cloned_session_id(),
            serialized: b"this is a trace".to_vec(),
        }]
    );
    assert_eq!(scenario.current_state(), ScenarioState::Recording);

    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn nested_stop_upload() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert!(fixture.host.emit_named_trigger("nested_start_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(scenario.current_state(), ScenarioState::Recording);

    assert!(fixture.host.emit_named_trigger("nested_stop_trigger"));
    assert_eq!(fixture.delegate.cloned_calls.get(), 0);
    assert!(fixture.host.emit_named_trigger("nested_upload_trigger"));
    assert_eq!(fixture.delegate.cloned_calls.get(), 1);
    fixture.host.run_until_idle();
    assert_eq!(
        *fixture.delegate.saved.borrow(),
        vec![SavedTrace {
            uuid: cloned_session_id(),
            serialized: b"this is a trace".to_vec(),
        }]
    );
    assert_eq!(scenario.current_state(), ScenarioState::Recording);

    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

#[test]
fn nested_stop_while_starting() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("setup_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Setup);
    assert!(fixture.host.emit_named_trigger("nested_start_trigger"));
    assert_eq!(scenario.current_state(), ScenarioState::Starting);
    assert!(fixture.host.emit_named_trigger("nested_stop_trigger"));

    scenario.abort();
    fixture.host.run_until_idle();
    assert_eq!(fixture.delegate.idle_calls.get(), 1);
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
}

/// `NestedTracingScenarioForTesting` with `kDefaultNestedConfig`.
fn create_default_nested(
    host: &Rc<FakeHost>,
    delegate: &Rc<TestNestedDelegate>,
) -> Rc<NestedTracingScenario> {
    let services = ScenarioServices {
        host: host.clone(),
        rule_host: host.clone(),
    };
    let weak_delegate: Weak<TestNestedDelegate> = Rc::downgrade(delegate);
    let weak: Weak<dyn NestedScenarioDelegate> = weak_delegate;
    NestedTracingScenario::create(
        &nested_config(
            "test_nested_scenario",
            "start_trigger",
            "stop_trigger",
            "upload_trigger",
        ),
        services,
        weak,
    )
    .expect("the nested scenario config is valid")
}

#[test]
fn nested_disabled() {
    let fixture = Fixture::new();
    let delegate = Rc::new(TestNestedDelegate::default());
    let scenario = create_default_nested(&fixture.host, &delegate);
    assert!(!fixture.host.emit_named_trigger("start_trigger"));
    scenario.enable();
    assert_eq!(scenario.current_state(), NestedState::Enabled);
    scenario.disable();
    assert_eq!(scenario.current_state(), NestedState::Disabled);
    assert!(!fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(delegate.starts.get(), 0);
}

#[test]
fn nested_scenario_start_stop() {
    let fixture = Fixture::new();
    let delegate = Rc::new(TestNestedDelegate::default());
    let scenario = create_default_nested(&fixture.host, &delegate);
    scenario.enable();
    assert_eq!(scenario.current_state(), NestedState::Enabled);

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(delegate.starts.get(), 1);
    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    assert_eq!(delegate.stops.get(), 1);
    assert_eq!(scenario.current_state(), NestedState::Stopping);

    scenario.disable();
    assert_eq!(scenario.current_state(), NestedState::Disabled);
}

#[test]
fn nested_scenario_upload() {
    let fixture = Fixture::new();
    let delegate = Rc::new(TestNestedDelegate::default());
    let scenario = create_default_nested(&fixture.host, &delegate);
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(delegate.starts.get(), 1);
    assert!(fixture.host.emit_named_trigger("upload_trigger"));
    assert_eq!(delegate.uploads.get(), 1);
    assert_eq!(scenario.current_state(), NestedState::Disabled);
}

#[test]
fn nested_scenario_stop_upload() {
    let fixture = Fixture::new();
    let delegate = Rc::new(TestNestedDelegate::default());
    let scenario = create_default_nested(&fixture.host, &delegate);
    scenario.enable();

    assert!(fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(delegate.starts.get(), 1);
    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    assert_eq!(delegate.stops.get(), 1);
    assert!(fixture.host.emit_named_trigger("upload_trigger"));
    assert_eq!(delegate.uploads.get(), 1);
    assert_eq!(scenario.current_state(), NestedState::Disabled);
}

/// `kSystemProbeScenarioConfig` of the C++ test: a scenario that uses the
/// system backend.
fn system_probe_config() -> ScenarioConfig {
    ScenarioConfig {
        scenario_name: "test_scenario".to_string(),
        setup_rules: vec![manual("setup_trigger")],
        start_rules: vec![manual("start_trigger")],
        stop_rules: vec![manual("stop_trigger")],
        trace_config: trace_config_with_source("mock_data_source"),
        use_system_backend: true,
        ..Default::default()
    }
}

/// `FeatureNotEnabled_1` and `FeatureNotEnabled_2` of the C++ test. The
/// system background tracing feature is off, so the scenario that needs the
/// system backend does not set up, and no session is created.
#[test]
fn feature_not_enabled_1() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&system_probe_config());
    scenario.enable();
    assert_eq!(scenario.current_state(), ScenarioState::Enabled);

    assert!(!fixture.host.emit_named_trigger("setup_trigger"));
    assert!(!fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(fixture.delegate.active_calls.get(), 0);

    scenario.disable();
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
    assert!(fixture.host.backends.borrow().is_empty());
}

#[test]
fn feature_not_enabled_2() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&system_probe_config());
    scenario.enable();
    assert_eq!(scenario.current_state(), ScenarioState::Enabled);

    assert!(!fixture.host.emit_named_trigger("setup_trigger"));
    assert!(!fixture.host.emit_named_trigger("start_trigger"));
    assert_eq!(fixture.delegate.active_calls.get(), 0);

    scenario.disable();
    assert_eq!(scenario.current_state(), ScenarioState::Disabled);
    assert!(fixture.host.backends.borrow().is_empty());
}

#[test]
fn sparse_histogram_names_are_recorded() {
    let fixture = Fixture::new();
    let scenario = fixture.create(&default_config());
    scenario.enable();
    assert!(fixture.host.emit_named_trigger("start_trigger"));
    fixture.host.run_until_idle();
    assert!(fixture.host.emit_named_trigger("stop_trigger"));
    fixture.host.run_until_idle();
    assert_eq!(
        fixture.host.sparse_histogram_names(),
        vec![
            "Tracing.Background.Scenario.Trigger.Start".to_string(),
            "Tracing.Background.Scenario.Trigger.Stop".to_string(),
        ]
    );
}
