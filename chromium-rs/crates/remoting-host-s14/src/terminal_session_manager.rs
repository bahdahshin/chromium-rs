// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/terminal_session_manager.{h,cc}`: the active
//! terminal sessions, their IDs, and the restoration of persistent sessions.
//!
//! Differences from the C++:
//! - The C++ restores persistent terminals on a thread pool, then replies on
//!   the origin sequence. Here both run as tasks of one [`TaskQueue`]. The
//!   listing of the persistent terminals is still done after `Start()` has
//!   returned, and the reply still runs later.
//! - The C++ `DeleteSoon()` posts the destruction of a session. Here the
//!   session is dropped by a task on the same queue.
//! - A session can call back into the manager from inside its own `start()`,
//!   as it does in C++ when a start fails at once. The manager cannot borrow
//!   the session at that point, so the operations on it (write, resize,
//!   terminate, detach) are queued, and run when `start()` returns. The
//!   session is not reachable through [`TerminalSessionManager::get_terminal_session`]
//!   while it is in that call.
//! - The callbacks that the C++ may leave null are always set. A callback that
//!   has not been set does nothing.
//! - Log output is left out.
//! - Locations of errors name the C++ file, so the messages are the same as
//!   those of the C++.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use remoting_base_s1::loggable::Location;
use remoting_host_s10::terminal_session::{TerminalSession, TerminalSessionPlatform};
use remoting_host_s6::terminal_error::{Reason, TerminalError};

pub use remoting_host_s10::terminal_session::{ExitCallback, OutputCallback, ProcessInfoCallback};

/// `TerminalSessionManager::RestoredCallback`: called with the ID of each
/// persistent terminal that has been restored.
pub type RestoredCallback = Rc<dyn Fn(i32)>;

/// `TerminalSessionManager::CreateTerminalCallback`: called with the ID of the
/// new session once it has started, or with the reason it did not start.
pub type CreateTerminalCallback = Box<dyn FnOnce(Result<i32, TerminalError>)>;

/// The location of an error in `terminal_session_manager.cc`, at `line`.
fn cpp_location(line: u32) -> Location {
    Location::new("remoting/host/terminal_session_manager.cc", line)
}

/// An operation on a session that is not running yet, or that is running its
/// own `start()`.
enum Operation {
    Write(Vec<u8>),
    Resize(u32, u32),
    Terminate,
    Detach,
}

impl Operation {
    fn run(self, session: &mut dyn TerminalSession) {
        match self {
            Self::Write(data) => session.write(&data),
            Self::Resize(width, height) => session.resize(width, height),
            Self::Terminate => session.terminate(),
            Self::Detach => session.detach(),
        }
    }
}

/// One session of the manager. The session is taken out while its `start()`
/// runs, so operations that arrive in that time wait in `deferred`.
struct SessionSlot {
    session: RefCell<Option<Box<dyn TerminalSession>>>,
    deferred: RefCell<VecDeque<Operation>>,
}

impl SessionSlot {
    fn new(session: Box<dyn TerminalSession>) -> Rc<Self> {
        Rc::new(Self {
            session: RefCell::new(Some(session)),
            deferred: RefCell::new(VecDeque::new()),
        })
    }

    /// Runs `operation` now, or when the session has returned from `start()` or
    /// from the operation that is running. The session is taken out of the slot
    /// while it runs, so a call back into the manager from the session does not
    /// borrow the slot twice.
    fn apply(&self, operation: Operation) {
        let taken = self.session.borrow_mut().take();
        let Some(mut session) = taken else {
            self.deferred.borrow_mut().push_back(operation);
            return;
        };
        operation.run(session.as_mut());
        *self.session.borrow_mut() = Some(session);
        self.run_deferred();
    }

    /// Calls `start()` of the session. The callback may run during the call.
    fn start(&self, callback: Box<dyn FnOnce(Result<(), TerminalError>)>) {
        let taken = self.session.borrow_mut().take();
        let Some(mut session) = taken else {
            return;
        };
        session.start(callback);
        *self.session.borrow_mut() = Some(session);
        self.run_deferred();
    }

