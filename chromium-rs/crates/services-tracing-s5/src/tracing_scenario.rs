// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/background_tracing/tracing_scenario.{h,cc}`.
//!
//! A scenario has start, stop, upload and setup rules, and nested scenarios. It
//! owns one tracing session at a time, and hands the trace to its delegate when
//! an upload rule triggers.
//!
//! The C++ code runs on one sequence and uses `WeakPtr`s for the callbacks that
//! Perfetto runs later. Here the scenario is an `Rc`, the callbacks hold a
//! `Weak`, and `ScenarioHost::post_task` plays the part of the sequence.
//!
//! Perfetto's `TracingSession`, its `TraceConfig` and the scenario protos are
//! not in any crate. [`TracingSession`] is the part of `perfetto::TracingSession`
//! that the scenario calls. [`ScenarioConfig`] and [`NestedScenarioConfig`] hold
//! the fields of the `ScenarioConfig` and `NestedScenarioConfig` messages that
//! the C++ reads.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_base::token::Token;
use net_http_s9::background_tracing_rule::{
    BackgroundTracingRule, RuleHost, RuleTriggeredCallback, TriggerRule, TriggerRuleMetadata,
};
use net_http_s9::triggers_data_source::{TriggerTraceSink, TriggersDataSource};
use services_tracing_s2::chrome_trace_config::TracingServices;
use services_tracing_s2::perfetto_config::{
    adapt_perfetto_config_for_chrome, get_default_trace_buffer_size,
};
use services_tracing_s2::perfetto_model::TraceConfig;

/// `kStartupTracingTimeoutMs`: 30 seconds.
pub const STARTUP_TRACING_TIMEOUT_MS: u32 = 30 * 1000;

/// `perfetto::BackendType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendType {
    /// `kInProcessBackend`.
    InProcess,
    /// `kCustomBackend`.
    Custom,
    /// `kSystemBackend`.
    System,
}

/// `perfetto::TracingError::ErrorCode`. Only the code that the scenario uses
/// is named here. Perfetto has more codes, which the scenario does not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TracingErrorCode {
    /// `kTracingFailed`.
    TracingFailed,
}

/// `perfetto::TracingError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TracingError {
    pub code: TracingErrorCode,
    pub message: String,
}

/// The argument of `perfetto::TracingSession::CloneTrace`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CloneTraceArgs {
    pub unique_session_name: String,
}

/// The result of `perfetto::TracingSession::CloneTrace`, as its callback gets
/// it. `uuid_lsb` and `uuid_msb` are the two halves of the cloned trace uuid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CloneTraceCallbackArgs {
    pub success: bool,
    pub error: String,
    pub uuid_lsb: u64,
    pub uuid_msb: u64,
}

/// The `perfetto::TraceConfig` of a scenario, with the session fields that
/// `TracingScenario` sets on it. The message fields are in `config`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScenarioTraceConfig {
    /// The fields of the trace config that the scenario keeps as they are.
    pub config: TraceConfig,
    /// `deferred_start()`.
    pub deferred_start: bool,
    /// True if the config has a trigger config whose mode is `START_TRACING`.
    pub start_tracing_trigger: bool,
    /// `trace_uuid_lsb()` and `trace_uuid_msb()`, set when the session is set
    /// up. The high half is the lsb and the low half is the msb, as in the C++.
    pub trace_uuid: Option<Token>,
    /// `unique_session_name()`, set when the session is set up.
    pub unique_session_name: Option<String>,
}

/// `perfetto::protos::gen::NestedScenarioConfig`, for the fields that are read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NestedScenarioConfig {
    pub scenario_name: String,
    pub start_rules: Vec<TriggerRule>,
    pub stop_rules: Vec<TriggerRule>,
    pub upload_rules: Vec<TriggerRule>,
}

/// `perfetto::protos::gen::ScenarioConfig`, for the fields that are read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScenarioConfig {
    pub scenario_name: String,
    pub scenario_description: String,
    pub use_system_backend: bool,
    pub trace_config: ScenarioTraceConfig,
    pub nested_scenarios: Vec<NestedScenarioConfig>,
    pub start_rules: Vec<TriggerRule>,
    pub stop_rules: Vec<TriggerRule>,
    pub upload_rules: Vec<TriggerRule>,
    pub setup_rules: Vec<TriggerRule>,
}

/// The callback of `TracingSession::read_trace`. It gets each chunk, and
/// whether more follow.
pub type ReadTraceCallback = Box<dyn FnMut(&[u8], bool)>;

/// `perfetto::TracingSession`: the calls that the scenario makes.
///
/// Perfetto runs the callbacks on its own thread. A host runs them on the
/// scenario's sequence, by posting them.
pub trait TracingSession {
    /// `Setup(config)`.
    fn setup(&mut self, config: &ScenarioTraceConfig);
    /// `SetOnStartCallback`. `None` clears it.
    fn set_on_start_callback(&mut self, callback: Option<Box<dyn FnMut()>>);
    /// `SetOnStopCallback`. `None` clears it.
    fn set_on_stop_callback(&mut self, callback: Option<Box<dyn FnMut()>>);
    /// `SetOnErrorCallback`. `None` clears it.
    fn set_on_error_callback(&mut self, callback: Option<Box<dyn FnMut(TracingError)>>);
    /// `Start()`.
    fn start(&mut self);
    /// `StartBlocking()`.
    fn start_blocking(&mut self);
    /// `Stop()`.
    fn stop(&mut self);
    /// `ReadTrace()`. `callback` gets each chunk and whether more follow.
    fn read_trace(&mut self, callback: ReadTraceCallback);
    /// `CloneTrace(args, callback)`.
    fn clone_trace(
        &mut self,
        args: CloneTraceArgs,
        callback: Box<dyn FnOnce(CloneTraceCallbackArgs)>,
    );
}

