// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/common/remote_commands/remote_command_job.{h,cc}`.
//!
//! `RemoteCommandJob` is an abstract class in C++. The subclasses override the
//! virtual functions, which are the [`RemoteCommandBehavior`] trait here. The
//! job holds the behaviour in a box, and keeps its own state in an `Rc`. A
//! callback that the behaviour gets holds a `Weak` to that state, so it can
//! reach the job only while the job exists. The job is used on one thread, as
//! C++ checks with its `ThreadChecker`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::{Time, TimeDelta, TimeTicks};
use chromium_proto::components::policy::proto::device_management_backend::{
    RemoteCommand, RemoteCommandResult_ResultType, RemoteCommand_Type, SignedData,
};

/// `ResultType`. The result of a command, as it is passed to the callback of the
/// behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultType {
    Success,
    Failure,
    /// The remote command job has finished executing with no result to send to
    /// the server. This is used for the commands that have delegated the
    /// execution to other components with no callback.
    Acked,
}

/// `RemoteCommandJob::Status`. Its values are recorded in an enumerated UMA
/// histogram, so they must not be deleted or reordered. `STATUS_TYPE_SIZE` is
/// the count of the values and is not a variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The job is not initialized yet.
    NotInitialized = 0,
    /// The job was initialized from a malformed protobuf.
    Invalid = 1,
    /// The job is expired and won't be executed.
    Expired = 2,
    /// The job is initialized and ready to be started.
    NotStarted = 3,
    /// The job was started and is running now.
    Running = 4,
    /// The job finished running successfully.
    Succeeded = 5,
    /// The job finished running with failure.
    Failed = 6,
    /// The job was terminated before finishing by itself.
    Terminated = 7,
    /// The job finished running with no immediate result to send to the server.
    Acked = 8,
}

/// `RemoteCommandJob::UniqueIDType`.
pub type UniqueIdType = i64;

/// `RemoteCommandJob::FinishedCallback`.
pub type FinishedCallback = Box<dyn FnOnce()>;

/// `RemoteCommandJob::CallbackWithResult`. Called by the behaviour when the
/// command has been executed.
pub type CallbackWithResult = Box<dyn FnOnce(ResultType, Option<String>)>;

/// The virtual functions of `RemoteCommandJob`.
pub trait RemoteCommandBehavior {
    /// Returns the remote command type that this class is able to handle.
    fn get_type(&self) -> RemoteCommand_Type;

    /// Returns the remote command timeout. If the command takes longer than the
    /// returned interval to execute, the command queue kills it.
    fn get_command_timeout(&self) -> TimeDelta {
        DEFAULT_COMMAND_TIMEOUT
    }

    /// Deserializes the arguments of the command, which the server sends in
    /// `command_payload` (an empty string when there is no payload). The default
    /// ignores the payload.
    fn parse_command_payload(&mut self, command_payload: &str) -> bool {
        let _ = command_payload;
        true
    }

    /// Custom command expiration checking. `issued_time` is the issued time of
    /// the job, and `now` is the current time. The default compares `now` with
    /// the issued time plus the expiration time.
    fn is_expired(&self, issued_time: TimeTicks, now: TimeTicks) -> bool {
        now > issued_time + DEFAULT_COMMAND_EXPIRATION_TIME
    }

    /// Executes the command. The implementation runs asynchronously, possibly on
    /// a background thread, and ends by calling `result_callback` on the thread
    /// that this method was called on with the result.
    fn run_impl(&mut self, result_callback: CallbackWithResult);

    /// Terminates the tasks of the command. The tasks might be running on another
    /// thread, or might already be finished. The default does nothing.
    fn terminate_impl(&mut self) {}
}

/// `kDefaultCommandTimeout`.
const DEFAULT_COMMAND_TIMEOUT: TimeDelta = TimeDelta::from_minutes(10);

/// `kDefaultCommandExpirationTime`.
const DEFAULT_COMMAND_EXPIRATION_TIME: TimeDelta = TimeDelta::from_minutes(10);

