// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/simple_watcher.h`
//! and `.cc`: `mojo_legacy::SimpleWatcher`, which watches one handle and calls
//! back on a sequence.
//!
//! The C++ calls the global `Mojo*` trap functions. Here they are the trait
//! [`TrapFunctions`], which the caller passes to [`SimpleWatcher::new`]. The
//! C++ posts to a `SequencedTaskRunner`; here that is the trait
//! [`SequencedTaskRunner`], whose `post_task` may be called from any thread.
//!
//! How the C++ pointers map to Rust:
//!
//! - The trap context is a `Context` in the process-wide `CONTEXTS` table, keyed
//!   by an id that is passed to the trap as the trigger context. The table holds
//!   the reference that the C++ trigger holds; it is released when the trap
//!   reports `MOJO_LEGACY_RESULT_CANCELLED`.
//! - The C++ `WeakPtr<SimpleWatcher>` is a key in a thread-local table. The
//!   watcher's state is an `Rc<RefCell<Core>>`, and the table holds a `Weak` to
//!   it. A posted task looks the key up on the watcher's thread, so a task that
//!   runs after the watcher is gone does nothing.
//! - `InvalidateWeakPtrs()` is a generation number in the core, which is
//!   compared after a callback runs.
//!
//! Left out: `SEQUENCE_CHECKER` checks, `TRACE_EVENT` and the heap profiler
//! annotations, and `TaskAnnotator` IPC tags.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chromeos_ash_s1::mojo_types::{
    MojoHandleSignals, MojoResult, MOJO_LEGACY_RESULT_CANCELLED,
    MOJO_LEGACY_RESULT_FAILED_PRECONDITION, MOJO_LEGACY_RESULT_INVALID_ARGUMENT,
    MOJO_LEGACY_RESULT_NOT_FOUND, MOJO_LEGACY_RESULT_OK,
};
use chromeos_ash_s17::mojo_legacy_trap::{create_trap, ScopedTrapHandle};
use chromeos_ash_s3::mojo_core::public::c::system::trap::{
    MojoTrapEvent, MojoTrapEventFlags, MojoTriggerCondition, TrapFunctions,
    MOJO_LEGACY_TRAP_EVENT_FLAG_WITHIN_API_CALL, MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
};
use chromeos_ash_s7::handle::{Handle, HandleLike, ScopedHandleBase, INVALID_HANDLE_VALUE};
use chromeos_ash_s7::handle_signals_state::HandleSignalsState;

/// `base::SequencedTaskRunner`, as far as this file uses it.
pub trait SequencedTaskRunner: Send + Sync {
    /// `PostTask`. May be called from any thread.
    fn post_task(&self, task: Box<dyn FnOnce() + Send>);

    /// `RunsTasksInCurrentSequence()`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// True if this runner is the current thread's default single-thread task
    /// runner: `SingleThreadTaskRunner::HasCurrentDefault() && runner ==
    /// SingleThreadTaskRunner::GetCurrentDefault()`.
    fn is_current_thread_default_task_runner(&self) -> bool {
        false
    }
}

/// `ReadyCallback`: receives only the result.
pub type ReadyCallback = Rc<dyn Fn(MojoResult)>;

/// `ReadyCallbackWithState`: receives the result and the handle's signals state.
pub type ReadyCallbackWithState = Rc<dyn Fn(MojoResult, &HandleSignalsState)>;

/// `SimpleWatcher::ArmingPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmingPolicy {
    /// The watcher is armed on `Watch()` and again after every callback.
    Automatic,
    /// The watcher is armed only by `Arm()` or `ArmOrNotify()`.
    Manual,
}

/// The ready result and the signals state that `Arm()` returns when the handle
/// already satisfies the watched conditions. These are the C++ out parameters
/// `ready_result` and `ready_state`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadyState {
    pub result: MojoResult,
    pub state: HandleSignalsState,
}

/// Shared with the trap callback. It is `Send` and `Sync`, so the
/// `CONTEXTS` table can hold it. The watcher's callback is not sent anywhere.
struct Context {
    id: usize,
    key: u64,
    watch_id: i32,
    task_runner: Arc<dyn SequencedTaskRunner>,
}

