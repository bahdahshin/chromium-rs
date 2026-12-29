// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `manifest_validation_unittest.cc`, run against a fake of the
//! browser around the validator.
//!
//! The C++ fixture runs the validator inside the manifest broker: the broker
//! state, the asset manager, the model client and the service process. Those
//! classes are not in this crate. The fake here keeps the parts that the
//! validator relies on:
//!
//! - the access controller state, in a fake local state that survives a
//!   restart. Its rules are those of `OnDeviceModelAccessController` for the
//!   three calls of [`ManifestValidationHost`];
//! - the installation of the model. It is available for a use case once the
//!   scenario has a validation task, and the free disk space is enough for
//!   `is_free_disk_space_sufficient_for_on_device_model_install`. A
//!   `ModelClient` is built for it, so that the validator gets a real weak
//!   pointer to a client;
//! - the service. A validation session answers its prompts after the delay
//!   that the test sets. A crash ends the session, so its late answers are
//!   dropped, as they are in C++ once the pipes are gone;
//! - the task runner, with a mock clock.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{pipe, PendingReceiver};
use chromium_mojom::components::optimization_guide::public::mojom::model_broker as mojom;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::ModelSolution;
use chromium_mojom::mojo::public::mojom::base::proto_wrapper::ProtoWrapper;
use chromium_proto::components::optimization_guide::proto::manifest::ValidationTask;
use chromium_proto::components::optimization_guide::proto::on_device_model_execution_config::{
    OnDeviceModelExecutionOutputConfig, OnDeviceModelValidationConfig, ValidationPrompt,
};
use components_optimization_guide_s12::on_device_context::{BitmapToMojom, OnDeviceOptions};
use components_optimization_guide_s13::model_broker_client::{
    ClientCallback, ModelClient, SessionEnv, SessionFactory,
};
use components_optimization_guide_s2::on_device_model_validator::{
    OnDeviceModelValidationResult, ValidationSession,
};
use components_optimization_guide_s3::on_device_capability::OnDeviceSession;
use components_optimization_guide_s3::response_parser::ResponseParser;
use components_optimization_guide_s9::byte_size::{gib, ByteSize};
use components_optimization_guide_s9::disk_space_status::is_free_disk_space_sufficient_for_on_device_model_install;
use components_optimization_guide_s9::on_device_model_feature_adapter::ResponseParserFactory;

use super::{ManifestValidationHost, ManifestValidator};

/// The validation state of the access controller, as it is stored in local
/// state. An absent result means that nothing was stored.
#[derive(Clone, Default)]
struct StoredState {
    version: String,
    result: Option<OnDeviceModelValidationResult>,
    attempt_count: i32,
}

/// The number of attempts of the default feature, `on_device_model_validation`
/// with its default attempt count of 3.
const MAX_ATTEMPTS: i32 = 3;

/// The messages of a session that reach the validator.
enum SessionEvent {
    Response(String),
    Complete,
    ResponderDisconnect,
}

/// A task that runs at a time of the mock clock.
struct ScheduledTask {
    due_micros: i64,
    seq: u64,
    run: Box<dyn FnOnce()>,
}

/// The fake browser around the validator. It is shared with the sessions.
struct World {
    me: Weak<World>,
    queue: TaskQueue,

    // The access controller's local state, which survives a restart.
    prefs: RefCell<Option<StoredState>>,
    feature_enabled: Cell<bool>,
    validation_delay: Cell<TimeDelta>,

    // The manifest, the model install and the free disk space.
    scenario: RefCell<Option<ValidationTask>>,
    free_disk_space: RefCell<ByteSize>,
    client: RefCell<Option<Rc<ModelClient>>>,
    solution_receiver: RefCell<Option<PendingReceiver<dyn ModelSolution>>>,
    waiters: RefCell<Vec<ClientCallback>>,

    // The service.
    execute_delay: Cell<TimeDelta>,
    execute_result: RefCell<Option<Vec<String>>>,
    live_session: Cell<u64>,
    session_count: Cell<u64>,
    events: RefCell<VecDeque<SessionEvent>>,
    launched: Cell<bool>,