    fn run_deferred(&self) {
        loop {
            let next = self.deferred.borrow_mut().pop_front();
            match next {
                Some(operation) => self.apply(operation),
                None => break,
            }
        }
    }
}

/// A session that the manager holds, as returned by
/// [`TerminalSessionManager::get_terminal_session`].
pub struct TerminalSessionRef(Rc<SessionSlot>);

impl TerminalSessionRef {
    /// Calls `f` with the session. Returns `None` while the session is running
    /// its own `start()`. Operations that the manager receives during `f` are
    /// run when `f` returns.
    pub fn with_session<R>(&self, f: impl FnOnce(&mut dyn TerminalSession) -> R) -> Option<R> {
        let taken = self
            .0
            .session
            .try_borrow_mut()
            .ok()
            .and_then(|mut slot| slot.take())?;
        let mut session = taken;
        let result = f(session.as_mut());
        *self.0.session.borrow_mut() = Some(session);
        self.0.run_deferred();
        Some(result)
    }

    /// Whether `other` refers to the same session.
    pub fn is_same_session(&self, other: &TerminalSessionRef) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The state of a manager. The callbacks of the sessions refer to it through a
/// `Weak`, as the C++ refers to the manager through a `WeakPtr`.
struct State {
    platform: Rc<dyn TerminalSessionPlatform>,
    task_queue: TaskQueue,
    output_callback: OutputCallback,
    exit_callback: ExitCallback,
    process_info_callback: ProcessInfoCallback,
    restored_callback: RestoredCallback,
    sessions: BTreeMap<i32, Rc<SessionSlot>>,
    next_id: i32,
    is_restoring: bool,
    is_detached: bool,
}

type Shared = Rc<RefCell<State>>;

/// `TerminalSessionManager`: manages the lifetimes of the active terminal
/// sessions.
pub struct TerminalSessionManager {
    state: Shared,
}

impl TerminalSessionManager {
    /// Creates a manager. `platform` creates the sessions, and `task_queue` runs
    /// the restoration and the deferred deletions of the sessions.
    pub fn new(platform: Rc<dyn TerminalSessionPlatform>, task_queue: TaskQueue) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                platform,
                task_queue,
                output_callback: Rc::new(|_: i32, _: &[u8]| {}),
                exit_callback: Rc::new(|_: i32| {}),
                process_info_callback: Rc::new(|_: i32, _: bool, _: &[u8]| {}),
                restored_callback: Rc::new(|_: i32| {}),
                sessions: BTreeMap::new(),
                next_id: 1,
                is_restoring: false,
                is_detached: false,
            })),
        }
    }

    /// Restores all persistent terminal sessions asynchronously.
    ///
    /// Expected usage: called once when a connection is established, before any
    /// other method. `get_terminal_session_ids()` lists the sessions restored so
    /// far. `create_terminal()` fails while the restoration is in progress, and
    /// `write_terminal()` and `resize_terminal()` fail for a session that is not
    /// restored yet.
    pub fn start(
        &self,
        output_callback: OutputCallback,
        exit_callback: ExitCallback,
        process_info_callback: ProcessInfoCallback,
        restored_callback: RestoredCallback,
    ) {
        let (platform, task_queue) = {
            let mut state = self.state.borrow_mut();
            state.restored_callback = restored_callback;
            debug_assert!(state.sessions.is_empty());
            if state.is_restoring {
                // LOG(ERROR): cannot restore persistent terminals while already
                // restoring.
                return;
            }
            state.output_callback = output_callback;
            state.exit_callback = exit_callback;
            state.process_info_callback = process_info_callback;
            state.is_restoring = true;
            (state.platform.clone(), state.task_queue.clone())
        };
        let weak = Rc::downgrade(&self.state);
        task_queue.post(move || {
            // The listing is blocking, as in the C++, and its reply follows.
            let restored_ids = platform.get_persistent_terminal_ids();
            on_persistent_terminal_ids_retrieved(&weak, restored_ids);
        });
    }

    /// Creates a new terminal session with the stored callbacks. `callback` is
    /// called with the ID of the session once it has started, or with the
    /// reason it could not be created. It may be called at once.
    pub fn create_terminal(&self, callback: CreateTerminalCallback) {
        let weak = Rc::downgrade(&self.state);
        let created = {
            let mut state = self.state.borrow_mut();
            if state.is_restoring {
                Err(TerminalError::new(
                    cpp_location(line!()),
                    Reason::Busy,
                    "Cannot create terminal while restoring persistent terminals",
                    None,
                ))
            } else if state.next_id == i32::MAX {
                Err(TerminalError::new(
                    cpp_location(line!()),
                    Reason::InternalError,
                    "Maximum terminal ID reached",
                    None,
                ))
            } else {
                let id = state.next_id;
                state.next_id += 1;
                let session = state.platform.clone().create(
                    state.output_callback.clone(),
                    exit_callback_for(&weak, id),
                    state.process_info_callback.clone(),
                    id,
                );
                match session {
                    None => Err(TerminalError::new(
                        cpp_location(line!()),
                        Reason::InternalError,
                        "Terminal sessions are not supported on this platform",
                        None,
                    )),
                    Some(session) => {
                        let slot = SessionSlot::new(session);
                        state.sessions.insert(id, slot.clone());
                        Ok((id, slot))
                    }
                }
            }
        };
        match created {
            Err(error) => callback(Err(error)),
            Ok((id, slot)) => slot.start(Box::new(move |result| {
                on_terminal_started(&weak, id, callback, result);
            })),
        }
    }

    /// Writes data to the terminal session.
    pub fn write_terminal(&self, terminal_id: i32, data: &[u8]) {
        // LOG(ERROR) if there is no session for the terminal ID.
        if let Some(slot) = find_slot(&self.state, terminal_id) {
            slot.apply(Operation::Write(data.to_vec()));
        }
    }

    /// Resizes the terminal rows and columns of the session.
    pub fn resize_terminal(&self, terminal_id: i32, width: u32, height: u32) {
        // LOG(ERROR) if there is no session for the terminal ID.
        if let Some(slot) = find_slot(&self.state, terminal_id) {
            slot.apply(Operation::Resize(width, height));
        }
    }

    /// Closes and destroys the terminal session.
    pub fn close_terminal(&self, terminal_id: i32) {
        let removed = self.state.borrow_mut().sessions.remove(&terminal_id);
        if let Some(slot) = removed {
            slot.apply(Operation::Terminate);
        }
    }

    /// Detaches all terminal sessions from the manager. The sessions stay
    /// alive, and no callback of the manager runs after this.
    pub fn detach_all_sessions(&self) {
        detach_all_sessions(&self.state);
    }

    /// Returns the terminal session with the given ID, or `None` if there is
    /// none.
    pub fn get_terminal_session(&self, terminal_id: i32) -> Option<TerminalSessionRef> {
        find_slot(&self.state, terminal_id).map(TerminalSessionRef)
    }

    /// Returns the IDs of the terminal sessions, in increasing order.
    pub fn get_terminal_session_ids(&self) -> Vec<i32> {
        self.state.borrow().sessions.keys().copied().collect()
    }
}