impl Context {
    /// `Context::Notify`.
    fn notify(&self, result: MojoResult, state: HandleSignalsState, flags: MojoTrapEventFlags) {
        if flags & MOJO_LEGACY_TRAP_EVENT_FLAG_WITHIN_API_CALL == 0
            && self.task_runner.runs_tasks_in_current_sequence()
        {
            if let Some(core) = lookup_watcher(self.key) {
                let is_default = core.borrow().is_default_task_runner;
                if is_default {
                    on_handle_ready(&core, self.watch_id, result, state);
                    return;
                }
            }
        }
        let key = self.key;
        let watch_id = self.watch_id;
        self.task_runner.post_task(Box::new(move || {
            if let Some(core) = lookup_watcher(key) {
                on_handle_ready(&core, watch_id, result, state);
            }
        }));
    }
}

/// The state of one watcher. It is shared by `Rc` with the thread-local table.
struct Core {
    key: u64,
    arming_policy: ArmingPolicy,
    task_runner: Arc<dyn SequencedTaskRunner>,
    /// `is_default_task_runner_`.
    is_default_task_runner: bool,
    trap: Arc<dyn TrapFunctions + Send + Sync>,
    trap_handle: ScopedTrapHandle,
    /// `context_`: the context of the current watch, if any.
    context: Option<Arc<Context>>,
    /// `handle_`: the handle under watch.
    handle: Handle,
    watch_id: i32,
    /// `callback_`.
    callback: Option<ReadyCallbackWithState>,
    handler_tag: &'static str,
    /// Changes when the watch is cancelled or the watcher is destroyed. This is
    /// the C++ `WeakPtr` invalidation.
    generation: u64,
}

static CONTEXTS: Mutex<BTreeMap<usize, Arc<Context>>> = Mutex::new(BTreeMap::new());
static NEXT_CONTEXT_ID: AtomicUsize = AtomicUsize::new(1);
static NEXT_WATCHER_KEY: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static WATCHERS: RefCell<BTreeMap<u64, Weak<RefCell<Core>>>> =
        const { RefCell::new(BTreeMap::new()) };
}

fn lock_contexts() -> MutexGuard<'static, BTreeMap<usize, Arc<Context>>> {
    CONTEXTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The watcher with `key` on this thread, if it is still alive.
fn lookup_watcher(key: u64) -> Option<Rc<RefCell<Core>>> {
    WATCHERS.with(|watchers| watchers.borrow().get(&key).and_then(Weak::upgrade))
}

/// `SimpleWatcher::Context::CallNotify`: the trap handler.
fn call_notify(event: &MojoTrapEvent) {
    let context = lock_contexts().get(&event.trigger_context).cloned();
    let Some(context) = context else {
        return;
    };
    let state = HandleSignalsState::new(
        event.signals_state.satisfied_signals,
        event.signals_state.satisfiable_signals,
    );
    context.notify(event.result, state, event.flags);
    // The trigger was removed. Release the reference that it owned.
    if event.result == MOJO_LEGACY_RESULT_CANCELLED {
        lock_contexts().remove(&event.trigger_context);
    }
}

/// `SimpleWatcher::OnHandleReady`.
fn on_handle_ready(
    core: &Rc<RefCell<Core>>,
    watch_id: i32,
    result: MojoResult,
    state: HandleSignalsState,
) {
    let (callback, generation, dropped) = {
        let mut c = core.borrow_mut();
        // This notification may be for a previously watched context. Ignore it.
        if watch_id != c.watch_id {
            return;
        }
        let callback = c.callback.clone();
        let mut dropped = None;
        if result == MOJO_LEGACY_RESULT_CANCELLED {
            // Implicit cancellation because the watched handle was closed.
            c.context = None;
            c.handle.set_value(INVALID_HANDLE_VALUE);
            dropped = c.callback.take();
        }
        (callback, c.generation, dropped)
    };
    // `callback_.Reset()` may run code. No borrow is held here.
    drop(dropped);

    // The callback may destroy the watcher, or cancel the watch.
    let Some(callback) = callback else {
        return;
    };
    callback(result, &state);

    if core.borrow().generation != generation {
        return;
    }
    // Prevent FAILED_PRECONDITION task spam by notifying at most once in
    // automatic mode.
    if result == MOJO_LEGACY_RESULT_FAILED_PRECONDITION {
        return;
    }
    let should_arm = {
        let c = core.borrow();
        c.arming_policy == ArmingPolicy::Automatic && c.context.is_some()
    };
    if should_arm {
        arm_or_notify(core);
    }
}