    // The clock and the tasks.
    now_micros: Cell<i64>,
    seq: Cell<u64>,
    tasks: RefCell<Vec<ScheduledTask>>,

    /// How many results the validator has reported.
    finished_count: Cell<u32>,
}

impl World {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|me| World {
            me: me.clone(),
            queue: TaskQueue::default(),
            prefs: RefCell::new(None),
            feature_enabled: Cell::new(true),
            // `ScopedModelBrokerFeatureList` of the C++ fixture sets the delay to zero.
            validation_delay: Cell::new(TimeDelta::default()),
            scenario: RefCell::new(None),
            free_disk_space: RefCell::new(gib(100)),
            client: RefCell::new(None),
            solution_receiver: RefCell::new(None),
            waiters: RefCell::new(Vec::new()),
            execute_delay: Cell::new(TimeDelta::default()),
            execute_result: RefCell::new(None),
            live_session: Cell::new(0),
            session_count: Cell::new(0),
            events: RefCell::new(VecDeque::new()),
            launched: Cell::new(false),
            now_micros: Cell::new(0),
            seq: Cell::new(0),
            tasks: RefCell::new(Vec::new()),
            finished_count: Cell::new(0),
        })
    }

    fn load_state(&self) -> StoredState {
        self.prefs.borrow().clone().unwrap_or_default()
    }

    fn save_state(&self, state: StoredState) {
        *self.prefs.borrow_mut() = Some(state);
    }

    /// The result that the test reads from local state.
    fn stored_result(&self) -> Option<OnDeviceModelValidationResult> {
        self.prefs.borrow().as_ref().and_then(|state| state.result)
    }

    /// Makes the model client available if the model can be installed. The
    /// waiting callbacks run with a weak pointer to it.
    fn request_assets(&self) {
        if self.scenario.borrow().is_none() {
            return;
        }
        let free = *self.free_disk_space.borrow();
        if !is_free_disk_space_sufficient_for_on_device_model_install(free) {
            return;
        }
        let existing = self.client.borrow().clone();
        let client = match existing {
            Some(client) => client,
            None => {
                let client = self.make_client();
                *self.client.borrow_mut() = Some(Rc::clone(&client));
                client
            }
        };
        let waiters = std::mem::take(&mut *self.waiters.borrow_mut());
        for callback in waiters {
            callback(Rc::downgrade(&client));
        }
    }

    /// Builds the model client of the solution, as `ModelSubscriberImpl`
    /// does when the solution arrives.
    fn make_client(&self) -> Rc<ModelClient> {
        let (remote, receiver) = pipe::<dyn ModelSolution>(&self.queue);
        // The receiver stays open, so the client does not see a disconnect.
        *self.solution_receiver.borrow_mut() = Some(receiver);
        let bitmap_to_mojom: BitmapToMojom = Rc::new(|_bitmap| Default::default());
        let response_parser_factory: Rc<dyn ResponseParserFactory> = Rc::new(
            |_config: &OnDeviceModelExecutionOutputConfig| -> Option<Box<dyn ResponseParser>> {
                None
            },
        );
        let env = Rc::new(SessionEnv {
            factory: Rc::new(NoSessionFactory),
            task_queue: self.queue.clone(),
            histograms: Histograms::default(),
            bitmap_to_mojom,
            response_parser_factory,
        });
        let config = mojom::ModelSolutionConfig {
            feature_config: ProtoWrapper {
                proto_name: String::new(),
                smuggled: Vec::new(),
            },
            model_versions: ProtoWrapper {
                proto_name: String::new(),
                smuggled: Vec::new(),
            },
            model_capabilities: Default::default(),
            supports_decision_sessions: false,
        };
        ModelClient::new(remote, config, Default::default(), None, env)
    }

    fn schedule(&self, delay: TimeDelta, run: Box<dyn FnOnce()>) {
        let seq = self.seq.get();
        self.seq.set(seq + 1);
        let due_micros = self.now_micros.get() + delay.in_micros();
        self.tasks.borrow_mut().push(ScheduledTask {
            due_micros,
            seq,
            run,
        });
    }

    /// Runs the earliest task that is due by `until`, or any task when `until`
    /// is `None`. Returns false when there is none.
    fn run_next(&self, until: Option<i64>) -> bool {
        let next = {
            let mut tasks = self.tasks.borrow_mut();
            let index = tasks
                .iter()
                .enumerate()
                .filter(|(_, task)| until.is_none_or(|limit| task.due_micros <= limit))
                .min_by_key(|(_, task)| (task.due_micros, task.seq))
                .map(|(index, _)| index);
            index.map(|index| tasks.remove(index))
        };
        let Some(task) = next else {
            return false;
        };
        if task.due_micros > self.now_micros.get() {
            self.now_micros.set(task.due_micros);
        }
        (task.run)();
        true
    }

    /// The service crashes: the session's responder pipe disconnects, and the
    /// answers that are still on their way are lost.
    fn crash_service(&self) {
        let live = self.live_session.replace(0);
        self.events.borrow_mut().clear();
        if live != 0 {
            self.events
                .borrow_mut()
                .push_back(SessionEvent::ResponderDisconnect);
        }
    }

    /// The browser shuts down: the service goes away with all its sessions.
    fn shut_down(&self) {
        self.live_session.set(0);
        self.events.borrow_mut().clear();
        self.tasks.borrow_mut().clear();
        self.waiters.borrow_mut().clear();
        *self.client.borrow_mut() = None;
        *self.solution_receiver.borrow_mut() = None;
    }

    /// The answers of a session. They are dropped unless the session is still
    /// the live one.
    fn push_session_answers(&self, session_id: u64, chunks: Vec<String>) {
        if self.live_session.get() != session_id {
            return;
        }
        let mut events = self.events.borrow_mut();
        for chunk in chunks {
            events.push_back(SessionEvent::Response(chunk));
        }
        events.push_back(SessionEvent::Complete);
    }
}

