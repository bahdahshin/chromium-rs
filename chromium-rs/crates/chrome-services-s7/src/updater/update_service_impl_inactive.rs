// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/update_service_impl_inactive.{h,cc}`.
//!
//! The inactive service answers every call with a fixed value, and does not
//! change anything.
//!
//! Differences from the C++:
//! - `PostTask` on the current sequenced task runner is `TaskQueue::post`. The
//!   queue is passed to [`make_inactive_update_service`], and the callbacks run
//!   when the queue runs.
//! - `base::Version()` (the invalid version) is `Version::parse("")`.
//! - `VLOG` is not ported.

use std::path::Path;
use std::rc::Rc;

use chrome_updater_6::update_service::{
    AppStatesCallback, PolicySameVersionUpdate, Priority, RegistrationRequest, StateUpdateCallback,
    UpdateService, UpdateServiceResult, UpdaterState,
};
use chromium_base::task::TaskQueue;
use components_policy_s2::policy_types::PolicyFetchReason;
use components_update_client_s1::version::Version;

/// `UpdateService::Result::kInactive`.
const RESULT_INACTIVE: UpdateServiceResult = UpdateServiceResult::kInactive;

/// `UpdateServiceImplInactive`.
pub struct UpdateServiceImplInactive {
    /// The queue that the callbacks are posted to.
    task_queue: TaskQueue,
}

impl UpdateServiceImplInactive {
    /// `UpdateServiceImplInactive()`.
    pub fn new(task_queue: TaskQueue) -> Self {
        Self { task_queue }
    }
}

impl UpdateService for UpdateServiceImplInactive {
    /// `GetVersion`: posts the invalid version.
    fn get_version(&self, callback: Box<dyn FnOnce(&Version)>) {
        self.task_queue.post(move || callback(&Version::parse("")));
    }

    /// `FetchPolicies`: runs the callback with -1, at once.
    fn fetch_policies(&self, _reason: PolicyFetchReason, callback: Box<dyn FnOnce(i32)>) {
        callback(-1);
    }

    /// `RegisterApp`: posts -1.
    fn register_app(&self, _request: &RegistrationRequest, callback: Box<dyn FnOnce(i32)>) {
        self.task_queue.post(move || callback(-1));
    }

    /// `GetAppStates`: posts an empty list.
    fn get_app_states(&self, callback: AppStatesCallback) {
        self.task_queue.post(move || callback(&[]));
    }