/// The services of the process that the scenarios call. Each method is one
/// C++ function or singleton.
pub trait ScenarioHost {
    /// Runs `task` on the scenario's sequence, later.
    /// `base::SequencedTaskRunner::PostTask`.
    fn post_task(&self, task: Box<dyn FnOnce()>);
    /// `TRACE_TIME_TICKS_NOW()`, or `base::TimeTicks::Now()`.
    fn now(&self) -> TimeTicks;
    /// `base::UmaHistogramSparse(name, sample)`. The C++ passes a `uint32_t` hash
    /// as an `int`, so the sample is given as `i32`.
    fn record_sparse_histogram(&self, name: &str, sample: i32);
    /// `base::UmaHistogramMediumTimes(name, delta)`.
    fn record_medium_time(&self, name: &str, delta: TimeDelta);
    /// `base::Token::CreateRandom()`.
    fn random_token(&self) -> Token;
    /// `base::UnguessableToken::Create().ToString()`.
    fn new_unguessable_token_string(&self) -> String;
    /// `base::HashFieldTrialName(name)`.
    fn hash_field_trial_name(&self, name: &str) -> u32;
    /// The sink of the triggers data source, or `None` when there is no trace
    /// session that takes trigger packets.
    fn trigger_sink(&self) -> Option<&dyn TriggerTraceSink>;
    /// `tracing::SystemBackgroundTracingEnabled()`.
    fn system_background_tracing_enabled(&self) -> bool;
    /// `BUILDFLAG(USE_BLINK) && PerfettoTracedProcess::HasInstance()`.
    fn has_perfetto_traced_process(&self) -> bool;
    /// True if the Perfetto task runner exists and does not run tasks on the
    /// current sequence. `StartBlocking()` is only allowed then.
    fn perfetto_task_runner_is_on_other_sequence(&self) -> bool;
    /// `perfetto::Tracing::NewTrace(backend)`.
    fn new_tracing_session(&self, backend: BackendType) -> Box<dyn TracingSession>;
    /// `perfetto::Tracing::SetupStartupTracingBlocking(config, opts)` for the
    /// custom backend, with `timeout_ms`.
    fn setup_startup_tracing_blocking(&self, config: &ScenarioTraceConfig, timeout_ms: u32);
    /// The tracing services that `AdaptPerfettoConfigForChrome` reads.
    fn services(&self) -> &dyn TracingServices;
}

/// The two traits that the scenarios need, as one value to clone.
#[derive(Clone)]
pub struct ScenarioServices {
    pub host: Rc<dyn ScenarioHost>,
    pub rule_host: Rc<dyn RuleHost>,
}

/// `NestedTracingScenario::Delegate`. The delegate gets the scenario in the
/// `Rc` that holds it, so it can keep the pointer.
pub trait NestedScenarioDelegate {
    /// Called when a start rule is triggered and `scenario` becomes kActive.
    fn on_nested_scenario_start(
        &self,
        active_scenario: &Rc<NestedTracingScenario>,
        triggered_rule: &BackgroundTracingRule,
    );
    /// Called when a stop rule is triggered and `scenario` becomes kStopping.
    fn on_nested_scenario_stop(&self, idle_scenario: &Rc<NestedTracingScenario>);
    /// Called when an upload rule is triggered and `scenario` becomes kDisabled.
    fn on_nested_scenario_upload(
        &self,
        scenario: &Rc<NestedTracingScenario>,
        triggered_rule: &BackgroundTracingRule,
    );
}

/// `TracingScenario::Delegate`.
pub trait ScenarioDelegate {
    /// Called when `scenario` becomes active, i.e. kSetup or kRecording. Returns
    /// true if tracing is allowed to begin.
    fn on_scenario_active(&self, scenario: &TracingScenario) -> bool;
    /// Called when `scenario` becomes idle again. Returns true if tracing is
    /// allowed to save.
    fn on_scenario_idle(&self, scenario: &TracingScenario) -> bool;
    /// Called when a trace from `scenario` is cloned. Returns true if tracing is
    /// allowed to save.
    fn on_scenario_cloned(&self, scenario: &TracingScenario) -> bool;
    /// Called when `scenario` starts recording a trace.
    fn on_scenario_recording(&self, scenario: &TracingScenario);
    /// Called when `scenario` has an error.
    fn on_scenario_error(&self, scenario: &TracingScenario, error: TracingError);
    /// Called when a trace was collected.
    fn save_trace(
        &self,
        scenario: &TracingScenario,
        trace_uuid: Token,
        triggered_rule: &BackgroundTracingRule,
        serialized_trace: Vec<u8>,
    );
}

/// The part of `perfetto::protos::pbzero::ChromeMetadataPacket` that the
/// scenario writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackgroundTracingMetadata {
    /// `set_scenario_name_hash`.
    pub scenario_name_hash: Option<u32>,
    /// `set_triggered_rule`, when a rule has triggered.
    pub triggered_rule: Option<TriggerRuleMetadata>,
}

/// The rules of one scenario, before they are installed.
struct Rules {
    start: Vec<Rc<BackgroundTracingRule>>,
    stop: Vec<Rc<BackgroundTracingRule>>,
    upload: Vec<Rc<BackgroundTracingRule>>,
}

fn create_rules(
    start: &[TriggerRule],
    stop: &[TriggerRule],
    upload: &[TriggerRule],
    rule_host: &Rc<dyn RuleHost>,
) -> Option<Rules> {
    let mut rules = Rules {
        start: Vec::new(),
        stop: Vec::new(),
        upload: Vec::new(),
    };
    if !BackgroundTracingRule::append(start, rule_host, &mut rules.start)
        || !BackgroundTracingRule::append(stop, rule_host, &mut rules.stop)
        || !BackgroundTracingRule::append(upload, rule_host, &mut rules.upload)
    {
        return None;
    }
    Some(rules)
}

/// `TracingScenarioBase::Disable` for the rules in `lists`.
fn uninstall_all(lists: &[&[Rc<BackgroundTracingRule>]]) {
    for list in lists {
        for rule in list.iter() {
            rule.uninstall();
        }
    }
}

/// Installs `callback` on each rule of `rules`.
fn install_all(rules: &[Rc<BackgroundTracingRule>], callback: &RuleTriggeredCallback) {
    for rule in rules {
        rule.install(callback.clone());
    }
}

/// `TracingScenarioBase::TriggerNameHash`.
fn trigger_name_hash(
    host: &dyn ScenarioHost,
    scenario_name: &str,
    triggered_rule: &BackgroundTracingRule,
) -> i32 {
    let name = format!("{}.{}", scenario_name, triggered_rule.rule_name());
    host.hash_field_trial_name(&name) as i32
}

/// Finds the `Rc` of `rule` among `lists`. The rule callbacks only give a
/// reference, and the scenario keeps the `Rc` for the rules it stores.
fn find_rule(
    lists: &[&[Rc<BackgroundTracingRule>]],
    rule: &BackgroundTracingRule,
) -> Option<Rc<BackgroundTracingRule>> {
    for list in lists {
        for candidate in list.iter() {
            if std::ptr::eq(Rc::as_ptr(candidate), rule) {
                return Some(candidate.clone());
            }
        }
    }
    None
}

/// A posted task that can be cancelled, as `base::CancelableOnceClosure`.
#[derive(Default)]
struct CancelableTask {
    live: RefCell<Option<Rc<Cell<bool>>>>,
}