/// `SimpleWatcher::Arm`. Returns the trap's result and, when the result is
/// FAILED_PRECONDITION, the event that blocked arming.
fn arm_core(core: &Rc<RefCell<Core>>) -> (MojoResult, Option<ReadyState>) {
    let (trap, trap_value) = {
        let c = core.borrow();
        (Arc::clone(&c.trap), c.trap_handle.get().value())
    };
    let (rv, events) = trap.mojo_arm_trap(trap_value, None);
    let ready = if rv == MOJO_LEGACY_RESULT_FAILED_PRECONDITION {
        events.first().map(|event| ReadyState {
            result: event.result,
            state: HandleSignalsState::new(
                event.signals_state.satisfied_signals,
                event.signals_state.satisfiable_signals,
            ),
        })
    } else {
        None
    };
    (rv, ready)
}

/// `SimpleWatcher::ArmOrNotify`.
fn arm_or_notify(core: &Rc<RefCell<Core>>) {
    // Already cancelled, nothing to do.
    if core.borrow().context.is_none() {
        return;
    }
    let (rv, ready) = arm_core(core);
    // If the handle was closed, a CANCELLED notification is already on its way.
    if rv == MOJO_LEGACY_RESULT_OK || rv == MOJO_LEGACY_RESULT_NOT_FOUND {
        return;
    }
    debug_assert_eq!(rv, MOJO_LEGACY_RESULT_FAILED_PRECONDITION);
    let Some(ready) = ready else {
        return;
    };
    let (runner, key, watch_id) = {
        let c = core.borrow();
        (Arc::clone(&c.task_runner), c.key, c.watch_id)
    };
    runner.post_task(Box::new(move || {
        if let Some(core) = lookup_watcher(key) {
            on_handle_ready(&core, watch_id, ready.result, ready.state);
        }
    }));
}

/// Watches one handle and calls back on the watcher's sequence.
pub struct SimpleWatcher {
    key: u64,
    core: Rc<RefCell<Core>>,
}

impl SimpleWatcher {
    /// `SimpleWatcher::SimpleWatcher`. `from_here` is `FROM_HERE.file_name()`,
    /// and it is the handler tag when `handler_tag` is None. The C++ default
    /// runner is `SequencedTaskRunner::GetCurrentDefault()`, which has no
    /// counterpart here, so the runner is passed in.
    pub fn new(
        from_here: &'static str,
        arming_policy: ArmingPolicy,
        task_runner: Arc<dyn SequencedTaskRunner>,
        trap: Arc<dyn TrapFunctions + Send + Sync>,
        handler_tag: Option<&'static str>,
    ) -> Self {
        let mut trap_handle = ScopedHandleBase::default();
        let rv = create_trap(&*trap, call_notify, &mut trap_handle);
        debug_assert_eq!(rv, MOJO_LEGACY_RESULT_OK);
        debug_assert!(task_runner.runs_tasks_in_current_sequence());
        let is_default_task_runner = task_runner.is_current_thread_default_task_runner();
        let key = NEXT_WATCHER_KEY.fetch_add(1, Ordering::Relaxed);
        let core = Rc::new(RefCell::new(Core {
            key,
            arming_policy,
            task_runner,
            is_default_task_runner,
            trap,
            trap_handle,
            context: None,
            handle: Handle::default(),
            watch_id: 0,
            callback: None,
            handler_tag: handler_tag.unwrap_or(from_here),
            generation: 0,
        }));
        WATCHERS.with(|watchers| {
            watchers.borrow_mut().insert(key, Rc::downgrade(&core));
        });
        Self { key, core }
    }

    /// `IsWatching()`.
    pub fn is_watching(&self) -> bool {
        self.core.borrow().context.is_some()
    }