impl ManifestValidationHost for World {
    fn has_remaining_validation_attempts(&self, version: &str) -> bool {
        if !self.feature_enabled.get() {
            return false;
        }
        let mut state = self.load_state();
        if state.version != version {
            state = StoredState::default();
        }
        // Don't need to re-validate on success.
        if state.result == Some(OnDeviceModelValidationResult::Success) {
            return false;
        }
        state.attempt_count < MAX_ATTEMPTS
    }

    fn maybe_begin_validation(&self, version: &str) -> bool {
        if !self.feature_enabled.get() {
            return false;
        }
        let mut state = self.load_state();
        if state.version != version {
            state = StoredState::default();
        }
        // Don't need to re-validate on success.
        if state.result == Some(OnDeviceModelValidationResult::Success) {
            return false;
        }
        state.attempt_count = state.attempt_count.saturating_add(1);
        state.version = version.to_owned();
        state.result = Some(OnDeviceModelValidationResult::Pending);
        let started = state.attempt_count <= MAX_ATTEMPTS;
        self.save_state(state);
        started
    }

    fn on_validation_finished(&self, result: OnDeviceModelValidationResult) {
        let mut state = self.load_state();
        state.result = Some(result);
        self.save_state(state);
        self.finished_count.set(self.finished_count.get() + 1);
    }

    fn wait_for_client(&self, _use_case: &str, callback: ClientCallback) {
        // The validator only waits again when it starts over, which cancels
        // the session of the previous validation, as the C++ validator does
        // when it resets its validator. The scenarios use one use case, "test".
        self.live_session.set(0);
        let client = self.client.borrow().clone();
        match client {
            Some(client) => callback(Rc::downgrade(&client)),
            None => self.waiters.borrow_mut().push(callback),
        }
    }

