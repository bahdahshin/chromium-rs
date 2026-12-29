// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `TerminalSessionManager`, with `FakeTerminalSession`, which is the
//! fake of `remoting/host/fake_terminal_session.{h,cc}`. The fake's static
//! state is per thread, so that tests on other threads do not share it.

use super::*;
use remoting_base_s1::from_here;
use remoting_host_s10::terminal_session::StartCallback;
use std::cell::Cell;

type Recorder<T> = Rc<RefCell<Vec<T>>>;

thread_local! {
    static ACTIVE: RefCell<Vec<Weak<RefCell<FakeState>>>> = const { RefCell::new(Vec::new()) };
    static TERMINATED: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
    static NEXT_START_ERROR: RefCell<Option<TerminalError>> = const { RefCell::new(None) };
    static DEFER_START: Cell<bool> = const { Cell::new(false) };
    static PERSISTENT_IDS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
}

/// The state of one fake session.
struct FakeState {
    id: i32,
    exit_cb: ExitCallback,
    process_info_cb: ProcessInfoCallback,
    pending_start: Option<StartCallback>,
    inputs: Vec<Vec<u8>>,
    resizes: Vec<(u32, u32)>,
    is_terminated: bool,
    is_detached: bool,
}

/// A handle on a fake session, as `base::WeakPtr<FakeTerminalSession>` is in C++.
#[derive(Clone)]
struct FakeHandle(Rc<RefCell<FakeState>>);

impl FakeHandle {
    /// `CompleteStart`: runs the pending start callback, unless the session was
    /// detached or terminated.
    fn complete_start(&self, result: Result<(), TerminalError>) {
        let callback = self.0.borrow_mut().pending_start.take();
        let Some(callback) = callback else {
            panic!("CompleteStart() without a pending start");
        };
        let (is_detached, is_terminated) = {
            let state = self.0.borrow();
            (state.is_detached, state.is_terminated)
        };
        if is_detached || is_terminated {
            return;
        }
        callback(result);
    }

    fn has_pending_start(&self) -> bool {
        self.0.borrow().pending_start.is_some()
    }

    fn inputs(&self) -> Vec<Vec<u8>> {
        self.0.borrow().inputs.clone()
    }

    fn resizes(&self) -> Vec<(u32, u32)> {
        self.0.borrow().resizes.clone()
    }

    /// `TriggerExit`: calls the exit callback with the ID.
    fn trigger_exit(&self) {
        let (callback, id) = {
            let state = self.0.borrow();
            (state.exit_cb.clone(), state.id)
        };
        callback(id);
    }

    /// `TriggerProcessInfo`: calls the process info callback with the ID.
    fn trigger_process_info(&self, is_active: bool, process_name: &str) {
        let (callback, id) = {
            let state = self.0.borrow();
            (state.process_info_cb.clone(), state.id)
        };
        callback(id, is_active, process_name.as_bytes());
    }
}

/// `FakeTerminalSession`: a session whose start, input and termination are
/// recorded, and whose start can be deferred.
struct FakeTerminalSession {
    state: Rc<RefCell<FakeState>>,
}

impl FakeTerminalSession {
    fn new(exit_cb: ExitCallback, process_info_cb: ProcessInfoCallback, id: i32) -> Self {
        let state = Rc::new(RefCell::new(FakeState {
            id,
            exit_cb,
            process_info_cb,
            pending_start: None,
            inputs: Vec::new(),
            resizes: Vec::new(),
            is_terminated: false,
            is_detached: false,
        }));
        ACTIVE.with_borrow_mut(|list| list.push(Rc::downgrade(&state)));
        Self { state }
    }
}

impl Drop for FakeTerminalSession {
    fn drop(&mut self) {
        let own = Rc::as_ptr(&self.state);
        ACTIVE.with_borrow_mut(|list| list.retain(|weak| !std::ptr::eq(weak.as_ptr(), own)));
    }
}

