// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_proto::components::policy::proto::device_management_backend::{
    RemoteCommand, RemoteCommand_Type, SignedData,
};
use components_password_manager_s6::remote_command_job::{
    CallbackWithResult, RemoteCommandBehavior, RemoteCommandJob, ResultType, Status,
};

use super::{Observer, RemoteCommandsQueue};

/// `EchoRemoteCommandJob`, from `test_support/echo_remote_command_job.cc`. It is
/// ported here, since no other crate has it. It replies after the execution
/// duration, on the task queue of the test.
struct EchoRemoteCommandJob {
    task_queue: TaskQueue,
    command_payload: String,
    succeed: bool,
    execution_duration: TimeDelta,
}

const MALFORMED_COMMAND_PAYLOAD: &str = "_MALFORMED_COMMAND_PAYLOAD_";
const COMMAND_EXPIRATION_TIME_IN_HOURS: i64 = 3;

impl EchoRemoteCommandJob {
    fn new_job(
        task_queue: &TaskQueue,
        succeed: bool,
        execution_duration: TimeDelta,
    ) -> RemoteCommandJob {
        assert!(TimeDelta::ZERO < execution_duration);
        RemoteCommandJob::new(Box::new(Self {
            task_queue: task_queue.clone(),
            command_payload: String::new(),
            succeed,
            execution_duration,
        }))
    }
}

impl RemoteCommandBehavior for EchoRemoteCommandJob {
    fn get_type(&self) -> RemoteCommand_Type {
        RemoteCommand_Type::COMMAND_ECHO_TEST
    }

    fn parse_command_payload(&mut self, command_payload: &str) -> bool {
        if command_payload == MALFORMED_COMMAND_PAYLOAD {
            return false;
        }
        self.command_payload = command_payload.to_owned();
        true
    }

    fn is_expired(&self, issued_time: TimeTicks, now: TimeTicks) -> bool {
        !issued_time.is_null()
            && now > issued_time + TimeDelta::from_hours(COMMAND_EXPIRATION_TIME_IN_HOURS)
    }

    fn run_impl(&mut self, result_callback: CallbackWithResult) {
        let result = if self.succeed {
            ResultType::Success
        } else {
            ResultType::Failure
        };
        let payload = self.command_payload.clone();
        self.task_queue
            .post_delayed(self.execution_duration, move || {
                result_callback(result, Some(payload));
            });
    }
}

/// `MockRemoteCommandsQueueObserver`. It records the calls, as
/// (started, status, unique ID, result payload).
#[derive(Default)]
struct RecordingObserver {
    calls: RefCell<Vec<RecordedCall>>,
}

/// One call of [`RecordingObserver`]: (started, status, unique ID, result payload).
type RecordedCall = (bool, Status, i64, Option<String>);

impl Observer for RecordingObserver {
    fn on_job_started(&self, command: &RemoteCommandJob) {
        // A running command has no result payload yet, and reading it asserts.
        self.calls
            .borrow_mut()
            .push((true, command.status(), command.unique_id(), None));
    }

    fn on_job_finished(&self, command: &RemoteCommandJob) {
        // Only a command that succeeded or failed has a result payload to read.
        let payload = match command.status() {
            Status::Succeeded | Status::Failed => command.get_result_payload(),
            _ => None,
        };
        self.calls
            .borrow_mut()
            .push((false, command.status(), command.unique_id(), payload));
    }
}

const UNIQUE_ID: i64 = 123_456_789;
const UNIQUE_ID2: i64 = 987_654_321;
const PAYLOAD: &str = "_PAYLOAD_FOR_TESTING_";
const PAYLOAD2: &str = "_PAYLOAD_FOR_TESTING2_";