impl CancelableTask {
    /// `Reset(task)`. Cancels any earlier task. The returned closure runs
    /// `task` unless it is cancelled first.
    fn reset(&self, task: Box<dyn FnOnce()>) -> Box<dyn FnOnce()> {
        self.cancel();
        let flag = Rc::new(Cell::new(true));
        *self.live.borrow_mut() = Some(flag.clone());
        Box::new(move || {
            if flag.get() {
                task();
            }
        })
    }

    /// `Cancel()`.
    fn cancel(&self) {
        if let Some(flag) = self.live.borrow_mut().take() {
            flag.set(false);
        }
    }
}

/// The state of a [`NestedTracingScenario`]. `NestedTracingScenario::State`
/// in the C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NestedState {
    /// The scenario is disabled and no rule is installed.
    Disabled,
    /// The scenario is enabled, start rules are installed and
    /// `on_nested_scenario_start` is called when one triggers.
    Enabled,
    /// The tracing session is active and stop/upload rules are installed.
    Active,
    /// A stop rule was triggered and only upload rules are installed. After
    /// stopping, the nested scenario becomes Disabled and
    /// `on_nested_scenario_stop` is called.
    Stopping,
}

/// Which trigger a rule callback is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TriggerKind {
    Setup,
    Start,
    Stop,
    Upload,
}

/// Manages the triggers of one nested tracing scenario. Unlike
/// [`TracingScenario`], it has no tracing session of its own, and uses the
/// session of its parent.
pub struct NestedTracingScenario {
    weak_self: Weak<NestedTracingScenario>,
    services: ScenarioServices,
    scenario_name: String,
    start_rules: Vec<Rc<BackgroundTracingRule>>,
    stop_rules: Vec<Rc<BackgroundTracingRule>>,
    upload_rules: Vec<Rc<BackgroundTracingRule>>,
    current_state: Cell<NestedState>,
    delegate: Weak<dyn NestedScenarioDelegate>,
}

impl NestedTracingScenario {
    /// `NestedTracingScenario::Create`. Returns `None` if a rule of `config` is
    /// not a valid rule.
    pub fn create(
        config: &NestedScenarioConfig,
        services: ScenarioServices,
        delegate: Weak<dyn NestedScenarioDelegate>,
    ) -> Option<Rc<Self>> {
        let rules = create_rules(
            &config.start_rules,
            &config.stop_rules,
            &config.upload_rules,
            &services.rule_host,
        )?;
        Some(Rc::new_cyclic(|weak| NestedTracingScenario {
            weak_self: weak.clone(),
            services,
            scenario_name: config.scenario_name.clone(),
            start_rules: rules.start,
            stop_rules: rules.stop,
            upload_rules: rules.upload,
            current_state: Cell::new(NestedState::Disabled),
            delegate,
        }))
    }

    /// `scenario_name()`.
    pub fn scenario_name(&self) -> &str {
        &self.scenario_name
    }

    /// `current_state()`.
    pub fn current_state(&self) -> NestedState {
        self.current_state.get()
    }

    /// `Disable()`. Sets the state to Disabled and uninstalls every rule.
    pub fn disable(&self) {
        self.set_state(NestedState::Disabled);
        self.disable_rules();
    }

    /// `Enable()`. The state must be Disabled, and becomes Enabled.
    ///
    /// # Panics
    ///
    /// Panics if the scenario is not Disabled, as the C++ `CHECK_EQ` does.
    pub fn enable(&self) {
        assert_eq!(self.current_state(), NestedState::Disabled);
        self.set_state(NestedState::Enabled);
        install_all(&self.start_rules, &self.rule_callback(TriggerKind::Start));
    }

    /// The rule of `rule` that this scenario keeps, if any.
    pub fn find_rule(&self, rule: &BackgroundTracingRule) -> Option<Rc<BackgroundTracingRule>> {
        find_rule(
            &[&self.start_rules, &self.stop_rules, &self.upload_rules],
            rule,
        )
    }

    /// `TracingScenarioBase::Disable`: uninstalls the start, stop and upload
    /// rules.
    fn disable_rules(&self) {
        uninstall_all(&[&self.start_rules, &self.stop_rules, &self.upload_rules]);
    }

    fn set_state(&self, new_state: NestedState) {
        self.current_state.set(new_state);
    }

    /// The callback that a rule of this scenario runs for `kind`.
    fn rule_callback(&self, kind: TriggerKind) -> RuleTriggeredCallback {
        let weak = self.weak_self.clone();
        Rc::new(move |rule: &BackgroundTracingRule| match weak.upgrade() {
            Some(scenario) => match kind {
                TriggerKind::Start => scenario.on_start_trigger(rule),
                TriggerKind::Stop => scenario.on_stop_trigger(rule),
                TriggerKind::Upload => scenario.on_upload_trigger(rule),
                TriggerKind::Setup => false,
            },
            None => false,
        })
    }

    fn trigger_hash(&self, rule: &BackgroundTracingRule) -> i32 {
        trigger_name_hash(self.services.host.as_ref(), &self.scenario_name, rule)
    }

    fn emit_trigger(&self, rule: &BackgroundTracingRule) {
        TriggersDataSource::emit_trigger(self.services.host.trigger_sink(), rule, None);
    }

    /// `OnStartTrigger`.
    fn on_start_trigger(&self, rule: &BackgroundTracingRule) -> bool {
        if self.current_state() != NestedState::Enabled {
            return false;
        }
        self.services.host.record_sparse_histogram(
            "Tracing.Background.Scenario.Trigger.Start",
            self.trigger_hash(rule),
        );
        uninstall_all(&[&self.start_rules]);
        install_all(&self.stop_rules, &self.rule_callback(TriggerKind::Stop));
        install_all(&self.upload_rules, &self.rule_callback(TriggerKind::Upload));
        if let (Some(me), Some(delegate)) = (self.weak_self.upgrade(), self.delegate.upgrade()) {
            delegate.on_nested_scenario_start(&me, rule);
        }
        self.set_state(NestedState::Active);
        true
    }

    /// `OnStopTrigger`.
    fn on_stop_trigger(&self, rule: &BackgroundTracingRule) -> bool {
        self.emit_trigger(rule);
        self.services.host.record_sparse_histogram(
            "Tracing.Background.Scenario.Trigger.Stop",
            self.trigger_hash(rule),
        );
        uninstall_all(&[&self.stop_rules]);
        self.set_state(NestedState::Stopping);
        if let (Some(me), Some(delegate)) = (self.weak_self.upgrade(), self.delegate.upgrade()) {
            delegate.on_nested_scenario_stop(&me);
        }
        true
    }