impl TerminalSession for FakeTerminalSession {
    fn start(&mut self, callback: StartCallback) {
        assert!(self.state.borrow().pending_start.is_none());
        let next_error = NEXT_START_ERROR.with_borrow_mut(Option::take);
        if let Some(error) = next_error {
            callback(Err(error));
            return;
        }
        self.state.borrow_mut().pending_start = Some(callback);
        if !DEFER_START.get() {
            FakeHandle(self.state.clone()).complete_start(Ok(()));
        }
    }

    fn write(&mut self, data: &[u8]) {
        self.state.borrow_mut().inputs.push(data.to_vec());
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.state.borrow_mut().resizes.push((width, height));
    }

    fn terminate(&mut self) {
        let id = {
            let mut state = self.state.borrow_mut();
            if state.is_terminated {
                return;
            }
            state.is_detached = true;
            state.is_terminated = true;
            state.id
        };
        TERMINATED.with_borrow_mut(|list| list.push(id));
    }

    fn detach(&mut self) {
        self.state.borrow_mut().is_detached = true;
    }
}

/// The platform that makes fake sessions.
struct FakePlatform;

impl TerminalSessionPlatform for FakePlatform {
    fn is_supported(&self) -> bool {
        true
    }

    fn create(
        &self,
        _output_cb: OutputCallback,
        exit_cb: ExitCallback,
        process_info_cb: ProcessInfoCallback,
        id: i32,
    ) -> Option<Box<dyn TerminalSession>> {
        Some(Box::new(FakeTerminalSession::new(
            exit_cb,
            process_info_cb,
            id,
        )))
    }

    fn get_persistent_terminal_ids(&self) -> Vec<i32> {
        PERSISTENT_IDS.with_borrow(Clone::clone)
    }
}

/// `FakeTerminalSession::ResetStaticState`.
fn reset_static_state() {
    NEXT_START_ERROR.with_borrow_mut(|error| *error = None);
    DEFER_START.set(false);
    TERMINATED.with_borrow_mut(Vec::clear);
    PERSISTENT_IDS.with_borrow_mut(Vec::clear);
}

/// `FakeTerminalSession::GetActiveSessions`.
fn active_sessions() -> Vec<FakeHandle> {
    ACTIVE.with_borrow(|list| {
        list.iter()
            .filter_map(Weak::upgrade)
            .map(FakeHandle)
            .collect()
    })
}

fn was_terminated(id: i32) -> bool {
    TERMINATED.with_borrow(|list| list.contains(&id))
}

fn set_next_start_error(error: TerminalError) {
    NEXT_START_ERROR.with_borrow_mut(|next| *next = Some(error));
}

fn set_defer_start(defer: bool) {
    DEFER_START.set(defer);
}

fn set_persistent_terminal_ids(ids: Vec<i32>) {
    PERSISTENT_IDS.with_borrow_mut(|persistent| *persistent = ids);
}

/// The fixture of the tests: a manager, and recorders of its callbacks.
struct Fixture {
    queue: TaskQueue,
    manager: TerminalSessionManager,
    exits: Recorder<i32>,
    restored: Recorder<i32>,
    process_infos: Recorder<(i32, bool, Vec<u8>)>,
}

impl Fixture {
    fn new() -> Self {
        reset_static_state();
        let queue = TaskQueue::default();
        let platform: Rc<dyn TerminalSessionPlatform> = Rc::new(FakePlatform);
        Self {
            manager: TerminalSessionManager::new(platform, queue.clone()),
            queue,
            exits: Rc::default(),
            restored: Rc::default(),
            process_infos: Rc::default(),
        }
    }

    fn start_callbacks(
        &self,
    ) -> (
        OutputCallback,
        ExitCallback,
        ProcessInfoCallback,
        RestoredCallback,
    ) {
        let exits = self.exits.clone();
        let restored = self.restored.clone();
        let process_infos = self.process_infos.clone();
        (
            Rc::new(|_: i32, _: &[u8]| {}),
            Rc::new(move |id: i32| exits.borrow_mut().push(id)),
            Rc::new(move |id: i32, is_active: bool, name: &[u8]| {
                process_infos
                    .borrow_mut()
                    .push((id, is_active, name.to_vec()));
            }),
            Rc::new(move |id: i32| restored.borrow_mut().push(id)),
        )
    }