    /// `RunPeriodicTasks`: runs the callback at once.
    fn run_periodic_tasks(&self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    /// `CheckForUpdate`: posts `kInactive`.
    fn check_for_update(
        &self,
        _app_id: &str,
        _priority: Priority,
        _policy_same_version_update: PolicySameVersionUpdate,
        _language: &str,
        _state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        self.task_queue.post(move || callback(RESULT_INACTIVE));
    }

    /// `Update`: posts `kInactive`.
    fn update(
        &self,
        _app_id: &str,
        _install_data_index: &str,
        _priority: Priority,
        _policy_same_version_update: PolicySameVersionUpdate,
        _language: &str,
        _state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        self.task_queue.post(move || callback(RESULT_INACTIVE));
    }

    /// `UpdateAll`: posts `kInactive`.
    fn update_all(
        &self,
        _state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        self.task_queue.post(move || callback(RESULT_INACTIVE));
    }

    /// `Install`: posts `kInactive`.
    fn install(
        &self,
        _registration: &RegistrationRequest,
        _client_install_data: &str,
        _install_data_index: &str,
        _priority: Priority,
        _language: &str,
        _state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        self.task_queue.post(move || callback(RESULT_INACTIVE));
    }

    /// `CancelInstalls`: does nothing.
    fn cancel_installs(&self, _app_id: &str) {}

    /// `RunInstaller`: posts `kInactive`.
    fn run_installer(
        &self,
        _app_id: &str,
        _installer_path: &Path,
        _install_args: &str,
        _install_data: &str,
        _install_settings: &str,
        _language: &str,
        _state_update: StateUpdateCallback,
        callback: Box<dyn FnOnce(UpdateServiceResult)>,
    ) {
        self.task_queue.post(move || callback(RESULT_INACTIVE));
    }

    /// `GetUpdaterState`: posts the default state.
    fn get_updater_state(&self, callback: Box<dyn FnOnce(&UpdaterState)>) {
        self.task_queue
            .post(move || callback(&UpdaterState::default()));
    }

    /// `GetPoliciesJson`: posts an empty string.
    fn get_policies_json(&self, callback: Box<dyn FnOnce(&str)>) {
        self.task_queue.post(move || callback(""));
    }
}

/// `MakeInactiveUpdateService()`.
pub fn make_inactive_update_service(task_queue: TaskQueue) -> Rc<dyn UpdateService> {
    Rc::new(UpdateServiceImplInactive::new(task_queue))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;

    /// Runs the queue, then the test checks the callback's effect.
    fn run(queue: &TaskQueue) {
        queue.run_until_idle();
    }

    #[test]
    fn all() {
        let queue = TaskQueue::default();
        let update_service = make_inactive_update_service(queue.clone());

        let version_ok = Rc::new(Cell::new(false));
        let sink = Rc::clone(&version_ok);
        update_service.get_version(Box::new(move |version| {
            sink.set(!version.is_valid());
        }));
        run(&queue);
        assert!(version_ok.get());

        let result = Rc::new(Cell::new(0));
        let sink = Rc::clone(&result);
        update_service.fetch_policies(
            PolicyFetchReason::Test,
            Box::new(move |value| sink.set(value)),
        );
        // FetchPolicies runs at once.
        assert_eq!(result.get(), -1);

        let result = Rc::new(Cell::new(0));
        let sink = Rc::clone(&result);
        update_service.register_app(
            &RegistrationRequest::default(),
            Box::new(move |value| sink.set(value)),
        );
        run(&queue);
        assert_eq!(result.get(), -1);

        let count = Rc::new(Cell::new(usize::MAX));
        let sink = Rc::clone(&count);
        update_service.get_app_states(Box::new(move |states| sink.set(states.len())));
        run(&queue);
        assert_eq!(count.get(), 0);

        let ran = Rc::new(Cell::new(false));
        let sink = Rc::clone(&ran);
        update_service.run_periodic_tasks(Box::new(move || sink.set(true)));
        assert!(ran.get());

        let check_result = |run_call: &dyn Fn(Box<dyn FnOnce(UpdateServiceResult)>)| {
            let seen = Rc::new(RefCell::new(None));
            let sink = Rc::clone(&seen);
            run_call(Box::new(move |result| *sink.borrow_mut() = Some(result)));
            run(&queue);
            let seen = *seen.borrow();
            seen
        };
        let no_state = || -> StateUpdateCallback { Rc::new(|_: &_| {}) };
        assert_eq!(
            check_result(&|callback| update_service.check_for_update(
                "",
                Priority::kForeground,
                PolicySameVersionUpdate::kNotAllowed,
                "",
                no_state(),
                callback
            )),
            Some(RESULT_INACTIVE)
        );
        assert_eq!(
            check_result(&|callback| update_service.update(
                "",
                "",
                Priority::kForeground,
                PolicySameVersionUpdate::kNotAllowed,
                "",
                no_state(),
                callback
            )),
            Some(RESULT_INACTIVE)
        );
        assert_eq!(
            check_result(&|callback| update_service.update_all(no_state(), callback)),
            Some(RESULT_INACTIVE)
        );
        assert_eq!(
            check_result(&|callback| update_service.install(
                &RegistrationRequest::default(),
                "",
                "",
                Priority::kForeground,
                "",
                no_state(),
                callback
            )),
            Some(RESULT_INACTIVE)
        );
        // CancelInstalls has no callback.
        update_service.cancel_installs("");
        assert_eq!(
            check_result(&|callback| update_service.run_installer(
                "",
                &PathBuf::new(),
                "",
                "",
                "",
                "",
                no_state(),
                callback
            )),
            Some(RESULT_INACTIVE)
        );

        let state_seen = Rc::new(Cell::new(false));
        let sink = Rc::clone(&state_seen);
        update_service.get_updater_state(Box::new(move |state| {
            sink.set(state.active_version.is_empty());
        }));
        run(&queue);
        assert!(state_seen.get());

        let json_seen = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&json_seen);
        update_service.get_policies_json(Box::new(move |json| {
            *sink.borrow_mut() = Some(json.to_owned());
        }));
        run(&queue);
        assert_eq!(json_seen.borrow().as_deref(), Some(""));
    }
}