/// The names of the command types, as `ToString` of the C++ writes them.
const COMMAND_TYPE_NAMES: &[(RemoteCommand_Type, &str)] = &[
    (RemoteCommand_Type::COMMAND_ECHO_TEST, "COMMAND_ECHO_TEST"),
    (RemoteCommand_Type::DEVICE_REBOOT, "DEVICE_REBOOT"),
    (RemoteCommand_Type::DEVICE_SCREENSHOT, "DEVICE_SCREENSHOT"),
    (RemoteCommand_Type::DEVICE_SET_VOLUME, "DEVICE_SET_VOLUME"),
    (
        RemoteCommand_Type::DEVICE_FETCH_STATUS,
        "DEVICE_FETCH_STATUS",
    ),
    (RemoteCommand_Type::USER_ARC_COMMAND, "USER_ARC_COMMAND"),
    (RemoteCommand_Type::DEVICE_WIPE_USERS, "DEVICE_WIPE_USERS"),
    (
        RemoteCommand_Type::DEVICE_START_CRD_SESSION,
        "DEVICE_START_CRD_SESSION",
    ),
    (
        RemoteCommand_Type::DEVICE_REMOTE_POWERWASH,
        "DEVICE_REMOTE_POWERWASH",
    ),
    (
        RemoteCommand_Type::DEVICE_REFRESH_ENTERPRISE_MACHINE_CERTIFICATE,
        "DEVICE_REFRESH_ENTERPRISE_MACHINE_CERTIFICATE",
    ),
    (
        RemoteCommand_Type::DEVICE_GET_AVAILABLE_DIAGNOSTIC_ROUTINES,
        "DEVICE_GET_AVAILABLE_DIAGNOSTIC_ROUTINES",
    ),
    (
        RemoteCommand_Type::DEVICE_RUN_DIAGNOSTIC_ROUTINE,
        "DEVICE_RUN_DIAGNOSTIC_ROUTINE",
    ),
    (
        RemoteCommand_Type::DEVICE_GET_DIAGNOSTIC_ROUTINE_UPDATE,
        "DEVICE_GET_DIAGNOSTIC_ROUTINE_UPDATE",
    ),
    (
        RemoteCommand_Type::BROWSER_CLEAR_BROWSING_DATA,
        "BROWSER_CLEAR_BROWSING_DATA",
    ),
    (RemoteCommand_Type::DEVICE_RESET_EUICC, "DEVICE_RESET_EUICC"),
    (
        RemoteCommand_Type::BROWSER_ROTATE_ATTESTATION_CREDENTIAL,
        "BROWSER_ROTATE_ATTESTATION_CREDENTIAL",
    ),
    (
        RemoteCommand_Type::FETCH_CRD_AVAILABILITY_INFO,
        "FETCH_CRD_AVAILABILITY_INFO",
    ),
    (
        RemoteCommand_Type::FETCH_SUPPORT_PACKET,
        "FETCH_SUPPORT_PACKET",
    ),
    (RemoteCommand_Type::QUERY_GEOLOCATION, "QUERY_GEOLOCATION"),
    (
        RemoteCommand_Type::BROWSER_EXTENSION_UPDATE_CHECK,
        "BROWSER_EXTENSION_UPDATE_CHECK",
    ),
];

/// `ToString(RemoteCommand::Type)`. Used in log lines. An unknown type is
/// written as "Unknown type N".
pub fn remote_command_type_name(command_type: RemoteCommand_Type) -> String {
    COMMAND_TYPE_NAMES
        .iter()
        .find(|(known, _)| *known == command_type)
        .map(|(_, name)| (*name).to_owned())
        .unwrap_or_else(|| format!("Unknown type {}", command_type.0))
}

/// `ResultTypeToStatus`.
fn result_type_to_status(result: ResultType) -> Status {
    match result {
        ResultType::Success => Status::Succeeded,
        ResultType::Failure => Status::Failed,
        ResultType::Acked => Status::Acked,
    }
}

