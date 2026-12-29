// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/optimization_guide/core/model_execution/manifest_broker/manifest_validation.{h,cc}`.
//!
//! [`ManifestValidator`] runs the validation of a new on-device model when a
//! manifest asks for it. In C++ it holds `raw_ref`s to the
//! `OnDeviceModelAccessController` and to the `ModelBrokerImpl`, and it uses
//! mojo to create a session on the model client. Here those dependencies are
//! the [`ManifestValidationHost`] trait. Its methods are the calls that the
//! C++ makes on those objects, plus the posting of a delayed task.
//!
//! The callbacks that the validator hands to the host must be `'static`, so
//! the validator state lives in an `Rc`, and the callbacks hold a `Weak` to it.
//! This matches the C++ `WeakPtr`s. Dropping the [`ManifestValidator`] or
//! starting a new validation cancels the callbacks of the old one.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_proto::components::optimization_guide::proto::manifest::ValidationTask;
use components_optimization_guide_s13::model_broker_client::{ClientCallback, ModelClient};
use components_optimization_guide_s2::on_device_model_validator::{
    OnDeviceModelValidationResult, OnDeviceModelValidator, ValidationSession,
};

/// The calls that [`ManifestValidator`] makes on the rest of the browser: the
/// access controller, the model broker, the task runner and the model
/// session.
pub trait ManifestValidationHost {
    /// `access_controller_->HasRemainingValidationAttempts(version)`.
    fn has_remaining_validation_attempts(&self, version: &str) -> bool;

    /// `access_controller_->MaybeBeginValidation(version)`.
    fn maybe_begin_validation(&self, version: &str) -> bool;

    /// `access_controller_->OnValidationFinished(result)`.
    fn on_validation_finished(&self, result: OnDeviceModelValidationResult);

    /// `model_broker_->GetSolutionProvider(use_case).local_subscriber()
    /// .WaitForClient(callback, /*fail_on_transient_error=*/false)`.
    fn wait_for_client(&self, use_case: &str, callback: ClientCallback);

    /// `features::GetOnDeviceModelValidationDelay()`.
    fn validation_delay(&self) -> TimeDelta;

    /// `SequencedTaskRunner::PostDelayedTask` on the current sequence.
    fn post_delayed_task(&self, delay: TimeDelta, task: Box<dyn FnOnce()>);

    /// `client->solution().CreateSession(...)`: a session on which the
    /// validation prompts run.
    fn create_validation_session(&self, client: &ModelClient) -> Box<dyn ValidationSession>;
}

/// The state that the callbacks reach through a `Weak`.
struct Shared {
    host: Rc<dyn ManifestValidationHost>,
    task: RefCell<ValidationTask>,
    validator: RefCell<Option<OnDeviceModelValidator>>,
    /// Bumped on every new task. A callback from an older task does nothing,
    /// as an invalidated `WeakPtr` would.
    generation: Cell<u64>,
}

/// `ManifestValidator`.
pub struct ManifestValidator {
    shared: Rc<Shared>,
}

impl ManifestValidator {
    /// The constructor.
    pub fn new(host: Rc<dyn ManifestValidationHost>) -> Self {
        Self {
            shared: Rc::new(Shared {
                host,
                task: RefCell::new(ValidationTask::default()),
                validator: RefCell::new(None),
                generation: Cell::new(0),
            }),
        }
    }

    /// `MaybeExecuteValidationTask`: starts the validation of `task`, unless
    /// the access controller has no attempts left for its version. Cancels any
    /// validation that is pending from an earlier task.
    pub fn maybe_execute_validation_task(&mut self, task: &ValidationTask) {
        // Checks whether a validation is needed, but does not start an attempt
        // yet, so that attempts are not used up before the assets are there.
        if !self
            .shared
            .host
            .has_remaining_validation_attempts(&task.version)
        {
            return;
        }
        // Cancels the prior validation. Its validator is dropped after the
        // borrow of the state ends.
        let generation = self.shared.generation.get() + 1;
        self.shared.generation.set(generation);
        let previous = self.shared.validator.borrow_mut().take();
        drop(previous);
        *self.shared.task.borrow_mut() = task.clone();

        let weak = Rc::downgrade(&self.shared);
        self.shared.host.wait_for_client(
            &task.use_case,
            Box::new(move |client| {
                if let Some(shared) = weak.upgrade() {
                    if shared.generation.get() == generation {
                        on_client_available(&shared, client, generation);
                    }
                }
            }),
        );
    }
}

/// `OnClientAvailable`: waits for the delay, so that the tasks that asked for
/// the assets run first. Does nothing if the client is gone.
fn on_client_available(shared: &Rc<Shared>, client: Weak<ModelClient>, generation: u64) {
    if client.upgrade().is_none() {
        return;
    }
    let delay = shared.host.validation_delay();
    let weak = Rc::downgrade(shared);
    shared.host.post_delayed_task(
        delay,
        Box::new(move || {
            if let Some(shared) = weak.upgrade() {
                if shared.generation.get() == generation {
                    start_validation(&shared, client, generation);
                }
            }
        }),
    );
}