    /// `OnUploadTrigger`.
    fn on_upload_trigger(&self, rule: &BackgroundTracingRule) -> bool {
        self.emit_trigger(rule);
        self.services.host.record_sparse_histogram(
            "Tracing.Background.Scenario.Trigger.Upload",
            self.trigger_hash(rule),
        );
        uninstall_all(&[&self.stop_rules, &self.upload_rules]);
        self.set_state(NestedState::Disabled);
        if let (Some(me), Some(delegate)) = (self.weak_self.upgrade(), self.delegate.upgrade()) {
            delegate.on_nested_scenario_upload(&me, rule);
        }
        true
    }
}

/// The state of a [`TracingScenario`]. `TracingScenario::State` in the C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScenarioState {
    /// The scenario is disabled and no rule is installed.
    Disabled,
    /// The scenario is enabled and setup/start rules are installed.
    Enabled,
    /// The tracing session was setup and the scenario is ready to start.
    Setup,
    /// The tracing session is starting.
    Starting,
    /// The tracing session is recording.
    Recording,
    /// A stop rule was triggered and the tracing session is stopping.
    Stopping,
    /// An upload rule was triggered and the tracing session is finalizing.
    Finalizing,
    /// A nested upload rule was triggered and the tracing session is being
    /// cloned.
    Cloning,
}

/// `PendingTrigger`: a start trigger that is emitted once tracing starts.
struct PendingTrigger {
    rule: Rc<BackgroundTracingRule>,
    timestamp: TimeTicks,
}

/// The tracing session of a scenario. Dropping it clears its error callback
/// first, as the C++ `TracingSessionDeleter` does. Without that, perfetto
/// would call the callback when the session is deleted.
struct SessionHandle {
    session: Box<dyn TracingSession>,
}

impl SessionHandle {
    fn new(session: Box<dyn TracingSession>) -> Self {
        SessionHandle { session }
    }
}

impl Drop for SessionHandle {
    fn drop(&mut self) {
        self.session.set_on_error_callback(None);
    }
}

/// `TracingScenario::TraceReader`. Holds the session while its trace is read.
struct TraceReader {
    session: RefCell<Option<SessionHandle>>,
    trace_uuid: Cell<Token>,
    serialized_trace: RefCell<Vec<u8>>,
}

impl TraceReader {
    fn new(session: Option<SessionHandle>, trace_uuid: Token) -> Rc<Self> {
        Rc::new(TraceReader {
            session: RefCell::new(session),
            trace_uuid: Cell::new(trace_uuid),
            serialized_trace: RefCell::new(Vec::new()),
        })
    }

    /// `TraceReader::ReadTrace`. Reads the whole trace, then posts
    /// `on_finalizing_done` to the scenario. The read starts now.
    fn read_trace(
        reader: Rc<TraceReader>,
        scenario: Weak<TracingScenario>,
        host: Rc<dyn ScenarioHost>,
        triggered_rule: Rc<BackgroundTracingRule>,
    ) {
        let read_start_time = host.now();
        let callback_reader = reader.clone();
        let callback_host = host.clone();
        let mut guard = reader.session.borrow_mut();
        if let Some(handle) = guard.as_mut() {
            handle
                .session
                .read_trace(Box::new(move |data: &[u8], has_more: bool| {
                    if !data.is_empty() {
                        callback_reader
                            .serialized_trace
                            .borrow_mut()
                            .extend_from_slice(data);
                    }
                    if has_more {
                        return;
                    }
                    callback_host.record_medium_time(
                        "Tracing.Background.ReadTraceDuration",
                        callback_host.now() - read_start_time,
                    );
                    // The session and the trace are taken when the task runs, not
                    // here, since the session is still in its ReadTrace call.
                    let finish_reader = callback_reader.clone();
                    let scenario = scenario.clone();
                    let rule = triggered_rule.clone();
                    callback_host.post_task(Box::new(move || {
                        let session = finish_reader.session.borrow_mut().take();
                        let trace_uuid = finish_reader.trace_uuid.get();
                        let serialized =
                            std::mem::take(&mut *finish_reader.serialized_trace.borrow_mut());
                        if let Some(scenario) = scenario.upgrade() {
                            scenario.on_finalizing_done(trace_uuid, serialized, session, rule);
                        }
                    }));
                }));
        }
    }
}

/// Manages triggers and the tracing session of one field tracing scenario. It
/// allows several scenarios to be enabled and to watch for rules at once.
pub struct TracingScenario {
    weak_self: Weak<TracingScenario>,
    services: ScenarioServices,
    scenario_name: String,
    description: String,
    privacy_filtering_enabled: bool,
    is_local_scenario: bool,
    request_startup_tracing: bool,
    use_system_backend: bool,
    current_state: Cell<ScenarioState>,
    start_rules: Vec<Rc<BackgroundTracingRule>>,
    stop_rules: Vec<Rc<BackgroundTracingRule>>,
    upload_rules: Vec<Rc<BackgroundTracingRule>>,
    setup_rules: Vec<Rc<BackgroundTracingRule>>,
    nested_scenarios: RefCell<Vec<Rc<NestedTracingScenario>>>,
    active_scenario: RefCell<Option<Rc<NestedTracingScenario>>>,
    on_nested_stopped: CancelableTask,
    trace_config: RefCell<ScenarioTraceConfig>,
    scenario_delegate: Weak<dyn ScenarioDelegate>,
    tracing_session: RefCell<Option<SessionHandle>>,
    session_id: Cell<Token>,
    session_unguessable_name: RefCell<String>,
    pending_start_triggers: RefCell<Vec<PendingTrigger>>,
    triggered_rule: RefCell<Option<Rc<BackgroundTracingRule>>>,
}