    /// `StartManager()`: starts the manager, and runs the tasks until idle.
    fn start_manager(&self) {
        self.start_manager_without_running();
        self.queue.run_until_idle();
    }

    fn start_manager_without_running(&self) {
        let (output, exit, process_info, restored) = self.start_callbacks();
        self.manager.start(output, exit, process_info, restored);
    }

    /// `CreateTerminal()`: the result, which is expected at once.
    fn create_terminal(&self) -> Result<i32, TerminalError> {
        let result = self.create_terminal_with_callback();
        let outcome = result.borrow_mut().take();
        outcome.unwrap_or_else(|| Err(some_error(Reason::InternalError, "Not ready")))
    }

    fn create_terminal_with_callback(&self) -> Rc<RefCell<Option<Result<i32, TerminalError>>>> {
        let result: Rc<RefCell<Option<Result<i32, TerminalError>>>> = Rc::default();
        let sink = result.clone();
        self.manager.create_terminal(Box::new(move |outcome| {
            *sink.borrow_mut() = Some(outcome);
        }));
        result
    }

    /// Whether the terminal `id` is the session `handle`, by writing to it.
    fn is_session(&self, id: i32, handle: &FakeHandle) -> bool {
        let probe: &[u8] = b"probe";
        let written = self
            .manager
            .get_terminal_session(id)
            .and_then(|session| session.with_session(|s| s.write(probe)));
        written.is_some()
            && handle
                .inputs()
                .last()
                .is_some_and(|input| input.as_slice() == probe)
    }
}

fn some_error(reason: Reason, message: &str) -> TerminalError {
    TerminalError::new(from_here!(), reason, message, None)
}

#[test]
fn create_terminal_and_assigns_id() {
    let f = Fixture::new();
    f.start_manager();
    let id = f.create_terminal().expect("created");
    let id2 = f.create_terminal().expect("created");
    let id3 = f.create_terminal().expect("created");
    assert_eq!(id, 1);
    assert_eq!(id2, 2);
    assert_eq!(id3, 3);

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 3);
    assert!(f.is_session(id, &sessions[0]));
    assert!(f.is_session(id2, &sessions[1]));
    assert!(f.is_session(id3, &sessions[2]));
}

#[test]
fn start_failure_returns_error() {
    let f = Fixture::new();
    f.start_manager();
    set_next_start_error(TerminalError::new(
        from_here!(),
        Reason::PtyError,
        "start failed",
        Some(42),
    ));
    let error = f.create_terminal().expect_err("start fails");
    assert_eq!(error.reason, Reason::PtyError);
    assert_eq!(error.message, "start failed");
    assert_eq!(error.system_error_code, Some(42));
    assert!(f.manager.get_terminal_session_ids().is_empty());
    f.queue.run_until_idle();
    assert!(active_sessions().is_empty());
}

#[test]
fn create_terminal_waits_for_async_start() {
    let f = Fixture::new();
    f.start_manager();
    set_defer_start(true);
    let result = f.create_terminal_with_callback();
    assert!(result.borrow().is_none());

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 1);
    assert!(sessions[0].has_pending_start());
    sessions[0].complete_start(Ok(()));

    let outcome = result.borrow_mut().take();
    assert_eq!(outcome.expect("completed").expect("started"), 1);
    assert!(f.is_session(1, &sessions[0]));
}