/// `StartValidation`: creates the session and the validator.
fn start_validation(shared: &Rc<Shared>, client: Weak<ModelClient>, generation: u64) {
    let Some(client) = client.upgrade() else {
        // Client doesn't support the validation. This is unlikely.
        return;
    };
    let version = shared.task.borrow().version.clone();
    if !shared.host.maybe_begin_validation(&version) {
        return;
    }

    let session = shared.host.create_validation_session(&client);
    let config = shared.task.borrow().config().clone();
    let weak = Rc::downgrade(shared);
    let validator = OnDeviceModelValidator::new(
        &config,
        Box::new(move |result| {
            if let Some(shared) = weak.upgrade() {
                if shared.generation.get() == generation {
                    on_validation_complete(&shared, result);
                }
            }
        }),
        session,
    );
    // The validator is kept here until its completion callback has released
    // it, as the C++ `validator_` is. See `on_validation_complete`.
    let previous = shared.validator.borrow_mut().replace(validator);
    drop(previous);
}

/// `OnValidationComplete`: reports the result to the access controller, then
/// releases the validator, as the C++ `validator_.reset()` does.
///
/// The callback can run inside a method of the validator, so the validator is
/// dropped by a task posted to the host, not by this call. If the callback ran
/// inside `OnDeviceModelValidator::new`, the validator is not stored yet and is
/// kept until the next validation, as in the C++.
fn on_validation_complete(shared: &Rc<Shared>, result: OnDeviceModelValidationResult) {
    shared.host.on_validation_finished(result);
    let finished = shared.validator.borrow_mut().take();
    if let Some(finished) = finished {
        shared
            .host
            .post_delayed_task(TimeDelta::default(), Box::new(move || drop(finished)));
    }
}

#[cfg(test)]
mod scenario_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeHost {
        has_attempts: bool,
        waiting: RefCell<Vec<(String, ClientCallback)>>,
        posted: RefCell<Vec<Box<dyn FnOnce()>>>,
        finished: RefCell<Vec<OnDeviceModelValidationResult>>,
    }

    impl FakeHost {
        fn new(has_attempts: bool) -> Rc<Self> {
            Rc::new(Self {
                has_attempts,
                waiting: RefCell::new(Vec::new()),
                posted: RefCell::new(Vec::new()),
                finished: RefCell::new(Vec::new()),
            })
        }
    }

    impl ManifestValidationHost for FakeHost {
        fn has_remaining_validation_attempts(&self, _version: &str) -> bool {
            self.has_attempts
        }

        fn maybe_begin_validation(&self, _version: &str) -> bool {
            true
        }

        fn on_validation_finished(&self, result: OnDeviceModelValidationResult) {
            self.finished.borrow_mut().push(result);
        }

        fn wait_for_client(&self, use_case: &str, callback: ClientCallback) {
            self.waiting
                .borrow_mut()
                .push((use_case.to_owned(), callback));
        }

        fn validation_delay(&self) -> TimeDelta {
            TimeDelta::default()
        }

        fn post_delayed_task(&self, _delay: TimeDelta, task: Box<dyn FnOnce()>) {
            self.posted.borrow_mut().push(task);
        }

        fn create_validation_session(&self, _client: &ModelClient) -> Box<dyn ValidationSession> {
            unreachable!("a client can only be created by the model broker")
        }
    }

    fn task(version: &str) -> ValidationTask {
        ValidationTask {
            version: version.to_owned(),
            use_case: "compose".to_owned(),
            ..ValidationTask::default()
        }
    }

    #[test]
    fn does_nothing_without_remaining_attempts() {
        let fake = FakeHost::new(false);
        let host: Rc<dyn ManifestValidationHost> = fake.clone();
        let mut validator = ManifestValidator::new(host);

        validator.maybe_execute_validation_task(&task("1"));

        assert!(fake.waiting.borrow().is_empty());
    }

    #[test]
    fn waits_for_client_of_the_use_case() {
        let fake = FakeHost::new(true);
        let host: Rc<dyn ManifestValidationHost> = fake.clone();
        let mut validator = ManifestValidator::new(host);

        validator.maybe_execute_validation_task(&task("1"));

        let waiting = fake.waiting.borrow();
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].0, "compose");
    }

    #[test]
    fn missing_client_does_not_start_validation() {
        let fake = FakeHost::new(true);
        let host: Rc<dyn ManifestValidationHost> = fake.clone();
        let mut validator = ManifestValidator::new(host);
        validator.maybe_execute_validation_task(&task("1"));

        let callback = fake.waiting.borrow_mut().remove(0).1;
        callback(Weak::new());

        assert!(fake.posted.borrow().is_empty());
        assert!(fake.finished.borrow().is_empty());
    }

    #[test]
    fn newer_task_cancels_the_pending_wait() {
        let fake = FakeHost::new(true);
        let host: Rc<dyn ManifestValidationHost> = fake.clone();
        let mut validator = ManifestValidator::new(host);
        validator.maybe_execute_validation_task(&task("1"));
        validator.maybe_execute_validation_task(&task("2"));

        let first = fake.waiting.borrow_mut().remove(0).1;
        first(Weak::new());
        assert!(fake.posted.borrow().is_empty());
        assert_eq!(fake.waiting.borrow().len(), 1);
    }
}