impl TracingScenario {
    /// `TracingScenario::Create`. Returns `None` if the config is not valid.
    pub fn create(
        config: &ScenarioConfig,
        services: ScenarioServices,
        enable_privacy_filter: bool,
        is_local_scenario: bool,
        enable_package_name_filter: bool,
        request_startup_tracing: bool,
        scenario_delegate: Weak<dyn ScenarioDelegate>,
    ) -> Option<Rc<Self>> {
        // `Initialize`: first the trace config, then the nested scenarios, then
        // the rules.
        let mut trace_config = config.trace_config.clone();
        let enable_system_backend =
            config.use_system_backend && services.host.system_background_tracing_enabled();
        if !adapt_perfetto_config_for_chrome(
            &mut trace_config.config,
            enable_privacy_filter,
            enable_package_name_filter,
            enable_system_backend,
            services.host.services(),
            get_default_trace_buffer_size(),
        ) {
            return None;
        }
        let rule_host = &services.rule_host;
        let rules = create_rules(
            &config.start_rules,
            &config.stop_rules,
            &config.upload_rules,
            rule_host,
        )?;
        let mut setup = Vec::new();
        if !BackgroundTracingRule::append(&config.setup_rules, rule_host, &mut setup) {
            return None;
        }
        let scenario = Rc::new_cyclic(|weak| TracingScenario {
            weak_self: weak.clone(),
            services: services.clone(),
            scenario_name: config.scenario_name.clone(),
            description: config.scenario_description.clone(),
            privacy_filtering_enabled: enable_privacy_filter,
            is_local_scenario,
            request_startup_tracing,
            use_system_backend: config.use_system_backend,
            current_state: Cell::new(ScenarioState::Disabled),
            start_rules: rules.start,
            stop_rules: rules.stop,
            upload_rules: rules.upload,
            setup_rules: setup,
            nested_scenarios: RefCell::new(Vec::new()),
            active_scenario: RefCell::new(None),
            on_nested_stopped: CancelableTask::default(),
            trace_config: RefCell::new(trace_config),
            scenario_delegate,
            tracing_session: RefCell::new(None),
            session_id: Cell::new(Token::default()),
            session_unguessable_name: RefCell::new(String::new()),
            pending_start_triggers: RefCell::new(Vec::new()),
            triggered_rule: RefCell::new(None),
        });
        let mut nested = Vec::new();
        for nested_config in &config.nested_scenarios {
            let delegate: Weak<dyn NestedScenarioDelegate> = scenario.weak_self.clone();
            nested.push(NestedTracingScenario::create(
                nested_config,
                services.clone(),
                delegate,
            )?);
        }
        *scenario.nested_scenarios.borrow_mut() = nested;
        Some(scenario)
    }

    /// `description()`.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// `scenario_name()`.
    pub fn scenario_name(&self) -> &str {
        &self.scenario_name
    }

    /// `current_state()`.
    pub fn current_state(&self) -> ScenarioState {
        self.current_state.get()
    }

    /// `privacy_filter_enabled()`.
    pub fn privacy_filter_enabled(&self) -> bool {
        self.privacy_filtering_enabled
    }

    /// `is_local_scenario()`.
    pub fn is_local_scenario(&self) -> bool {
        self.is_local_scenario
    }

    /// `GetWeakPtr()`. A weak handle to this scenario.
    pub fn get_weak_ptr(&self) -> Weak<TracingScenario> {
        self.weak_self.clone()
    }

    /// `GetSessionID()`. The token of the session, set when it is set up.
    pub fn get_session_id(&self) -> Token {
        self.session_id.get()
    }

    /// `Disable()`. Disables an enabled but non-active scenario.
    ///
    /// # Panics
    ///
    /// Panics if the scenario is not Enabled, as the C++ `CHECK_EQ` does.
    pub fn disable(&self) {
        assert_eq!(self.current_state(), ScenarioState::Enabled);
        self.set_state(ScenarioState::Disabled);
        uninstall_all(&[&self.setup_rules]);
        self.disable_base_rules();
    }

    /// `Enable()`. Enables a disabled scenario.
    ///
    /// # Panics
    ///
    /// Panics if the scenario is not Disabled, as the C++ `CHECK_EQ` does.
    pub fn enable(&self) {
        assert_eq!(self.current_state(), ScenarioState::Disabled);
        self.set_state(ScenarioState::Enabled);
        install_all(&self.setup_rules, &self.rule_callback(TriggerKind::Setup));
        install_all(&self.start_rules, &self.rule_callback(TriggerKind::Start));
    }

    /// `Abort()`. Aborts an active scenario.
    ///
    /// # Panics
    ///
    /// Panics if the scenario is Disabled or Enabled, as the C++ `NOTREACHED`
    /// does: `Abort()` is only valid for active scenarios.
    pub fn abort(&self) {
        match self.current_state() {
            ScenarioState::Disabled | ScenarioState::Enabled => {
                panic!("Abort() is only valid for active scenarios");
            }
            ScenarioState::Stopping | ScenarioState::Finalizing => {
                // The session was already stopped. Uninstall the remaining
                // rules, and go to Stopping, so that `on_tracing_stop` discards
                // the trace without stopping the session twice.
                self.disable_base_rules();
                self.set_state(ScenarioState::Stopping);
            }
            ScenarioState::Setup => {
                // `on_stop_callback` is not registered until a start trigger, so
                // stopping the session would leave the scenario in Stopping. The
                // stop is posted instead, so that a caller that destroys the
                // scenario at once does not get `on_scenario_idle` synchronously.
                self.disable_base_rules();
                self.disable_nested_scenarios();
                self.set_state(ScenarioState::Stopping);
                let weak = self.weak_self.clone();
                self.services.host.post_task(Box::new(move || {
                    if let Some(scenario) = weak.upgrade() {
                        scenario.on_tracing_stop();
                    }
                }));
            }
            ScenarioState::Starting | ScenarioState::Recording | ScenarioState::Cloning => {
                // Stop the active session and discard its trace once
                // `on_tracing_stop` runs.
                self.disable_base_rules();
                self.disable_nested_scenarios();
                self.set_state(ScenarioState::Stopping);
                self.with_session(|session| session.stop());
            }
        }
    }

    /// `GenerateMetadataProto()`. Fills in the background tracing metadata.
    pub fn generate_metadata_proto(&self, metadata: &mut BackgroundTracingMetadata) {
        metadata.scenario_name_hash = Some(
            self.services
                .host
                .hash_field_trial_name(&self.scenario_name),
        );
        if let Some(rule) = self.triggered_rule.borrow().as_ref() {
            let mut triggered = TriggerRuleMetadata::default();
            rule.generate_metadata_proto(&mut triggered);
            metadata.triggered_rule = Some(triggered);
        }
    }
}

impl TracingScenario {
    /// `TracingScenarioBase::Disable`: uninstalls the start, stop and upload
    /// rules.
    fn disable_base_rules(&self) {
        uninstall_all(&[&self.start_rules, &self.stop_rules, &self.upload_rules]);
    }