#[test]
fn async_start_failure_returns_error() {
    let f = Fixture::new();
    f.start_manager();
    set_defer_start(true);
    let result = f.create_terminal_with_callback();

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 1);
    sessions[0].complete_start(Err(some_error(Reason::LaunchFailed, "launch failed")));

    let outcome = result.borrow_mut().take().expect("completed");
    let error = outcome.expect_err("start fails");
    assert_eq!(error.reason, Reason::LaunchFailed);
    assert_eq!(error.message, "launch failed");
    assert!(f.manager.get_terminal_session_ids().is_empty());
    assert!(f.exits.borrow().is_empty());
    f.queue.run_until_idle();
    assert!(active_sessions().is_empty());
}

#[test]
fn overlapping_creates_complete_in_start_order() {
    let f = Fixture::new();
    f.start_manager();
    set_defer_start(true);
    let result1 = f.create_terminal_with_callback();
    let result2 = f.create_terminal_with_callback();

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 2);

    // IDs are assigned when the request is made, but each callback runs when
    // its session finishes starting, so callbacks may run out of request order.
    sessions[1].complete_start(Ok(()));
    assert!(result1.borrow().is_none());
    let id2 = result2.borrow_mut().take().expect("completed");
    assert_eq!(id2.expect("started"), 2);

    sessions[0].complete_start(Ok(()));
    let id1 = result1.borrow_mut().take().expect("completed");
    assert_eq!(id1.expect("started"), 1);
}

#[test]
fn close_terminal_while_start_pending() {
    let f = Fixture::new();
    f.start_manager();
    set_defer_start(true);
    let result = f.create_terminal_with_callback();
    assert_eq!(active_sessions().len(), 1);

    f.manager.close_terminal(1);
    assert!(was_terminated(1));
    assert!(active_sessions().is_empty());
    assert!(f.manager.get_terminal_session_ids().is_empty());
    assert!(result.borrow().is_none());
}

#[test]
fn detach_all_sessions_while_start_pending() {
    let f = Fixture::new();
    f.start_manager();
    set_defer_start(true);
    let result = f.create_terminal_with_callback();
    assert_eq!(active_sessions().len(), 1);

    f.manager.detach_all_sessions();
    assert!(!was_terminated(1));
    assert!(active_sessions().is_empty());
    assert!(f.manager.get_terminal_session_ids().is_empty());
    assert!(result.borrow().is_none());
}

#[test]
fn restored_terminal_async_start_failure() {
    let f = Fixture::new();
    set_persistent_terminal_ids(vec![10]);
    set_defer_start(true);
    f.start_manager();

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(f.manager.get_terminal_session_ids(), vec![10]);

    sessions[0].complete_start(Err(some_error(Reason::LaunchFailed, "launch failed")));
    assert!(f.manager.get_terminal_session_ids().is_empty());
    assert!(f.exits.borrow().is_empty());
    f.queue.run_until_idle();
    assert!(active_sessions().is_empty());
}

#[test]
fn create_terminal_fails_when_max_id_reached() {
    let f = Fixture::new();
    set_persistent_terminal_ids(vec![i32::MAX]);
    f.start_manager();

    let error = f.create_terminal().expect_err("no ID left");
    assert_eq!(error.reason, Reason::InternalError);
    assert!(!error.message.is_empty());
    assert_eq!(error.system_error_code, None);
    assert!(error
        .location
        .file_name()
        .ends_with("terminal_session_manager.cc"));
}

#[test]
fn write_terminal_routes_correctly() {
    let f = Fixture::new();
    f.start_manager();
    let id = f.create_terminal().expect("created");
    assert_eq!(id, 1);

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 1);
    f.manager.write_terminal(id, b"hello");
    assert_eq!(sessions[0].inputs(), vec![b"hello".to_vec()]);
}

#[test]
fn resize_terminal_routes_correctly() {
    let f = Fixture::new();
    f.start_manager();
    let id = f.create_terminal().expect("created");
    assert_eq!(id, 1);

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 1);
    f.manager.resize_terminal(id, 80, 24);
    assert_eq!(sessions[0].resizes(), vec![(80, 24)]);
}