impl Drop for TerminalSessionManager {
    fn drop(&mut self) {
        detach_all_sessions(&self.state);
    }
}

/// The manager if it still exists and has not been detached.
fn live(weak: &Weak<RefCell<State>>) -> Option<Shared> {
    weak.upgrade().filter(|shared| !shared.borrow().is_detached)
}

fn find_slot(shared: &Shared, terminal_id: i32) -> Option<Rc<SessionSlot>> {
    let found = shared.borrow().sessions.get(&terminal_id).cloned();
    found
}

/// The exit callback that a session of `id` is given. The session calls it with
/// its own ID.
fn exit_callback_for(weak: &Weak<RefCell<State>>, id: i32) -> ExitCallback {
    let weak = weak.clone();
    Rc::new(move |terminal_id: i32| {
        debug_assert_eq!(terminal_id, id);
        on_terminal_exited(&weak, terminal_id);
    })
}

/// `OnTerminalExited`: the session is removed, and the exit callback runs.
fn on_terminal_exited(weak: &Weak<RefCell<State>>, terminal_id: i32) {
    let Some(shared) = live(weak) else {
        return;
    };
    remove_session_soon(&shared, terminal_id);
    let callback = shared.borrow().exit_callback.clone();
    callback(terminal_id);
}

/// `OnTerminalStarted`: the session that `create_terminal()` made has started,
/// or failed to.
fn on_terminal_started(
    weak: &Weak<RefCell<State>>,
    terminal_id: i32,
    callback: CreateTerminalCallback,
    result: Result<(), TerminalError>,
) {
    // The callback is not run if the manager is gone or detached.
    let Some(shared) = live(weak) else {
        return;
    };
    match result {
        Err(error) => {
            remove_session_soon(&shared, terminal_id);
            callback(Err(error));
        }
        Ok(()) => callback(Ok(terminal_id)),
    }
}