    fn set_state(&self, new_state: ScenarioState) {
        if matches!(
            new_state,
            ScenarioState::Enabled | ScenarioState::Disabled | ScenarioState::Cloning
        ) {
            if matches!(new_state, ScenarioState::Enabled | ScenarioState::Disabled) {
                assert!(self.tracing_session.borrow().is_none());
            }
            assert!(self.active_scenario.borrow().is_none());
            for scenario in self.nested_list() {
                assert_eq!(scenario.current_state(), NestedState::Disabled);
            }
        }
        if matches!(new_state, ScenarioState::Disabled | ScenarioState::Stopping) {
            self.pending_start_triggers.borrow_mut().clear();
        }
        self.current_state.set(new_state);
    }

    /// The nested scenarios, as a copy so that no borrow is held while they
    /// run.
    fn nested_list(&self) -> Vec<Rc<NestedTracingScenario>> {
        self.nested_scenarios.borrow().clone()
    }

    fn delegate(&self) -> Option<Rc<dyn ScenarioDelegate>> {
        self.scenario_delegate.upgrade()
    }

    /// Runs `f` on the tracing session, if there is one.
    fn with_session<R>(&self, f: impl FnOnce(&mut dyn TracingSession) -> R) -> Option<R> {
        let mut guard = self.tracing_session.borrow_mut();
        guard.as_mut().map(|handle| f(handle.session.as_mut()))
    }

    /// The callback that a rule of this scenario runs for `kind`.
    fn rule_callback(&self, kind: TriggerKind) -> RuleTriggeredCallback {
        let weak = self.weak_self.clone();
        Rc::new(move |rule: &BackgroundTracingRule| match weak.upgrade() {
            Some(scenario) => match kind {
                TriggerKind::Setup => scenario.on_setup_trigger(),
                TriggerKind::Start => scenario.on_start_trigger(Some(rule)),
                TriggerKind::Stop => scenario.on_stop_trigger(rule),
                TriggerKind::Upload => scenario.on_upload_trigger(rule),
            },
            None => false,
        })
    }

    /// The rule of `rule` that this scenario keeps, if any.
    fn own_rule(&self, rule: &BackgroundTracingRule) -> Option<Rc<BackgroundTracingRule>> {
        find_rule(
            &[
                &self.start_rules,
                &self.stop_rules,
                &self.upload_rules,
                &self.setup_rules,
            ],
            rule,
        )
    }

    fn trigger_hash(&self, rule: &BackgroundTracingRule) -> i32 {
        trigger_name_hash(self.services.host.as_ref(), &self.scenario_name, rule)
    }

    fn emit_trigger(&self, rule: &BackgroundTracingRule, timestamp: Option<TimeTicks>) {
        TriggersDataSource::emit_trigger(self.services.host.trigger_sink(), rule, timestamp);
    }

    /// `GetBackendType()`.
    fn get_backend_type(&self) -> BackendType {
        if self.services.host.has_perfetto_traced_process() {
            return if self.use_system_backend
                && self.services.host.system_background_tracing_enabled()
            {
                BackendType::System
            } else {
                BackendType::Custom
            };
        }
        BackendType::InProcess
    }

    /// `CreateTracingSession()`.
    fn create_tracing_session(&self) -> Box<dyn TracingSession> {
        debug_assert!(
            !self.use_system_backend || self.services.host.system_background_tracing_enabled()
        );
        self.services
            .host
            .new_tracing_session(self.get_backend_type())
    }

    /// `SetupTracingSession()`.
    fn setup_tracing_session(&self) {
        assert!(self.tracing_session.borrow().is_none());
        let session = self.create_tracing_session();
        let session_id = self.services.host.random_token();
        self.session_id.set(session_id);
        let unique_name = self.services.host.new_unguessable_token_string();
        *self.session_unguessable_name.borrow_mut() = unique_name.clone();
        let config = {
            let mut config = self.trace_config.borrow_mut();
            config.trace_uuid = Some(session_id);
            config.unique_session_name = Some(unique_name);
            config.clone()
        };
        let mut handle = SessionHandle::new(session);
        handle.session.setup(&config);
        let host = self.services.host.clone();
        let weak = self.weak_self.clone();
        handle.session.set_on_start_callback(Some(Box::new(move || {
            let weak = weak.clone();
            host.post_task(Box::new(move || {
                if let Some(scenario) = weak.upgrade() {
                    scenario.on_tracing_start();
                }
            }));
        })));
        let host = self.services.host.clone();
        let weak = self.weak_self.clone();
        handle
            .session
            .set_on_error_callback(Some(Box::new(move |error| {
                let weak = weak.clone();
                host.post_task(Box::new(move || {
                    if let Some(scenario) = weak.upgrade() {
                        scenario.on_tracing_error(error);
                    }
                }));
            })));
        *self.tracing_session.borrow_mut() = Some(handle);
    }

    /// `DisableNestedScenarios()`.
    fn disable_nested_scenarios(&self) {
        let active = self.active_scenario.borrow_mut().take();
        if let Some(active) = active {
            assert!(matches!(
                self.current_state(),
                ScenarioState::Recording | ScenarioState::Starting | ScenarioState::Stopping
            ));
            self.on_nested_stopped.cancel();
            active.disable();
        } else if matches!(
            self.current_state(),
            ScenarioState::Recording | ScenarioState::Setup | ScenarioState::Starting
        ) {
            for scenario in self.nested_list() {
                scenario.disable();
            }
        }
    }

    /// `OnSetupTrigger`. Installs the stop and upload rules, and the nested
    /// scenarios, then sets up the session.
    fn on_setup_trigger(&self) -> bool {
        // Skip this scenario if it requires the system backend, but the system
        // backend is unavailable (a configuration error).
        if self.use_system_backend && !self.services.host.system_background_tracing_enabled() {
            return false;
        }
        let Some(delegate) = self.delegate() else {
            return false;
        };
        let Some(me) = self.weak_self.upgrade() else {
            return false;
        };
        if !delegate.on_scenario_active(&me) {
            return false;
        }
        uninstall_all(&[&self.setup_rules]);
        install_all(&self.stop_rules, &self.rule_callback(TriggerKind::Stop));
        install_all(&self.upload_rules, &self.rule_callback(TriggerKind::Upload));
        for scenario in self.nested_list() {
            scenario.enable();
        }
        self.set_state(ScenarioState::Setup);
        self.setup_tracing_session();
        true
    }