#[test]
fn close_terminal_destroys_and_terminates() {
    let f = Fixture::new();
    f.start_manager();
    let id = f.create_terminal().expect("created");
    assert_eq!(id, 1);

    assert_eq!(active_sessions().len(), 1);
    f.manager.close_terminal(id);
    assert!(was_terminated(id));
    assert!(active_sessions().is_empty());
    assert!(f.manager.get_terminal_session(id).is_none());
}

#[test]
fn get_terminal_session_and_ids() {
    let f = Fixture::new();
    f.start_manager();
    assert!(f.manager.get_terminal_session_ids().is_empty());

    let id1 = f.create_terminal().expect("created");
    let id2 = f.create_terminal().expect("created");
    assert_eq!(f.manager.get_terminal_session_ids(), vec![id1, id2]);
}

#[test]
fn detach_all_sessions_detaches_sessions() {
    let f = Fixture::new();
    f.start_manager();
    let id = f.create_terminal().expect("created");
    assert_eq!(id, 1);

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 1);
    f.manager.detach_all_sessions();

    // The terminal session is removed from the manager.
    assert!(f.manager.get_terminal_session(id).is_none());
    assert!(f.manager.get_terminal_session_ids().is_empty());
    // The fake is destroyed, and it was detached, not terminated.
    assert!(active_sessions().is_empty());
    assert!(!was_terminated(id));
}

#[test]
fn restore_persistent_terminals_without_collision() {
    let f = Fixture::new();
    set_persistent_terminal_ids(vec![20, -1, 10]);
    f.start_manager();

    // Restored terminals are reported in increasing order of ID.
    assert_eq!(*f.restored.borrow(), vec![10, 20]);
    assert_eq!(f.manager.get_terminal_session_ids(), vec![10, 20]);
    assert!(f.manager.get_terminal_session(10).is_some());
    assert!(f.manager.get_terminal_session(20).is_some());

    let post_restore_id = f.create_terminal().expect("created");
    assert_eq!(post_restore_id, 21);
}

#[test]
fn detach_all_sessions_cancels_pending_restoration() {
    let f = Fixture::new();
    set_persistent_terminal_ids(vec![10, 20]);
    f.start_manager_without_running();

    // Disconnect before the restoration task runs.
    f.manager.detach_all_sessions();
    f.queue.run_until_idle();

    // No session is restored, since the manager was detached.
    assert!(f.manager.get_terminal_session_ids().is_empty());
}

#[test]
fn create_terminal_fails_during_restore() {
    let f = Fixture::new();
    set_persistent_terminal_ids(vec![10, 20]);
    f.start_manager_without_running();

    // Creating a terminal while the restoration is in flight fails.
    let error = f.create_terminal().expect_err("busy");
    assert_eq!(error.reason, Reason::Busy);
    assert!(!error.message.is_empty());
    assert_eq!(error.system_error_code, None);

    f.queue.run_until_idle();
    assert_eq!(f.manager.get_terminal_session_ids().len(), 2);

    // After the restoration, the next ID follows the restored IDs.
    let post_restore_id = f.create_terminal().expect("created");
    assert_eq!(post_restore_id, 21);
}

#[test]
fn exit_removes_session_and_runs_exit_callback() {
    let f = Fixture::new();
    f.start_manager();
    let id = f.create_terminal().expect("created");

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 1);
    sessions[0].trigger_exit();
    assert_eq!(*f.exits.borrow(), vec![id]);
    assert!(f.manager.get_terminal_session_ids().is_empty());

    // The removed session is deleted in a later task, and it is not terminated.
    f.queue.run_until_idle();
    assert!(active_sessions().is_empty());
    assert!(!was_terminated(id));
}

#[test]
fn process_info_routes_correctly() {
    let f = Fixture::new();
    f.start_manager();
    let id = f.create_terminal().expect("created");

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 1);
    sessions[0].trigger_process_info(true, "vim");
    assert_eq!(*f.process_infos.borrow(), vec![(id, true, b"vim".to_vec())]);
}