    /// `Watch(handle, signals, condition, callback)`. Returns
    /// INVALID_ARGUMENT, and leaves the watcher idle, if the trap rejects the
    /// handle or the signals.
    pub fn watch(
        &self,
        handle: Handle,
        signals: MojoHandleSignals,
        condition: MojoTriggerCondition,
        callback: ReadyCallbackWithState,
    ) -> MojoResult {
        debug_assert!(!self.is_watching());
        let (trap, trap_value, runner, key, watch_id) = {
            let mut c = self.core.borrow_mut();
            c.callback = Some(callback);
            c.handle = handle;
            c.watch_id = c.watch_id.wrapping_add(1);
            (
                Arc::clone(&c.trap),
                c.trap_handle.get().value(),
                Arc::clone(&c.task_runner),
                c.key,
                c.watch_id,
            )
        };

        // `Context::Create`.
        let context = Arc::new(Context {
            id: NEXT_CONTEXT_ID.fetch_add(1, Ordering::Relaxed),
            key,
            watch_id,
            task_runner: runner,
        });
        let context_id = context.id;
        lock_contexts().insert(context_id, Arc::clone(&context));
        let rv = trap.mojo_add_trigger(
            trap_value,
            handle.value(),
            signals,
            condition,
            context_id,
            None,
        );
        match rv {
            Ok(()) => {
                self.core.borrow_mut().context = Some(context);
            }
            Err(rv) => {
                lock_contexts().remove(&context_id);
                let dropped = {
                    let mut c = self.core.borrow_mut();
                    c.handle.set_value(INVALID_HANDLE_VALUE);
                    c.callback.take()
                };
                drop(dropped);
                debug_assert_eq!(rv, MOJO_LEGACY_RESULT_INVALID_ARGUMENT);
                return rv;
            }
        }

        if self.core.borrow().arming_policy == ArmingPolicy::Automatic {
            arm_or_notify(&self.core);
        }
        MOJO_LEGACY_RESULT_OK
    }

    /// The deprecated `Watch` overload. It watches for `signals` to be
    /// satisfied, and the callback gets only the result.
    pub fn watch_without_state(
        &self,
        handle: Handle,
        signals: MojoHandleSignals,
        callback: ReadyCallback,
    ) -> MojoResult {
        let with_state: ReadyCallbackWithState =
            Rc::new(move |result: MojoResult, _state: &HandleSignalsState| callback(result));
        self.watch(
            handle,
            signals,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            with_state,
        )
    }

    /// `Cancel()`. Once this returns, the callback is not called again for this
    /// watch. It does nothing when the watch is not active.
    pub fn cancel(&self) {
        let (trap, trap_value, context, dropped) = {
            let mut c = self.core.borrow_mut();
            let Some(context) = c.context.take() else {
                return;
            };
            c.handle.set_value(INVALID_HANDLE_VALUE);
            let dropped = c.callback.take();
            (
                Arc::clone(&c.trap),
                c.trap_handle.get().value(),
                context,
                dropped,
            )
        };
        // `callback_.Reset()` may run code. No borrow is held here.
        drop(dropped);

        let rv = trap.mojo_remove_trigger(trap_value, context.id, None);
        // The handle may have been closed at the same time, in which case the
        // watch was already cancelled.
        debug_assert!(rv.is_ok() || rv == Err(MOJO_LEGACY_RESULT_NOT_FOUND));
        self.core.borrow_mut().generation += 1;
    }

    /// `Arm(ready_result, ready_state)`. If the watched handle already meets the
    /// conditions, the watcher is not armed, and the result is
    /// FAILED_PRECONDITION with the ready state. Otherwise the result is OK, or
    /// the error of the trap.
    pub fn arm(&self) -> (MojoResult, Option<ReadyState>) {
        debug_assert!(self.is_watching());
        arm_core(&self.core)
    }

    /// `ArmOrNotify()`. Arms the watcher. If the handle already meets the
    /// conditions, a task is posted that calls the callback.
    pub fn arm_or_notify(&self) {
        arm_or_notify(&self.core);
    }

    /// `handle()`.
    pub fn handle(&self) -> Handle {
        self.core.borrow().handle
    }

    /// `ready_callback()`.
    pub fn ready_callback(&self) -> Option<ReadyCallbackWithState> {
        self.core.borrow().callback.clone()
    }

    /// The tag that the C++ gives to the notifications: `handler_tag`, or the
    /// file name when that is null. The C++ uses it only for tracing.
    pub fn handler_tag(&self) -> &'static str {
        self.core.borrow().handler_tag
    }
}