    fn validation_delay(&self) -> TimeDelta {
        self.validation_delay.get()
    }

    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>) {
        self.schedule(delay, task);
    }

    fn create_validation_session(&self, _client: &ModelClient) -> Box<dyn ValidationSession> {
        self.launched.set(true);
        let session_id = self.session_count.get() + 1;
        self.session_count.set(session_id);
        self.live_session.set(session_id);
        let world = self
            .me
            .upgrade()
            .expect("the fake browser outlives its validators");
        Box::new(FakeSession {
            world,
            context: Vec::new(),
            session_id,
        })
    }
}

/// The session factory of the client. The validation sessions come from the
/// host, so the client makes no sessions in these tests.
struct NoSessionFactory;

impl SessionFactory for NoSessionFactory {
    fn create_session(
        &self,
        _feature: mojom::OnDeviceFeature,
        _options: OnDeviceOptions,
    ) -> Box<dyn OnDeviceSession> {
        unreachable!("the validation tests make no sessions through the model client")
    }
}

/// A validation session of the fake service. Its answers are the test's
/// configured result, or else the prompts that it was given.
struct FakeSession {
    world: Rc<World>,
    context: Vec<String>,
    session_id: u64,
}

impl ValidationSession for FakeSession {
    fn clone_session(&mut self) -> Box<dyn ValidationSession> {
        Box::new(FakeSession {
            world: Rc::clone(&self.world),
            context: self.context.clone(),
            session_id: self.session_id,
        })
    }

    fn append_text(&mut self, text: &str) {
        self.context.push(text.to_owned());
    }

    fn generate(&mut self, _max_output_tokens: u32) {
        let configured = self.world.execute_result.borrow().clone();
        let chunks: Vec<String> = match configured {
            Some(chunks) => chunks,
            None => self
                .context
                .iter()
                .filter(|text| !text.is_empty())
                .cloned()
                .collect(),
        };
        let delay = self.world.execute_delay.get();
        let world = Rc::clone(&self.world);
        let session_id = self.session_id;
        self.world.schedule(
            delay,
            Box::new(move || world.push_session_answers(session_id, chunks)),
        );
    }
}

/// The scenario's validation task, as `BuildValidationScenario` makes it.
fn scenario_task(version: &str, has_prompts: bool) -> ValidationTask {
    let config = has_prompts.then(|| OnDeviceModelValidationConfig {
        validation_prompts: vec![ValidationPrompt {
            prompt: Some("hello".to_owned()),
            expected_output: Some("matching".to_owned()),
            unknown_fields: Vec::new(),
        }],
        unknown_fields: Vec::new(),
    });
    ValidationTask {
        version: version.to_owned(),
        use_case: "test".to_owned(),
        config,
        unknown_fields: Vec::new(),
    }
}