#[test]
fn process_info_routes_correctly_on_restored_terminals() {
    let f = Fixture::new();
    set_persistent_terminal_ids(vec![10, 20]);
    f.start_manager();

    let sessions = active_sessions();
    assert_eq!(sessions.len(), 2);

    sessions[0].trigger_process_info(true, "bash");
    sessions[1].trigger_process_info(false, "~");
    assert_eq!(
        *f.process_infos.borrow(),
        vec![(10, true, b"bash".to_vec()), (20, false, b"~".to_vec())]
    );
}

#[test]
fn operations_during_with_session_are_deferred() {
    let f = Fixture::new();
    f.start_manager();
    let id = f.create_terminal().expect("created");

    let sessions = active_sessions();
    let session = f.manager.get_terminal_session(id).expect("session");
    // The manager cannot reach the session while it is in use, so its write is
    // run after the write of the closure, and nothing panics.
    session.with_session(|s| {
        f.manager.write_terminal(id, b"deferred");
        s.write(b"direct");
    });
    assert_eq!(
        sessions[0].inputs(),
        vec![b"direct".to_vec(), b"deferred".to_vec()]
    );
}

/// A session whose `write()` echoes the input through the output callback, as a
/// session that echoes does. The callback may call back into the manager.
struct EchoSession {
    id: i32,
    output: OutputCallback,
}

impl TerminalSession for EchoSession {
    fn start(&mut self, callback: StartCallback) {
        callback(Ok(()));
    }

    fn write(&mut self, data: &[u8]) {
        (self.output)(self.id, data);
    }

    fn resize(&mut self, _width: u32, _height: u32) {}

    fn terminate(&mut self) {}

    fn detach(&mut self) {}
}

/// The platform that makes echoing sessions.
struct EchoPlatform;

impl TerminalSessionPlatform for EchoPlatform {
    fn is_supported(&self) -> bool {
        true
    }

    fn create(
        &self,
        output_cb: OutputCallback,
        _exit_cb: ExitCallback,
        _process_info_cb: ProcessInfoCallback,
        id: i32,
    ) -> Option<Box<dyn TerminalSession>> {
        Some(Box::new(EchoSession {
            id,
            output: output_cb,
        }))
    }

    fn get_persistent_terminal_ids(&self) -> Vec<i32> {
        Vec::new()
    }
}

#[test]
fn callback_of_session_can_write_to_the_same_terminal() {
    let queue = TaskQueue::default();
    let platform: Rc<dyn TerminalSessionPlatform> = Rc::new(EchoPlatform);
    let manager = Rc::new(TerminalSessionManager::new(platform, queue.clone()));
    let echoes: Recorder<(i32, Vec<u8>)> = Rc::default();

    // The output callback writes "b" to the terminal when it receives "a". The
    // session is inside its own write() at that point.
    let weak = Rc::downgrade(&manager);
    let sink = echoes.clone();
    let output: OutputCallback = Rc::new(move |id: i32, data: &[u8]| {
        sink.borrow_mut().push((id, data.to_vec()));
        if data == b"a" {
            if let Some(manager) = weak.upgrade() {
                manager.write_terminal(id, b"b");
            }
        }
    });
    manager.start(
        output,
        Rc::new(|_: i32| {}),
        Rc::new(|_: i32, _: bool, _: &[u8]| {}),
        Rc::new(|_: i32| {}),
    );
    queue.run_until_idle();

    let created: Rc<RefCell<Option<i32>>> = Rc::default();
    let sink = created.clone();
    manager.create_terminal(Box::new(move |outcome| {
        *sink.borrow_mut() = outcome.ok();
    }));
    let id = created.borrow().expect("created");

    manager.write_terminal(id, b"a");
    // The write of "b" runs after the write of "a" has returned.
    assert_eq!(
        *echoes.borrow(),
        vec![(id, b"a".to_vec()), (id, b"b".to_vec())]
    );
}