fn generate_command_proto(
    unique_id: i64,
    age_of_command: TimeDelta,
    payload: &str,
) -> RemoteCommand {
    RemoteCommand {
        r#type: Some(RemoteCommand_Type::COMMAND_ECHO_TEST),
        command_id: Some(unique_id),
        age_of_command: Some(age_of_command.in_millis()),
        payload: (!payload.is_empty()).then(|| payload.to_owned()),
        ..RemoteCommand::default()
    }
}

struct Fixture {
    task_queue: TaskQueue,
    queue: RemoteCommandsQueue,
    observer: Rc<RecordingObserver>,
    test_start_time: TimeTicks,
}

impl Fixture {
    fn new() -> Self {
        let task_queue = TaskQueue::default();
        let queue = RemoteCommandsQueue::new(task_queue.clone());
        let test_start_time = task_queue.now_ticks();
        let observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn Observer> = observer.clone();
        queue.add_observer(&observer_dyn);
        Self {
            task_queue,
            queue,
            observer,
            test_start_time,
        }
    }

    fn take_calls(&self) -> Vec<(bool, Status, i64, Option<String>)> {
        std::mem::take(&mut *self.observer.calls.borrow_mut())
    }

    fn initialize_job(
        &self,
        job: &mut RemoteCommandJob,
        unique_id: i64,
        issued_time: TimeTicks,
        payload: &str,
    ) {
        let now = self.task_queue.now_ticks();
        assert!(job.init(
            now,
            &generate_command_proto(unique_id, now - issued_time, payload),
            &SignedData::default(),
        ));
        assert_eq!(unique_id, job.unique_id());
        // The issued time is truncated to milliseconds.
        assert!(issued_time >= job.issued_time());
        assert!(issued_time - TimeDelta::from_millis(1) <= job.issued_time());
        assert_eq!(Status::NotStarted, job.status());
    }

    fn fail_initialize_job(
        &self,
        job: &mut RemoteCommandJob,
        unique_id: i64,
        issued_time: TimeTicks,
        payload: &str,
    ) {
        let now = self.task_queue.now_ticks();
        assert!(!job.init(
            now,
            &generate_command_proto(unique_id, now - issued_time, payload),
            &SignedData::default(),
        ));
        assert_eq!(Status::Invalid, job.status());
    }

    fn add_job_and_verify_running_after(&self, job: Box<RemoteCommandJob>, delta: TimeDelta) {
        self.queue.add_job(job);
        let calls = self.take_calls();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].0);
        assert_eq!(calls[0].1, Status::Running);
        self.task_queue.fast_forward_by(delta);
        assert!(self.take_calls().is_empty());
    }
}

#[test]
fn single_succeed_command() {
    let fx = Fixture::new();
    let mut job = EchoRemoteCommandJob::new_job(&fx.task_queue, true, TimeDelta::from_secs(5));
    fx.initialize_job(&mut job, UNIQUE_ID, fx.test_start_time, PAYLOAD);
    fx.add_job_and_verify_running_after(Box::new(job), TimeDelta::from_secs(4));
    // After 6 seconds, the job is expected to be finished.
    fx.task_queue.fast_forward_by(TimeDelta::from_secs(2));
    let calls = fx.take_calls();
    assert_eq!(
        calls,
        vec![(
            false,
            Status::Succeeded,
            UNIQUE_ID,
            Some(PAYLOAD.to_owned())
        )]
    );
    fx.task_queue.run_until_idle();
}

#[test]
fn single_failed_command() {
    let fx = Fixture::new();
    let mut job = EchoRemoteCommandJob::new_job(&fx.task_queue, false, TimeDelta::from_secs(10));
    fx.initialize_job(&mut job, UNIQUE_ID, fx.test_start_time, PAYLOAD);
    fx.add_job_and_verify_running_after(Box::new(job), TimeDelta::from_secs(9));
    fx.task_queue.fast_forward_by(TimeDelta::from_secs(2));
    let calls = fx.take_calls();
    assert_eq!(
        calls,
        vec![(false, Status::Failed, UNIQUE_ID, Some(PAYLOAD.to_owned()))]
    );
    fx.task_queue.run_until_idle();
}