/// The test fixture: the fake browser, and the validator that runs in it.
struct Fixture {
    world: Rc<World>,
    validator: Option<ManifestValidator>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            world: World::new(),
            validator: None,
        }
    }

    /// `BuildValidationScenario`: sets the manifest's validation task. A
    /// running validator gets the new task, as it does from the broker.
    fn build_scenario(&mut self, version: &str, has_prompts: bool) {
        let task = scenario_task(version, has_prompts);
        *self.world.scenario.borrow_mut() = Some(task.clone());
        if let Some(validator) = self.validator.as_mut() {
            validator.maybe_execute_validation_task(&task);
        }
    }

    /// `Startup()`: the validator starts with the task of the manifest.
    fn startup(&mut self) {
        if self.validator.is_some() {
            return;
        }
        let host: Rc<dyn ManifestValidationHost> = self.world.clone();
        let mut validator = ManifestValidator::new(host);
        let task = self.world.scenario.borrow().clone();
        if let Some(task) = task {
            validator.maybe_execute_validation_task(&task);
        }
        self.validator = Some(validator);
        self.pump();
    }

    /// `SimulateShutdown()`.
    fn simulate_shutdown(&mut self) {
        self.validator = None;
        self.world.shut_down();
    }

    /// `RequestAssetsFor("test")`.
    fn request_assets(&mut self) {
        self.world.request_assets();
        self.pump();
    }

    /// `CrashService()`.
    fn crash_service(&mut self) {
        self.world.crash_service();
        self.pump();
    }

    /// `RunUntilIdle()`: runs the tasks that are due now.
    fn run_until_idle(&mut self) {
        let now = self.world.now_micros.get();
        while self.world.run_next(Some(now)) {
            self.pump();
        }
        self.pump();
    }

    /// `FastForwardBy(delta)`.
    fn fast_forward_by(&mut self, delta: TimeDelta) {
        let target = self.world.now_micros.get() + delta.in_micros();
        while self.world.run_next(Some(target)) {
            self.pump();
        }
        self.world.now_micros.set(target);
        self.pump();
    }

    /// `FastForwardUntilNoTasksRemain()`.
    fn fast_forward_until_no_tasks_remain(&mut self) {
        while self.world.run_next(None) {
            self.pump();
        }
        self.pump();
    }

    /// Delivers the answers of the live session to the validator, in order.
    /// The validator reports its result to the world, which is why the
    /// validator is dropped here once it has finished, as the C++ does.
    fn pump(&mut self) {
        let world = Rc::clone(&self.world);
        loop {
            let event = world.events.borrow_mut().pop_front();
            let Some(event) = event else {
                return;
            };
            let Some(validator) = self.validator.as_ref() else {
                // No validator is running, so nobody reads the answers.
                continue;
            };
            // The validator is taken out of its slot while it runs, because
            // its callback reaches the same slot.
            let taken = validator.shared.validator.borrow_mut().take();
            let Some(mut current) = taken else {
                continue;
            };
            let finished_before = world.finished_count.get();
            match event {
                SessionEvent::Response(text) => current.on_response(&text),
                SessionEvent::Complete => current.on_complete(),
                SessionEvent::ResponderDisconnect => {
                    current.on_responder_disconnect(0, "the service crashed")
                }
            }
            if world.finished_count.get() == finished_before {
                *validator.shared.validator.borrow_mut() = Some(current);
            }
        }
    }

    /// `GetValidationResult()`.
    fn validation_result(&self) -> Option<OnDeviceModelValidationResult> {
        self.world.stored_result()
    }

    fn did_launch_service(&self) -> bool {
        self.world.launched.get()
    }

    fn clear_did_launch_service(&self) {
        self.world.launched.set(false);
    }

    fn set_free_disk_space(&self, space: ByteSize) {
        *self.world.free_disk_space.borrow_mut() = space;
    }

    fn set_execute_delay(&self, delay: TimeDelta) {
        self.world.execute_delay.set(delay);
    }

    fn set_execute_result(&self, chunks: &[&str]) {
        *self.world.execute_result.borrow_mut() =
            Some(chunks.iter().map(|chunk| (*chunk).to_owned()).collect());
    }

    fn set_validation_delay(&self, delay: TimeDelta) {
        self.world.validation_delay.set(delay);
    }

    fn set_feature_enabled(&self, enabled: bool) {
        self.world.feature_enabled.set(enabled);
    }
}

use OnDeviceModelValidationResult as R;

// Validation should run once we get the assets for task's use case.
#[test]
fn model_validation_succeeds() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", true);
    fixture.set_execute_result(&["matching output"]);
    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::Success));
}

#[test]
fn model_validation_succeeds_immediately_with_no_prompts() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", false);
    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::Success));
}

// Validation should normally successfully run once per task version.
#[test]
fn model_validation_does_not_repeat_on_success() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", true);
    fixture.set_execute_result(&["matching output"]);
    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::Success));
    fixture.simulate_shutdown();
    fixture.clear_did_launch_service();
    fixture.build_scenario("1.0", true);
    fixture.startup();
    fixture.fast_forward_until_no_tasks_remain();
    assert!(!fixture.did_launch_service());
}