/// The data members of `RemoteCommandJob`, behind the `Rc`.
struct JobState {
    status: Status,
    unique_id: UniqueIdType,
    /// The estimated time when the command was issued.
    issued_time: TimeTicks,
    /// The time when the command started running.
    execution_started_time: Time,
    /// Serialized command inside policy data proto with signature.
    signed_command: SignedData,
    result_payload: Option<String>,
    finished_callback: Option<FinishedCallback>,
    /// Counts the runs. A callback from an earlier run does nothing, as the
    /// `WeakPtr`s of the C++ are invalidated by `Terminate()`.
    run_generation: u64,
}

/// `RemoteCommandJob`.
pub struct RemoteCommandJob {
    behavior: Box<dyn RemoteCommandBehavior>,
    state: Rc<RefCell<JobState>>,
}

impl RemoteCommandJob {
    /// The constructor of `RemoteCommandJob`. The status is `NOT_INITIALIZED`.
    pub fn new(behavior: Box<dyn RemoteCommandBehavior>) -> Self {
        Self {
            behavior,
            state: Rc::new(RefCell::new(JobState {
                status: Status::NotInitialized,
                unique_id: 0,
                issued_time: TimeTicks::default(),
                execution_started_time: Time::default(),
                signed_command: SignedData::default(),
                result_payload: None,
                finished_callback: None,
                run_generation: 0,
            })),
        }
    }