/// `OnRestoredTerminalStarted`: a restored session has started, or failed to.
fn on_restored_terminal_started(
    weak: &Weak<RefCell<State>>,
    terminal_id: i32,
    result: Result<(), TerminalError>,
) {
    let Some(shared) = live(weak) else {
        return;
    };
    match result {
        // LOG(ERROR): failed to restore terminal session for ID.
        Err(_) => remove_session_soon(&shared, terminal_id),
        Ok(()) => {
            let callback = shared.borrow().restored_callback.clone();
            callback(terminal_id);
        }
    }
}

/// `RemoveSessionSoon`: removes the session from the map, and deletes it in a
/// later task, so that it is not deleted while it runs one of its callbacks.
fn remove_session_soon(shared: &Shared, terminal_id: i32) {
    let removed = shared.borrow_mut().sessions.remove(&terminal_id);
    if let Some(slot) = removed {
        let task_queue = shared.borrow().task_queue.clone();
        task_queue.post(move || drop(slot));
    }
}

/// `OnPersistentTerminalIdsRetrieved`: restores the persistent sessions in
/// increasing order of their IDs.
fn on_persistent_terminal_ids_retrieved(weak: &Weak<RefCell<State>>, restored_ids: Vec<i32>) {
    let Some(shared) = live(weak) else {
        return;
    };
    let ids_to_restore = {
        let mut state = shared.borrow_mut();
        let mut ids_to_restore = BTreeSet::new();
        for id in restored_ids {
            // LOG(WARNING): ignoring invalid persistent terminal ID.
            if id <= 0 {
                continue;
            }
            // The next ID is after the largest restored ID. If the ID is the
            // maximum value, the next ID stays at the maximum.
            if id >= state.next_id {
                state.next_id = if id == i32::MAX { id } else { id + 1 };
            }
            // LOG(INFO): ignoring duplicate terminal ID.
            ids_to_restore.insert(id);
        }
        ids_to_restore
    };

    for id in ids_to_restore {
        restore_terminal(&shared, id);
    }
    shared.borrow_mut().is_restoring = false;
}

/// `RestoreTerminal`: creates a session for a persistent terminal, and starts it.
fn restore_terminal(shared: &Shared, terminal_id: i32) {
    // LOG(ERROR): invalid terminal ID.
    if terminal_id <= 0 {
        return;
    }
    let weak = Rc::downgrade(shared);
    let session = {
        let state = shared.borrow();
        state.platform.clone().create(
            state.output_callback.clone(),
            exit_callback_for(&weak, terminal_id),
            state.process_info_callback.clone(),
            terminal_id,
        )
    };
    // LOG(ERROR): failed to restore terminal session for ID.
    let Some(session) = session else {
        return;
    };
    let slot = SessionSlot::new(session);
    let replaced = shared
        .borrow_mut()
        .sessions
        .insert(terminal_id, slot.clone());
    drop(replaced);
    slot.start(Box::new(move |result| {
        on_restored_terminal_started(&weak, terminal_id, result);
    }));
}

/// `DetachAllSessions`: detaches the sessions, and drops the map. The sessions
/// stay alive while their starts or deletions are pending.
fn detach_all_sessions(shared: &Shared) {
    let sessions = {
        let mut state = shared.borrow_mut();
        if state.is_detached {
            return;
        }
        state.is_detached = true;
        state.is_restoring = false;
        std::mem::take(&mut state.sessions)
    };
    for slot in sessions.values() {
        slot.apply(Operation::Detach);
    }
}

#[cfg(test)]
mod tests;