impl Drop for SimpleWatcher {
    /// `~SimpleWatcher`.
    fn drop(&mut self) {
        if self.is_watching() {
            self.cancel();
        }
        // Invalidates the weak pointers that posted tasks hold.
        self.core.borrow_mut().generation += 1;
        WATCHERS.with(|watchers| {
            watchers.borrow_mut().remove(&self.key);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use chromeos_ash_s1::mojo_types::{MojoHandle, MojoHandleSignalsState};
    use chromeos_ash_s3::mojo_core::public::c::system::trap::{
        MojoAddTriggerOptions, MojoArmTrapOptions, MojoCreateTrapOptions, MojoRemoveTriggerOptions,
        MojoTrapEventHandler,
    };

    use super::*;

    const VALID_HANDLE: MojoHandle = 5;
    const SIGNALS: MojoHandleSignals = 1;

    /// Runs posted tasks only when the test asks, on the test's thread.
    struct FakeRunner {
        thread: std::thread::ThreadId,
        tasks: Mutex<VecDeque<Box<dyn FnOnce() + Send>>>,
    }

    impl FakeRunner {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                thread: std::thread::current().id(),
                tasks: Mutex::new(VecDeque::new()),
            })
        }

        fn run_posted(&self) {
            loop {
                let task = self
                    .tasks
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop_front();
                match task {
                    Some(task) => task(),
                    None => break,
                }
            }
        }

        fn pending(&self) -> usize {
            self.tasks
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len()
        }
    }

    impl SequencedTaskRunner for FakeRunner {
        fn post_task(&self, task: Box<dyn FnOnce() + Send>) {
            self.tasks
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_back(task);
        }

        fn runs_tasks_in_current_sequence(&self) -> bool {
            std::thread::current().id() == self.thread
        }

        fn is_current_thread_default_task_runner(&self) -> bool {
            true
        }
    }

    #[derive(Default)]
    struct FakeTrapState {
        triggers: Vec<usize>,
        removed: Vec<usize>,
        /// If set, `mojo_arm_trap` reports this blocking event: (result, satisfied).
        blocking: Option<(MojoResult, u32)>,
    }

    #[derive(Default)]
    struct FakeTraps {
        state: Mutex<FakeTrapState>,
    }