    /// `Init`. Initializes the job from a `RemoteCommand`, which must be called
    /// before `run()`. Returns true if the initialization succeeds.
    ///
    /// `now` is the current time, used to estimate the command issued time. It
    /// must be the same time as the one passed to `run()`. This method must be
    /// called right after the server sends the command, so that the estimate is
    /// accurate. `signed_command` is the whole remote command and its signature,
    /// as the server sent them.
    pub fn init(
        &mut self,
        now: TimeTicks,
        command: &RemoteCommand,
        signed_command: &SignedData,
    ) -> bool {
        {
            let mut state = self.state.borrow_mut();
            debug_assert_eq!(state.status, Status::NotInitialized);
            state.status = Status::Invalid;
        }
        if !command.has_type() || !command.has_command_id() {
            return false;
        }
        debug_assert_eq!(command.r#type(), self.behavior.get_type());
        let issued_time = if command.has_age_of_command() {
            // The age of the command estimates the issued time as a local
            // TimeTicks. It is only an estimate, since the time the response
            // took to reach us is lost.
            now - TimeDelta::from_millis(command.age_of_command())
        } else {
            // Without the age, the command is assumed to be issued just now.
            now
        };
        {
            let mut state = self.state.borrow_mut();
            state.unique_id = command.command_id();
            state.signed_command = signed_command.clone();
            state.issued_time = issued_time;
        }
        // The payload may contain a crypto key, so the C++ logs it only in
        // debugging mode, which is not ported.
        if !self.behavior.parse_command_payload(command.payload()) {
            return false;
        }
        self.state.borrow_mut().status = Status::NotStarted;
        true
    }

    /// `Run`. Runs the command asynchronously. `now` is the time used for
    /// marking the execution start. `now_ticks` is the time used for the
    /// expiration check. `finished_callback` runs once the command finishes,
    /// whether it succeeds, fails, or is terminated.
    ///
    /// Returns true if the task is posted and the command is marked as running.
    /// Returns false otherwise, for example if the command is invalid or
    /// expired.
    pub fn run(
        &mut self,
        now: Time,
        now_ticks: TimeTicks,
        finished_callback: FinishedCallback,
    ) -> bool {
        let issued_time = {
            let state = self.state.borrow();
            if state.status == Status::Invalid {
                return false;
            }
            debug_assert_eq!(state.status, Status::NotStarted);
            state.issued_time
        };
        if self.behavior.is_expired(issued_time, now_ticks) {
            self.state.borrow_mut().status = Status::Expired;
            return false;
        }
        let generation = {
            let mut state = self.state.borrow_mut();
            state.execution_started_time = now;
            state.status = Status::Running;
            state.finished_callback = Some(finished_callback);
            state.run_generation
        };
        let weak: Weak<RefCell<JobState>> = Rc::downgrade(&self.state);
        self.behavior.run_impl(Box::new(move |result, payload| {
            if let Some(state) = weak.upgrade() {
                on_command_execution_finished_with_result(&state, generation, result, payload);
            }
        }));
        // The command is expected to run asynchronously.
        debug_assert_eq!(self.status(), Status::Running);
        true
    }

    /// `Terminate`. Attempts to terminate the running tasks of the command. Does
    /// nothing if the command is already terminated or finished. After this call
    /// the finished callback never runs.
    pub fn terminate(&mut self) {
        if self.is_execution_finished() {
            return;
        }
        debug_assert_eq!(self.status(), Status::Running);
        {
            let mut state = self.state.borrow_mut();
            state.status = Status::Terminated;
            // Invalidates the callbacks of this run.
            state.run_generation += 1;
        }
        self.behavior.terminate_impl();
        // The callback is taken out before it runs, so that its drop and its
        // call do not overlap a borrow of the state.
        let finished_callback = self.state.borrow_mut().finished_callback.take();
        if let Some(finished_callback) = finished_callback {
            finished_callback();
        }
    }

    /// `GetCommandTimeout`.
    pub fn get_command_timeout(&self) -> TimeDelta {
        self.behavior.get_command_timeout()
    }

    /// `unique_id()`.
    pub fn unique_id(&self) -> UniqueIdType {
        self.state.borrow().unique_id
    }

    /// `issued_time()`.
    pub fn issued_time(&self) -> TimeTicks {
        self.state.borrow().issued_time
    }

    /// `execution_started_time()`.
    pub fn execution_started_time(&self) -> Time {
        self.state.borrow().execution_started_time
    }

    /// `status()`.
    pub fn status(&self) -> Status {
        self.state.borrow().status
    }

    /// `signed_command()`. Protected in C++, for the subclasses. The behaviour
    /// does not see the job here, so the accessor is public, and returns a copy.
    pub fn signed_command(&self) -> SignedData {
        self.state.borrow().signed_command.clone()
    }

    /// `GetResult`. The result of the job, or `RESULT_IGNORED` until the command
    /// has finished with success or failure. `None` for an acked command, which
    /// sends no result.
    pub fn get_result(&self) -> Option<RemoteCommandResult_ResultType> {
        match self.status() {
            Status::Succeeded => Some(RemoteCommandResult_ResultType::RESULT_SUCCESS),
            Status::Failed => Some(RemoteCommandResult_ResultType::RESULT_FAILURE),
            // No result is sent when the command is in the acked state.
            Status::Acked => None,
            _ => Some(RemoteCommandResult_ResultType::RESULT_IGNORED),
        }
    }

    /// `IsExecutionFinished`.
    pub fn is_execution_finished(&self) -> bool {
        matches!(
            self.status(),
            Status::Succeeded | Status::Failed | Status::Terminated
        )
    }

    /// `GetResultPayload`. The payload that is sent to the server, or `None`.
    /// The job keeps it, so the value is a copy.
    pub fn get_result_payload(&self) -> Option<String> {
        let state = self.state.borrow();
        debug_assert!(matches!(
            state.status,
            Status::Succeeded | Status::Failed | Status::Acked
        ));
        state.result_payload.clone()
    }
}

impl Drop for RemoteCommandJob {
    /// `~RemoteCommandJob`. A running command is terminated.
    fn drop(&mut self) {
        if self.status() == Status::Running {
            self.terminate();
        }
    }
}

/// `OnCommandExecutionFinishedWithResult`. Called by the callback of the
/// behaviour. A callback of an earlier run (`generation`) does nothing.
fn on_command_execution_finished_with_result(
    state: &Rc<RefCell<JobState>>,
    generation: u64,
    result: ResultType,
    result_payload: Option<String>,
) {
    let finished_callback = {
        let mut state = state.borrow_mut();
        if state.run_generation != generation {
            return;
        }
        debug_assert_eq!(state.status, Status::Running);
        state.status = result_type_to_status(result);
        state.result_payload = result_payload;
        state.finished_callback.take()
    };
    if let Some(finished_callback) = finished_callback {
        finished_callback();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::{Time, TimeDelta, TimeTicks};
    use chromium_proto::components::policy::proto::device_management_backend::RemoteCommandResult_ResultType;

    use super::*;

    type PendingCallback = Rc<RefCell<Option<CallbackWithResult>>>;

    /// A behaviour that keeps its result callback, so that the test decides when
    /// the command finishes, as an asynchronous command does.
    struct TestBehavior {
        pending: PendingCallback,
        parse_ok: bool,
        terminated: Rc<Cell<bool>>,
    }

    impl RemoteCommandBehavior for TestBehavior {
        fn get_type(&self) -> RemoteCommand_Type {
            RemoteCommand_Type::COMMAND_ECHO_TEST
        }

        fn parse_command_payload(&mut self, _command_payload: &str) -> bool {
            self.parse_ok
        }

        fn run_impl(&mut self, result_callback: CallbackWithResult) {
            *self.pending.borrow_mut() = Some(result_callback);
        }

        fn terminate_impl(&mut self) {
            self.terminated.set(true);
        }
    }

    fn behavior(pending: &PendingCallback, parse_ok: bool) -> (Box<TestBehavior>, Rc<Cell<bool>>) {
        let terminated = Rc::new(Cell::new(false));
        (
            Box::new(TestBehavior {
                pending: Rc::clone(pending),
                parse_ok,
                terminated: Rc::clone(&terminated),
            }),
            terminated,
        )
    }

    fn command(age_ms: i64) -> RemoteCommand {
        RemoteCommand {
            r#type: Some(RemoteCommand_Type::COMMAND_ECHO_TEST),
            command_id: Some(42),
            age_of_command: Some(age_ms),
            payload: Some(String::from("payload")),
            ..Default::default()
        }
    }

    fn flag_callback(flag: &Rc<Cell<bool>>) -> FinishedCallback {
        let flag = Rc::clone(flag);
        Box::new(move || flag.set(true))
    }

    #[test]
    fn type_names_match_the_c_plus_plus_names() {
        assert_eq!(
            remote_command_type_name(RemoteCommand_Type::DEVICE_REBOOT),
            "DEVICE_REBOOT"
        );
        assert_eq!(
            remote_command_type_name(RemoteCommand_Type(99)),
            "Unknown type 99"
        );
    }

    #[test]
    fn init_requires_type_and_command_id() {
        let pending = Rc::new(RefCell::new(None));
        let (behavior, _) = behavior(&pending, true);
        let mut job = RemoteCommandJob::new(behavior);
        let missing_id = RemoteCommand {
            command_id: None,
            ..command(0)
        };
        assert!(!job.init(TimeTicks::default(), &missing_id, &SignedData::default()));
        assert_eq!(job.status(), Status::Invalid);
    }

    #[test]
    fn init_with_failing_payload_is_invalid() {
        let pending = Rc::new(RefCell::new(None));
        let (behavior, _) = behavior(&pending, false);
        let mut job = RemoteCommandJob::new(behavior);
        assert!(!job.init(TimeTicks::default(), &command(0), &SignedData::default()));
        assert_eq!(job.status(), Status::Invalid);
    }

    #[test]
    fn init_estimates_issued_time_from_age() {
        let pending = Rc::new(RefCell::new(None));
        let (behavior, _) = behavior(&pending, true);
        let mut job = RemoteCommandJob::new(behavior);
        let now = TimeTicks::default() + TimeDelta::from_minutes(1);
        assert!(job.init(now, &command(1000), &SignedData::default()));
        assert_eq!(job.status(), Status::NotStarted);
        assert_eq!(job.unique_id(), 42);
        assert_eq!(job.issued_time(), now - TimeDelta::from_millis(1000));
    }

    #[test]
    fn expired_command_does_not_run() {
        let pending = Rc::new(RefCell::new(None));
        let (behavior, _) = behavior(&pending, true);
        let mut job = RemoteCommandJob::new(behavior);
        assert!(job.init(TimeTicks::default(), &command(0), &SignedData::default()));
        let later = TimeTicks::default() + TimeDelta::from_minutes(11);
        let finished = Rc::new(Cell::new(false));
        assert!(!job.run(Time::default(), later, flag_callback(&finished)));
        assert_eq!(job.status(), Status::Expired);
        assert!(pending.borrow().is_none());
    }

    #[test]
    fn success_runs_the_finished_callback_and_reports_the_result() {
        let pending = Rc::new(RefCell::new(None));
        let (behavior, _) = behavior(&pending, true);
        let mut job = RemoteCommandJob::new(behavior);
        assert!(job.init(TimeTicks::default(), &command(0), &SignedData::default()));
        let finished = Rc::new(Cell::new(false));
        assert!(job.run(
            Time::default(),
            TimeTicks::default(),
            flag_callback(&finished)
        ));
        assert_eq!(job.status(), Status::Running);
        let callback = pending.borrow_mut().take().expect("the command started");
        callback(ResultType::Success, Some(String::from("done")));
        assert!(finished.get());
        assert_eq!(job.status(), Status::Succeeded);
        assert_eq!(
            job.get_result(),
            Some(RemoteCommandResult_ResultType::RESULT_SUCCESS)
        );
        assert_eq!(job.get_result_payload(), Some(String::from("done")));
        assert!(job.is_execution_finished());
    }

    #[test]
    fn acked_command_sends_no_result() {
        let pending = Rc::new(RefCell::new(None));
        let (behavior, _) = behavior(&pending, true);
        let mut job = RemoteCommandJob::new(behavior);
        assert!(job.init(TimeTicks::default(), &command(0), &SignedData::default()));
        let finished = Rc::new(Cell::new(false));
        assert!(job.run(
            Time::default(),
            TimeTicks::default(),
            flag_callback(&finished)
        ));
        let callback = pending.borrow_mut().take().expect("the command started");
        callback(ResultType::Acked, None);
        assert_eq!(job.status(), Status::Acked);
        assert_eq!(job.get_result(), None);
        assert_eq!(job.get_result_payload(), None);
    }

    #[test]
    fn terminate_stops_the_callback_from_running() {
        let pending = Rc::new(RefCell::new(None));
        let (behavior, terminated) = behavior(&pending, true);
        let mut job = RemoteCommandJob::new(behavior);
        assert!(job.init(TimeTicks::default(), &command(0), &SignedData::default()));
        let finished = Rc::new(Cell::new(false));
        assert!(job.run(
            Time::default(),
            TimeTicks::default(),
            flag_callback(&finished)
        ));
        let callback = pending.borrow_mut().take().expect("the command started");
        job.terminate();
        assert!(terminated.get());
        assert!(finished.get(), "Terminate runs the finished callback");
        assert_eq!(job.status(), Status::Terminated);
        assert_eq!(
            job.get_result(),
            Some(RemoteCommandResult_ResultType::RESULT_IGNORED)
        );
        // A late result from the terminated run changes nothing.
        callback(ResultType::Success, None);
        assert_eq!(job.status(), Status::Terminated);
    }

    #[test]
    fn dropping_a_running_job_terminates_it() {
        let pending = Rc::new(RefCell::new(None));
        let (behavior, terminated) = behavior(&pending, true);
        let finished = Rc::new(Cell::new(false));
        {
            let mut job = RemoteCommandJob::new(behavior);
            assert!(job.init(TimeTicks::default(), &command(0), &SignedData::default()));
            assert!(job.run(
                Time::default(),
                TimeTicks::default(),
                flag_callback(&finished)
            ));
        }
        assert!(terminated.get());
        assert!(finished.get());
    }

    #[test]
    fn default_timeout_is_ten_minutes() {
        let pending = Rc::new(RefCell::new(None));
        let (behavior, _) = behavior(&pending, true);
        let job = RemoteCommandJob::new(behavior);
        assert_eq!(job.get_command_timeout(), TimeDelta::from_minutes(10));
    }
}