    /// `OnStartTrigger`. `rule` is `None` when the start is not caused by a
    /// rule of this scenario.
    fn on_start_trigger(&self, rule: Option<&BackgroundTracingRule>) -> bool {
        if let Some(rule) = rule {
            self.services.host.record_sparse_histogram(
                "Tracing.Background.Scenario.Trigger.Start",
                self.trigger_hash(rule),
            );
        }
        if self.current_state() == ScenarioState::Enabled {
            // Move to setup before starting the session below.
            if !self.on_setup_trigger() {
                return false;
            }
        } else if self.current_state() != ScenarioState::Setup {
            return false;
        }

        uninstall_all(&[&self.start_rules]);
        self.set_state(ScenarioState::Starting);

        if let Some(rule) = rule {
            // The start trigger is emitted in `on_tracing_start`, so that the
            // trigger packet is not dropped when tracing starts asynchronously.
            if let Some(owned) = self.own_rule(rule) {
                self.pending_start_triggers
                    .borrow_mut()
                    .push(PendingTrigger {
                        rule: owned,
                        timestamp: self.services.host.now(),
                    });
            }
        }

        let backend_type = self.get_backend_type();
        let trace_config = self.trace_config.borrow().clone();
        if self.request_startup_tracing && backend_type == BackendType::Custom {
            self.services
                .host
                .setup_startup_tracing_blocking(&trace_config, STARTUP_TRACING_TIMEOUT_MS);
        }

        let host = self.services.host.clone();
        let weak = self.weak_self.clone();
        self.with_session(|session| {
            session.set_on_stop_callback(Some(Box::new(move || {
                let weak = weak.clone();
                host.post_task(Box::new(move || {
                    if let Some(scenario) = weak.upgrade() {
                        scenario.on_tracing_stop();
                    }
                }));
            })));
        });

        // Avoid `start_blocking` when a server-supplied config requests deferred
        // or trigger-started tracing, or when already on Perfetto's sequence,
        // since each of those would deadlock.
        let mut start_blocking = false;
        if self.request_startup_tracing
            && backend_type == BackendType::InProcess
            && rule.is_some_and(|rule| rule.is_startup())
            && !trace_config.deferred_start
            && !trace_config.start_tracing_trigger
        {
            start_blocking = self
                .services
                .host
                .perfetto_task_runner_is_on_other_sequence();
        }
        self.with_session(|session| {
            if start_blocking {
                session.start_blocking();
            } else {
                session.start();
            }
        });
        true
    }

    /// `OnStopTrigger`.
    fn on_stop_trigger(&self, rule: &BackgroundTracingRule) -> bool {
        self.emit_trigger(rule, None);
        self.services.host.record_sparse_histogram(
            "Tracing.Background.Scenario.Trigger.Stop",
            self.trigger_hash(rule),
        );
        uninstall_all(&[&self.stop_rules]);
        let active = self.active_scenario.borrow_mut().take();
        if let Some(active) = active {
            self.on_nested_stopped.cancel();
            active.disable();
        } else {
            for scenario in self.nested_list() {
                scenario.disable();
            }
        }
        if self.current_state() == ScenarioState::Setup {
            assert!(self.active_scenario.borrow().is_none());
            // Tear down the session, since tracing has not started yet.
            uninstall_all(&[&self.upload_rules, &self.start_rules]);
            let session = self.tracing_session.borrow_mut().take();
            drop(session);
            self.set_state(ScenarioState::Disabled);
            if let Some(delegate) = self.delegate() {
                if let Some(me) = self.weak_self.upgrade() {
                    delegate.on_scenario_idle(&me);
                }
            }
            return true;
        } else if self.current_state() == ScenarioState::Starting {
            uninstall_all(&[&self.upload_rules]);
        }
        self.with_session(|session| session.stop());
        self.set_state(ScenarioState::Stopping);
        true
    }

    /// `OnUploadTrigger`.
    fn on_upload_trigger(&self, rule: &BackgroundTracingRule) -> bool {
        self.emit_trigger(rule, None);
        self.services.host.record_sparse_histogram(
            "Tracing.Background.Scenario.Trigger.Upload",
            self.trigger_hash(rule),
        );
        uninstall_all(&[&self.stop_rules, &self.upload_rules]);
        self.disable_nested_scenarios();
        // Setup is ignored.
        if self.current_state() == ScenarioState::Setup {
            uninstall_all(&[&self.start_rules]);
            let session = self.tracing_session.borrow_mut().take();
            drop(session);
            self.set_state(ScenarioState::Disabled);
            if let Some(delegate) = self.delegate() {
                if let Some(me) = self.weak_self.upgrade() {
                    delegate.on_scenario_idle(&me);
                }
            }
            return true;
        } else if self.current_state() == ScenarioState::Starting {
            self.set_state(ScenarioState::Stopping);
            self.with_session(|session| session.stop());
            return true;
        }
        assert!(matches!(
            self.current_state(),
            ScenarioState::Recording | ScenarioState::Stopping | ScenarioState::Cloning
        ));
        *self.triggered_rule.borrow_mut() = self.own_rule(rule);
        if self.current_state() != ScenarioState::Stopping {
            self.with_session(|session| session.stop());
        }
        self.set_state(ScenarioState::Finalizing);
        true
    }

    /// `OnTracingError`.
    fn on_tracing_error(&self, error: TracingError) {
        if self.tracing_session.borrow().is_none() {
            assert!(matches!(
                self.current_state(),
                ScenarioState::Disabled | ScenarioState::Enabled
            ));
            return;
        }
        uninstall_all(&[&self.start_rules, &self.stop_rules, &self.upload_rules]);
        self.disable_nested_scenarios();
        self.set_state(ScenarioState::Stopping);
        self.with_session(|session| session.stop());
        if let Some(delegate) = self.delegate() {
            if let Some(me) = self.weak_self.upgrade() {
                delegate.on_scenario_error(&me, error);
            }
        }
    }

    /// `OnTracingStart`.
    fn on_tracing_start(&self) {
        self.set_state(ScenarioState::Recording);
        let pending = std::mem::take(&mut *self.pending_start_triggers.borrow_mut());
        for trigger in &pending {
            self.emit_trigger(&trigger.rule, Some(trigger.timestamp));
        }
        if let Some(delegate) = self.delegate() {
            if let Some(me) = self.weak_self.upgrade() {
                delegate.on_scenario_recording(&me);
            }
        }
    }