// We should run validation again if there is a new task version.
#[test]
fn model_validation_new_model_version() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", true);
    fixture.set_execute_result(&["matching output"]);
    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::Success));

    fixture.simulate_shutdown();
    fixture.clear_did_launch_service();

    fixture.build_scenario("2.0", true);
    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::Success));
}

// If we get a new Manifest, we should cancel validation of the old one.
#[test]
fn model_validation_new_model_version_cancels_previous_validation() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", true);
    fixture.set_execute_delay(TimeDelta::from_secs(10));
    fixture.set_execute_result(&["matching output"]);
    fixture.startup();
    fixture.request_assets();

    fixture.fast_forward_by(TimeDelta::from_secs(5));
    assert_eq!(fixture.validation_result(), Some(R::Pending));

    fixture.build_scenario("2.0", true);

    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::Success));
}

// Failure should be recorded.
#[test]
fn model_validation_fails() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", true);
    fixture.set_execute_result(&["bad output"]);
    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::NonMatchingOutput));
}

// Service crashes should be recorded too.
#[test]
fn model_validation_fails_on_crash() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", true);
    fixture.set_execute_delay(TimeDelta::from_secs(10));
    fixture.set_execute_result(&["matching output"]);

    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_by(TimeDelta::from_secs(1));
    fixture.crash_service();

    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::ServiceCrash));
}

// Validation failures may be spurious, so retry a few times.
#[test]
fn model_validation_repeats_on_failure() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", true);
    fixture.set_execute_result(&["bad output"]);
    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::NonMatchingOutput));

    fixture.simulate_shutdown();
    fixture.clear_did_launch_service();

    fixture.build_scenario("1.0", true);
    fixture.set_execute_result(&["matching output"]);
    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::Success));
}

// Model validation should stop after hitting max attempts.
#[test]
fn model_validation_maximum_retry() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", true);
    fixture.set_execute_result(&["bad output"]);

    // Default max attempts is 3.
    for _ in 0..3 {
        fixture.startup();
        fixture.request_assets();
        fixture.fast_forward_until_no_tasks_remain();
        assert_eq!(fixture.validation_result(), Some(R::NonMatchingOutput));
        fixture.simulate_shutdown();
        fixture.clear_did_launch_service();
    }

    // 4th attempt should not run!
    fixture.startup();
    fixture.fast_forward_until_no_tasks_remain();
    assert!(!fixture.did_launch_service());
}

// Model validation should respect the kill switch flag.
#[test]
fn model_validation_disabled() {
    let mut fixture = Fixture::new();
    fixture.set_feature_enabled(false);

    fixture.build_scenario("1.0", true);
    fixture.set_execute_result(&["matching output"]);
    fixture.startup();
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();

    assert_eq!(fixture.validation_result(), None);
}

// Model validation should be delayed so it doesn't impact startup or
// other model executions.
#[test]
fn model_validation_delayed() {
    let mut fixture = Fixture::new();
    fixture.set_validation_delay(TimeDelta::from_secs(10));

    fixture.build_scenario("1.0", true);
    fixture.set_execute_result(&["matching output"]);
    fixture.startup();
    fixture.request_assets();

    fixture.fast_forward_by(TimeDelta::from_secs(9));
    assert_eq!(fixture.validation_result(), None);

    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::Success));
}

// Validation should stay pending if disk space is insufficient at startup and
// run once disk space recovers and the model installs.
#[test]
fn model_validation_runs_after_disk_space_recovers() {
    let mut fixture = Fixture::new();
    fixture.build_scenario("1.0", true);
    fixture.set_free_disk_space(gib(15));
    fixture.set_execute_result(&["matching output"]);
    fixture.startup();
    fixture.request_assets();
    fixture.run_until_idle();
    assert_eq!(fixture.validation_result(), None);

    fixture.set_free_disk_space(gib(25));
    fixture.fast_forward_by(TimeDelta::from_secs(11));
    fixture.request_assets();
    fixture.fast_forward_until_no_tasks_remain();
    assert_eq!(fixture.validation_result(), Some(R::Success));
}