#[test]
fn single_terminated_command() {
    let fx = Fixture::new();
    let mut job = EchoRemoteCommandJob::new_job(&fx.task_queue, false, TimeDelta::from_secs(600));
    fx.initialize_job(&mut job, UNIQUE_ID, fx.test_start_time, PAYLOAD);
    fx.add_job_and_verify_running_after(Box::new(job), TimeDelta::from_secs(599));
    // After 601 seconds, the job is terminated: 10 minutes is the timeout.
    fx.task_queue.fast_forward_by(TimeDelta::from_secs(2));
    let calls = fx.take_calls();
    assert_eq!(calls.len(), 1);
    assert!(!calls[0].0);
    assert_eq!(calls[0].1, Status::Terminated);
    fx.task_queue.run_until_idle();
}

#[test]
fn single_malformed_command() {
    let fx = Fixture::new();
    let mut job = EchoRemoteCommandJob::new_job(&fx.task_queue, true, TimeDelta::from_secs(10));
    // Should fail immediately.
    fx.fail_initialize_job(
        &mut job,
        UNIQUE_ID,
        fx.test_start_time,
        MALFORMED_COMMAND_PAYLOAD,
    );
    assert!(fx.take_calls().is_empty());
}

#[test]
fn single_expired_command() {
    let fx = Fixture::new();
    let mut job = EchoRemoteCommandJob::new_job(&fx.task_queue, true, TimeDelta::from_secs(10));
    fx.initialize_job(
        &mut job,
        UNIQUE_ID,
        fx.test_start_time - TimeDelta::from_hours(4),
        "",
    );
    // The job should not be started.
    fx.queue.add_job(Box::new(job));
    let calls = fx.take_calls();
    assert_eq!(calls, vec![(false, Status::Expired, UNIQUE_ID, None)]);
    fx.task_queue.run_until_idle();
}

#[test]
fn two_commands() {
    let fx = Fixture::new();
    let mut job = EchoRemoteCommandJob::new_job(&fx.task_queue, true, TimeDelta::from_secs(5));
    fx.initialize_job(&mut job, UNIQUE_ID, fx.test_start_time, PAYLOAD);
    // Should start executing immediately.
    fx.queue.add_job(Box::new(job));
    let calls = fx.take_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].0, calls[0].1, calls[0].2),
        (true, Status::Running, UNIQUE_ID)
    );

    // The second job is queued, and does not start immediately.
    let mut job2 = EchoRemoteCommandJob::new_job(&fx.task_queue, true, TimeDelta::from_secs(5));
    fx.initialize_job(
        &mut job2,
        UNIQUE_ID2,
        fx.test_start_time + TimeDelta::from_secs(1),
        PAYLOAD2,
    );
    fx.task_queue.fast_forward_by(TimeDelta::from_secs(2));
    fx.queue.add_job(Box::new(job2));
    assert!(fx.take_calls().is_empty());
    // After 4 seconds, nothing happens.
    fx.task_queue.fast_forward_by(TimeDelta::from_secs(2));
    assert!(fx.take_calls().is_empty());

    // After 6 seconds, the first job finishes and the second one starts.
    fx.task_queue.fast_forward_by(TimeDelta::from_secs(2));
    let calls = fx.take_calls();
    assert_eq!(
        calls,
        vec![
            (
                false,
                Status::Succeeded,
                UNIQUE_ID,
                Some(PAYLOAD.to_owned())
            ),
            (true, Status::Running, UNIQUE_ID2, None),
        ]
    );

    // After 11 seconds, the second job finishes as well.
    fx.task_queue.fast_forward_by(TimeDelta::from_secs(5));
    assert_eq!(
        fx.take_calls(),
        vec![(
            false,
            Status::Succeeded,
            UNIQUE_ID2,
            Some(PAYLOAD2.to_owned())
        )]
    );
    fx.task_queue.run_until_idle();
}