    /// `OnTracingStop`.
    fn on_tracing_stop(&self) {
        if !matches!(
            self.current_state(),
            ScenarioState::Stopping | ScenarioState::Finalizing
        ) {
            // Tracing was stopped internally.
            assert!(matches!(
                self.current_state(),
                ScenarioState::Setup
                    | ScenarioState::Starting
                    | ScenarioState::Recording
                    | ScenarioState::Cloning
            ));
            uninstall_all(&[&self.start_rules, &self.stop_rules]);
        }
        uninstall_all(&[&self.upload_rules]);
        self.disable_nested_scenarios();
        let mut should_upload = self.current_state() == ScenarioState::Finalizing;
        let session = self.tracing_session.borrow_mut().take();
        self.set_state(ScenarioState::Disabled);
        if let Some(delegate) = self.delegate() {
            if let Some(me) = self.weak_self.upgrade() {
                if !delegate.on_scenario_idle(&me) {
                    should_upload = false;
                }
            }
        }
        let triggered = self.triggered_rule.borrow().clone();
        match (should_upload, triggered) {
            (true, Some(rule)) => {
                let reader = TraceReader::new(session, self.session_id.get());
                TraceReader::read_trace(
                    reader,
                    self.weak_self.clone(),
                    self.services.host.clone(),
                    rule,
                );
            }
            _ => drop(session),
        }
    }

    /// `OnTracingCloned`.
    fn on_tracing_cloned(&self) {
        if self.current_state() == ScenarioState::Cloning {
            self.set_state(ScenarioState::Recording);
        }
        if !matches!(
            self.current_state(),
            ScenarioState::Starting | ScenarioState::Recording
        ) {
            // Tracing was stopped.
            return;
        }
        // All nested scenarios are re-enabled.
        for scenario in self.nested_list() {
            scenario.enable();
        }
    }

    /// `OnFinalizingDone`. Drops the session, and gives the trace to the
    /// delegate.
    fn on_finalizing_done(
        &self,
        trace_uuid: Token,
        serialized_trace: Vec<u8>,
        session: Option<SessionHandle>,
        triggered_rule: Rc<BackgroundTracingRule>,
    ) {
        drop(session);
        if let Some(delegate) = self.delegate() {
            if let Some(me) = self.weak_self.upgrade() {
                delegate.save_trace(&me, trace_uuid, &triggered_rule, serialized_trace);
            }
        }
    }
}

impl NestedScenarioDelegate for TracingScenario {
    /// `OnNestedScenarioStart`.
    fn on_nested_scenario_start(
        &self,
        active_scenario: &Rc<NestedTracingScenario>,
        triggered_rule: &BackgroundTracingRule,
    ) {
        assert!(self.active_scenario.borrow().is_none());
        let trigger_time = self.services.host.now();
        *self.active_scenario.borrow_mut() = Some(active_scenario.clone());
        // Other nested scenarios are disabled.
        for scenario in self.nested_list() {
            if Rc::ptr_eq(&scenario, active_scenario) {
                continue;
            }
            scenario.disable();
        }
        // If in Setup, the tracing session is started.
        if self.current_state() == ScenarioState::Setup {
            self.on_start_trigger(None);
        }
        if self.current_state() == ScenarioState::Recording {
            self.emit_trigger(triggered_rule, Some(trigger_time));
        } else if let Some(rule) = active_scenario.find_rule(triggered_rule) {
            self.pending_start_triggers
                .borrow_mut()
                .push(PendingTrigger {
                    rule,
                    timestamp: trigger_time,
                });
        }
    }

    /// `OnNestedScenarioStop`. The stop runs as a posted task, in case an upload
    /// trigger fires in the same task.
    fn on_nested_scenario_stop(&self, nested_scenario: &Rc<NestedTracingScenario>) {
        assert!(self
            .active_scenario
            .borrow()
            .as_ref()
            .is_some_and(|active| Rc::ptr_eq(active, nested_scenario)));
        let weak = self.weak_self.clone();
        let nested = nested_scenario.clone();
        let task = Box::new(move || {
            let Some(me) = weak.upgrade() else {
                return;
            };
            assert_eq!(nested.current_state(), NestedState::Stopping);
            assert!(matches!(
                me.current_state(),
                ScenarioState::Recording | ScenarioState::Starting
            ));
            assert!(me
                .active_scenario
                .borrow()
                .as_ref()
                .is_some_and(|active| Rc::ptr_eq(active, &nested)));
            nested.disable();
            *me.active_scenario.borrow_mut() = None;
            // All nested scenarios are re-enabled.
            for scenario in me.nested_list() {
                scenario.enable();
            }
        });
        let task = self.on_nested_stopped.reset(task);
        self.services.host.post_task(task);
    }

    /// `OnNestedScenarioUpload`. Clones the trace of the session, then reads it.
    fn on_nested_scenario_upload(
        &self,
        nested_scenario: &Rc<NestedTracingScenario>,
        triggered_rule: &BackgroundTracingRule,
    ) {
        debug_assert!(self
            .active_scenario
            .borrow()
            .as_ref()
            .is_some_and(|active| Rc::ptr_eq(active, nested_scenario)));
        assert_eq!(nested_scenario.current_state(), NestedState::Disabled);
        assert!(matches!(
            self.current_state(),
            ScenarioState::Starting | ScenarioState::Recording
        ));

        self.on_nested_stopped.cancel();
        *self.active_scenario.borrow_mut() = None;
        self.set_state(ScenarioState::Cloning);
        // Skip cloning if the trace isn't allowed to save or is still starting.
        let cloning_allowed = match (self.delegate(), self.weak_self.upgrade()) {
            (Some(delegate), Some(me)) => delegate.on_scenario_cloned(&me),
            _ => false,
        };
        if self.current_state() == ScenarioState::Starting || !cloning_allowed {
            self.on_tracing_cloned();
            return;
        }
        let Some(rule) = nested_scenario.find_rule(triggered_rule) else {
            self.on_tracing_cloned();
            return;
        };
        let cloned_session = self.create_tracing_session();
        let reader = TraceReader::new(Some(SessionHandle::new(cloned_session)), Token::default());
        let unique_session_name = self.session_unguessable_name.borrow().clone();
        let weak = self.weak_self.clone();
        let host = self.services.host.clone();
        let callback_reader = reader.clone();
        let mut guard = reader.session.borrow_mut();
        if let Some(handle) = guard.as_mut() {
            handle.session.clone_trace(
                CloneTraceArgs {
                    unique_session_name,
                },
                Box::new(move |args: CloneTraceCallbackArgs| {
                    let post_weak = weak.clone();
                    host.post_task(Box::new(move || {
                        if let Some(me) = post_weak.upgrade() {
                            me.on_tracing_cloned();
                        }
                    }));
                    if !args.success {
                        return;
                    }
                    callback_reader.trace_uuid.set(Token {
                        high: args.uuid_lsb,
                        low: args.uuid_msb,
                    });
                    TraceReader::read_trace(
                        callback_reader.clone(),
                        weak.clone(),
                        host.clone(),
                        rule.clone(),
                    );
                }),
            );
        }
    }
}