    impl FakeTraps {
        fn state(&self) -> MutexGuard<'_, FakeTrapState> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn only_trigger(&self) -> usize {
            let state = self.state();
            assert_eq!(state.triggers.len(), 1);
            state.triggers[0]
        }
    }

    impl TrapFunctions for FakeTraps {
        fn mojo_create_trap(
            &self,
            _handler: MojoTrapEventHandler,
            _options: Option<&MojoCreateTrapOptions>,
        ) -> Result<MojoHandle, MojoResult> {
            Ok(7)
        }

        fn mojo_add_trigger(
            &self,
            _trap_handle: MojoHandle,
            handle: MojoHandle,
            _signals: MojoHandleSignals,
            _condition: MojoTriggerCondition,
            context: usize,
            _options: Option<&MojoAddTriggerOptions>,
        ) -> Result<(), MojoResult> {
            if handle != VALID_HANDLE {
                return Err(MOJO_LEGACY_RESULT_INVALID_ARGUMENT);
            }
            self.state().triggers.push(context);
            Ok(())
        }

        fn mojo_remove_trigger(
            &self,
            _trap_handle: MojoHandle,
            context: usize,
            _options: Option<&MojoRemoveTriggerOptions>,
        ) -> Result<(), MojoResult> {
            let mut state = self.state();
            match state.triggers.iter().position(|&c| c == context) {
                Some(index) => {
                    state.triggers.remove(index);
                    state.removed.push(context);
                    Ok(())
                }
                None => Err(MOJO_LEGACY_RESULT_NOT_FOUND),
            }
        }

        fn mojo_arm_trap(
            &self,
            _trap_handle: MojoHandle,
            _options: Option<&MojoArmTrapOptions>,
        ) -> (MojoResult, Vec<MojoTrapEvent>) {
            let state = self.state();
            match state.blocking {
                None => (MOJO_LEGACY_RESULT_OK, Vec::new()),
                Some((result, satisfied)) => {
                    let event = MojoTrapEvent {
                        struct_size: 0,
                        flags: 0,
                        trigger_context: state.triggers.first().copied().unwrap_or(0),
                        result,
                        signals_state: MojoHandleSignalsState {
                            satisfied_signals: satisfied,
                            satisfiable_signals: satisfied,
                        },
                    };
                    (MOJO_LEGACY_RESULT_FAILED_PRECONDITION, vec![event])
                }
            }
        }
    }

    fn event(context: usize, result: MojoResult, flags: MojoTrapEventFlags) -> MojoTrapEvent {
        MojoTrapEvent {
            struct_size: 0,
            flags,
            trigger_context: context,
            result,
            signals_state: MojoHandleSignalsState {
                satisfied_signals: SIGNALS,
                satisfiable_signals: SIGNALS,
            },
        }
    }

    type Seen = Rc<RefCell<Vec<MojoResult>>>;

    fn recording_callback(seen: &Seen) -> ReadyCallbackWithState {
        let seen = Rc::clone(seen);
        Rc::new(move |result: MojoResult, _state: &HandleSignalsState| {
            seen.borrow_mut().push(result)
        })
    }

    fn new_watcher(
        policy: ArmingPolicy,
        runner: &Arc<FakeRunner>,
        traps: &Arc<FakeTraps>,
    ) -> SimpleWatcher {
        SimpleWatcher::new(
            "simple_watcher_test.rs",
            policy,
            Arc::clone(runner) as Arc<dyn SequencedTaskRunner>,
            Arc::clone(traps) as Arc<dyn TrapFunctions + Send + Sync>,
            None,
        )
    }

    #[test]
    fn handler_tag_defaults_to_file_name() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let watcher = new_watcher(ArmingPolicy::Manual, &runner, &traps);
        assert_eq!(watcher.handler_tag(), "simple_watcher_test.rs");
        let tagged = SimpleWatcher::new(
            "ignored.rs",
            ArmingPolicy::Manual,
            Arc::clone(&runner) as Arc<dyn SequencedTaskRunner>,
            Arc::clone(&traps) as Arc<dyn TrapFunctions + Send + Sync>,
            Some("tag"),
        );
        assert_eq!(tagged.handler_tag(), "tag");
    }

    #[test]
    fn watch_with_invalid_handle_fails_and_stays_idle() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let watcher = new_watcher(ArmingPolicy::Automatic, &runner, &traps);
        let seen: Seen = Rc::default();
        let rv = watcher.watch(
            Handle::new(0),
            SIGNALS,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            recording_callback(&seen),
        );
        assert_eq!(rv, MOJO_LEGACY_RESULT_INVALID_ARGUMENT);
        assert!(!watcher.is_watching());
        assert!(watcher.ready_callback().is_none());
        assert!(!watcher.handle().is_valid());
    }

    #[test]
    fn direct_notification_calls_back_and_rearms() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let watcher = new_watcher(ArmingPolicy::Automatic, &runner, &traps);
        let seen: Seen = Rc::default();
        let rv = watcher.watch(
            Handle::new(VALID_HANDLE),
            SIGNALS,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            recording_callback(&seen),
        );
        assert_eq!(rv, MOJO_LEGACY_RESULT_OK);
        assert!(watcher.is_watching());
        assert_eq!(watcher.handle().value(), VALID_HANDLE);

        // Not within an API call and on the same thread: the callback runs now.
        call_notify(&event(traps.only_trigger(), MOJO_LEGACY_RESULT_OK, 0));
        assert_eq!(*seen.borrow(), vec![MOJO_LEGACY_RESULT_OK]);
        assert_eq!(runner.pending(), 0);
    }

    #[test]
    fn notification_within_api_call_is_posted() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let watcher = new_watcher(ArmingPolicy::Manual, &runner, &traps);
        let seen: Seen = Rc::default();
        watcher.watch(
            Handle::new(VALID_HANDLE),
            SIGNALS,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            recording_callback(&seen),
        );
        call_notify(&event(
            traps.only_trigger(),
            MOJO_LEGACY_RESULT_OK,
            MOJO_LEGACY_TRAP_EVENT_FLAG_WITHIN_API_CALL,
        ));
        assert!(seen.borrow().is_empty());
        assert_eq!(runner.pending(), 1);
        runner.run_posted();
        assert_eq!(*seen.borrow(), vec![MOJO_LEGACY_RESULT_OK]);
    }

    #[test]
    fn cancel_removes_trigger_and_stops_callbacks() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let watcher = new_watcher(ArmingPolicy::Manual, &runner, &traps);
        let seen: Seen = Rc::default();
        watcher.watch(
            Handle::new(VALID_HANDLE),
            SIGNALS,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            recording_callback(&seen),
        );
        let context = traps.only_trigger();
        watcher.cancel();
        assert!(!watcher.is_watching());
        assert!(!watcher.handle().is_valid());
        assert_eq!(traps.state().removed, vec![context]);
        assert!(watcher.ready_callback().is_none());

        // The final CANCELLED event from the trap calls nothing.
        call_notify(&event(context, MOJO_LEGACY_RESULT_CANCELLED, 0));
        assert!(seen.borrow().is_empty());
        assert!(lock_contexts().get(&context).is_none());
    }

    #[test]
    fn closing_the_handle_reports_cancelled_and_clears_state() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let watcher = new_watcher(ArmingPolicy::Manual, &runner, &traps);
        let seen: Seen = Rc::default();
        watcher.watch(
            Handle::new(VALID_HANDLE),
            SIGNALS,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            recording_callback(&seen),
        );
        let context = traps.only_trigger();
        call_notify(&event(context, MOJO_LEGACY_RESULT_CANCELLED, 0));
        assert_eq!(*seen.borrow(), vec![MOJO_LEGACY_RESULT_CANCELLED]);
        assert!(!watcher.is_watching());
        assert!(!watcher.handle().is_valid());
        assert!(watcher.ready_callback().is_none());
        assert!(lock_contexts().get(&context).is_none());
    }

    #[test]
    fn arm_reports_blocking_event_and_arm_or_notify_posts_it() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let watcher = new_watcher(ArmingPolicy::Manual, &runner, &traps);
        let seen: Seen = Rc::default();
        watcher.watch(
            Handle::new(VALID_HANDLE),
            SIGNALS,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            recording_callback(&seen),
        );
        traps.state().blocking = Some((MOJO_LEGACY_RESULT_OK, SIGNALS));
        let (rv, ready) = watcher.arm();
        assert_eq!(rv, MOJO_LEGACY_RESULT_FAILED_PRECONDITION);
        assert_eq!(
            ready,
            Some(ReadyState {
                result: MOJO_LEGACY_RESULT_OK,
                state: HandleSignalsState::new(SIGNALS, SIGNALS),
            })
        );

        watcher.arm_or_notify();
        assert_eq!(runner.pending(), 1);
        runner.run_posted();
        assert_eq!(*seen.borrow(), vec![MOJO_LEGACY_RESULT_OK]);
    }

    #[test]
    fn callback_may_destroy_the_watcher() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let slot: Rc<RefCell<Option<SimpleWatcher>>> = Rc::default();
        let watcher = new_watcher(ArmingPolicy::Automatic, &runner, &traps);
        let seen: Seen = Rc::default();
        let callback_slot = Rc::clone(&slot);
        let callback_seen = Rc::clone(&seen);
        let callback: ReadyCallbackWithState =
            Rc::new(move |result: MojoResult, _state: &HandleSignalsState| {
                callback_seen.borrow_mut().push(result);
                // Destroying the watcher from its own callback must be safe.
                callback_slot.borrow_mut().take();
            });
        watcher.watch(
            Handle::new(VALID_HANDLE),
            SIGNALS,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            callback,
        );
        *slot.borrow_mut() = Some(watcher);
        call_notify(&event(traps.only_trigger(), MOJO_LEGACY_RESULT_OK, 0));
        assert_eq!(*seen.borrow(), vec![MOJO_LEGACY_RESULT_OK]);
        assert!(slot.borrow().is_none());
    }

    #[test]
    fn stale_notification_is_ignored() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let watcher = new_watcher(ArmingPolicy::Manual, &runner, &traps);
        let seen: Seen = Rc::default();
        watcher.watch(
            Handle::new(VALID_HANDLE),
            SIGNALS,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            recording_callback(&seen),
        );
        let first = traps.only_trigger();
        watcher.cancel();
        watcher.watch(
            Handle::new(VALID_HANDLE),
            SIGNALS,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            recording_callback(&seen),
        );
        // A notification for the first watch is for an old watch id.
        call_notify(&event(first, MOJO_LEGACY_RESULT_OK, 0));
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn watch_without_state_passes_only_the_result() {
        let runner = FakeRunner::new();
        let traps = Arc::new(FakeTraps::default());
        let watcher = new_watcher(ArmingPolicy::Manual, &runner, &traps);
        let seen: Rc<RefCell<Vec<MojoResult>>> = Rc::default();
        let callback_seen = Rc::clone(&seen);
        let rv = watcher.watch_without_state(
            Handle::new(VALID_HANDLE),
            SIGNALS,
            Rc::new(move |result| callback_seen.borrow_mut().push(result)),
        );
        assert_eq!(rv, MOJO_LEGACY_RESULT_OK);
        call_notify(&event(traps.only_trigger(), MOJO_LEGACY_RESULT_OK, 0));
        assert_eq!(*seen.borrow(), vec![MOJO_LEGACY_RESULT_OK]);
    }
}
