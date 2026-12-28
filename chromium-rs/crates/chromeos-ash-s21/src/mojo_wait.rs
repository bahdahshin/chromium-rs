// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/wait.{h,cc}`:
//! `mojo_legacy::Wait` and `mojo_legacy::WaitMany`.
//!
//! A trap is created for each wait, and one trigger per handle. The trap
//! handler of C++ is a plain function that receives the context as an integer.
//! Here the context is an id, and the contexts are kept in a registry until the
//! trap cancels them. The C++ `base::WaitableEvent` is a mutex and a condition
//! variable, because a trap may notify from another thread.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use chromeos_ash_s1::mojo_types::{
    MojoHandleSignals, MojoHandleSignalsState, MojoResult, MOJO_LEGACY_RESULT_CANCELLED,
    MOJO_LEGACY_RESULT_FAILED_PRECONDITION, MOJO_LEGACY_RESULT_INVALID_ARGUMENT,
    MOJO_LEGACY_RESULT_OK, MOJO_LEGACY_RESULT_UNKNOWN,
};
use chromeos_ash_s17::mojo_legacy_trap::{create_trap, ScopedTrapHandle};
use chromeos_ash_s3::mojo_core::public::c::system::trap::{
    MojoTrapEvent, MojoTriggerCondition, TrapFunctions,
    MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
};
use chromeos_ash_s6::mojo_legacy_functions::MojoLegacySystem;
use chromeos_ash_s7::handle::{Handle, HandleLike};

/// `base::WaitableEvent` for one wait. It is signaled by the first trigger
/// that notifies, and it can be waited on by several contexts at once.
#[derive(Default)]
struct WaitSignal {
    signaled: Mutex<bool>,
    condition: Condvar,
}

impl WaitSignal {
    /// `Signal()`.
    fn signal(&self) {
        let mut signaled = lock(&self.signaled);
        *signaled = true;
        self.condition.notify_all();
    }

    /// `Wait()`: blocks until some context has signaled.
    fn wait(&self) {
        let mut signaled = lock(&self.signaled);
        while !*signaled {
            signaled = match self.condition.wait(signaled) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }
}

/// `TriggerContext`: the result of one trigger. The first notification sets
/// the result, and later ones are ignored.
struct TriggerContext {
    signal: Arc<WaitSignal>,
    /// `wait_result_` and `wait_state_`. `None` is `MOJO_LEGACY_RESULT_UNKNOWN`.
    outcome: Mutex<Option<(MojoResult, MojoHandleSignalsState)>>,
}

impl TriggerContext {
    fn new(signal: Arc<WaitSignal>) -> Self {
        Self {
            signal,
            outcome: Mutex::new(None),
        }
    }

    /// `Notify`: keeps the first result and signals the event.
    fn notify(&self, result: MojoResult, state: MojoHandleSignalsState) {
        {
            let mut outcome = lock(&self.outcome);
            if outcome.is_none() {
                *outcome = Some((result, state));
            }
        }
        self.signal.signal();
    }

    /// `wait_result()`, or `MOJO_LEGACY_RESULT_UNKNOWN` if not notified.
    fn wait_result(&self) -> MojoResult {
        lock(&self.outcome)
            .map(|(result, _)| result)
            .unwrap_or(MOJO_LEGACY_RESULT_UNKNOWN)
    }

    /// `wait_state()`. The initial state is all zeros.
    fn wait_state(&self) -> MojoHandleSignalsState {
        lock(&self.outcome)
            .map(|(_, state)| state)
            .unwrap_or_default()
    }

    /// `event().IsSignaled()`-like check used to pick the first of several.
    fn is_notified(&self) -> bool {
        lock(&self.outcome).is_some()
    }
}

/// The contexts that the traps know by id. A context is removed when its
/// trigger is cancelled, which balances the `AddRef` of C++.
static REGISTRY: Mutex<BTreeMap<usize, Arc<TriggerContext>>> = Mutex::new(BTreeMap::new());
static NEXT_CONTEXT_ID: AtomicUsize = AtomicUsize::new(1);

/// Locks a mutex, and gives the data if it was poisoned by a panic elsewhere.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// `TriggerContext::OnNotification`: the trap handler.
fn on_notification(event: &MojoTrapEvent) {
    let context = lock(&REGISTRY).get(&event.trigger_context).cloned();
    if let Some(context) = context {
        context.notify(event.result, event.signals_state);
    }
    if event.result == MOJO_LEGACY_RESULT_CANCELLED {
        // Balanced in Wait() or WaitMany().
        lock(&REGISTRY).remove(&event.trigger_context);
    }
}

/// Creates a new context for a wait, and registers it. Returns its id.
fn register(context: TriggerContext) -> (usize, Arc<TriggerContext>) {
    let id = NEXT_CONTEXT_ID.fetch_add(1, Ordering::Relaxed);
    let context = Arc::new(context);
    lock(&REGISTRY).insert(id, context.clone());
    (id, context)
}

/// Removes a context that was not added to a trap.
fn unregister(id: usize) {
    lock(&REGISTRY).remove(&id);
}

/// `Wait`: blocks until one of the signals of `handle` is satisfied, or
/// becomes unsatisfiable, depending on `condition`. The signal state of the
/// handle is written to `signals_state` if it is given.
pub fn wait(
    trap_system: &dyn TrapFunctions,
    handle: Handle,
    signals: MojoHandleSignals,
    condition: MojoTriggerCondition,
    signals_state: Option<&mut MojoHandleSignalsState>,
) -> MojoResult {
    let mut trap = ScopedTrapHandle::default();
    let rv = create_trap(trap_system, on_notification, &mut trap);
    debug_assert_eq!(rv, MOJO_LEGACY_RESULT_OK);

    let signal = Arc::new(WaitSignal::default());
    let (context_id, context) = register(TriggerContext::new(signal));
    // Balanced in on_notification if mojo_add_trigger succeeds. Otherwise the
    // registration is removed right below.
    match trap_system.mojo_add_trigger(
        trap.get().value(),
        handle.value(),
        signals,
        condition,
        context_id,
        None,
    ) {
        Ok(()) => {}
        Err(rv) => {
            unregister(context_id);
            if rv == MOJO_LEGACY_RESULT_INVALID_ARGUMENT {
                return rv;
            }
            debug_assert_eq!(rv, MOJO_LEGACY_RESULT_OK);
        }
    }

    let (rv, blocking_events) = trap_system.mojo_arm_trap(trap.get().value(), None);
    if rv == MOJO_LEGACY_RESULT_FAILED_PRECONDITION {
        let blocking_event = blocking_events.first();
        debug_assert_eq!(blocking_events.len(), 1);
        let Some(blocking_event) = blocking_event else {
            return MOJO_LEGACY_RESULT_UNKNOWN;
        };
        if let Some(state) = signals_state {
            *state = blocking_event.signals_state;
        }
        return blocking_event.result;
    }

    // Wait for the first notification only.
    context.signal.wait();
    let ready_result = context.wait_result();
    debug_assert_ne!(ready_result, MOJO_LEGACY_RESULT_UNKNOWN);
    if let Some(state) = signals_state {
        *state = context.wait_state();
    }
    ready_result
}

/// `WaitMany`: waits on `handles[i]` with `signals[i]` until one of them
/// satisfies a signal, or it becomes known that none will. The index of the
/// handle is written to `result_index`, and the signal states to
/// `signals_states`.
///
/// `handles` and `signals` are the arrays of C++; a missing array is `None`,
/// which gives `MOJO_LEGACY_RESULT_INVALID_ARGUMENT`. The C++ reads
/// `num_handles` entries of each array. Here the count is the length of
/// `handles`, and a shorter `signals` or `signals_states` is
/// `MOJO_LEGACY_RESULT_INVALID_ARGUMENT`, where the C++ reads past the end. An
/// empty `handles` is also `MOJO_LEGACY_RESULT_INVALID_ARGUMENT`: the C++ has
/// no event to wait on then.
pub fn wait_many(
    trap_system: &dyn TrapFunctions,
    legacy: &dyn MojoLegacySystem,
    handles: Option<&[Handle]>,
    signals: Option<&[MojoHandleSignals]>,
    result_index: Option<&mut usize>,
    signals_states: Option<&mut [MojoHandleSignalsState]>,
) -> MojoResult {
    let (Some(handles), Some(signals)) = (handles, signals) else {
        return MOJO_LEGACY_RESULT_INVALID_ARGUMENT;
    };
    let num_handles = handles.len();
    // The C++ DCHECKs that there is at least one event to wait on, and then
    // waits on an empty list. Here an empty list is refused at once.
    if num_handles == 0 {
        return MOJO_LEGACY_RESULT_INVALID_ARGUMENT;
    }
    if signals.len() < num_handles {
        return MOJO_LEGACY_RESULT_INVALID_ARGUMENT;
    }
    if let Some(states) = &signals_states {
        if states.len() < num_handles {
            return MOJO_LEGACY_RESULT_INVALID_ARGUMENT;
        }
    }

    let mut trap = ScopedTrapHandle::default();
    let rv = create_trap(trap_system, on_notification, &mut trap);
    debug_assert_eq!(rv, MOJO_LEGACY_RESULT_OK);

    let signal = Arc::new(WaitSignal::default());
    let mut contexts: Vec<Arc<TriggerContext>> = Vec::with_capacity(num_handles);
    let mut ids: Vec<usize> = Vec::with_capacity(num_handles);
    for (i, handle) in handles.iter().enumerate() {
        let (id, context) = register(TriggerContext::new(signal.clone()));
        let added = trap_system.mojo_add_trigger(
            trap.get().value(),
            handle.value(),
            signals[i],
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            id,
            None,
        );
        ids.push(id);
        contexts.push(context);
        if let Err(rv) = added {
            if rv == MOJO_LEGACY_RESULT_INVALID_ARGUMENT {
                if let Some(result_index) = result_index {
                    *result_index = i;
                }
                // Balanced above.
                unregister(id);
                return MOJO_LEGACY_RESULT_INVALID_ARGUMENT;
            }
            debug_assert_eq!(rv, MOJO_LEGACY_RESULT_OK);
        }
    }

    let (rv, blocking_events) = trap_system.mojo_arm_trap(trap.get().value(), None);
    let mut index = num_handles;
    let mut ready_result = MOJO_LEGACY_RESULT_UNKNOWN;
    let mut ready_state = MojoHandleSignalsState::default();
    if rv == MOJO_LEGACY_RESULT_FAILED_PRECONDITION {
        debug_assert_eq!(blocking_events.len(), 1);
        if let Some(blocking_event) = blocking_events.first() {
            // Most commonly we only watch a small number of handles. Just scan for
            // the right index.
            if let Some(i) = ids
                .iter()
                .position(|id| *id == blocking_event.trigger_context)
            {
                index = i;
                ready_result = blocking_event.result;
                ready_state = blocking_event.signals_state;
            }
        }
    } else {
        debug_assert_eq!(rv, MOJO_LEGACY_RESULT_OK);
        // Wait for one of the contexts to signal. The lowest index that is
        // signaled wins, as `base::WaitableEvent::WaitMany` does.
        signal.wait();
        if let Some(i) = contexts.iter().position(|context| context.is_notified()) {
            index = i;
        }
        if let Some(context) = contexts.get(index) {
            ready_result = context.wait_result();
            ready_state = context.wait_state();
        }
    }
    debug_assert_ne!(ready_result, MOJO_LEGACY_RESULT_UNKNOWN);
    debug_assert!(index < num_handles);

    if let Some(result_index) = result_index {
        *result_index = index;
    }
    if let Some(states) = signals_states {
        for (i, (handle, state)) in handles.iter().zip(states.iter_mut()).enumerate() {
            if i == index {
                *state = ready_state;
            } else {
                // QuerySignalsState of the handle.
                let mut queried = MojoHandleSignalsState::default();
                let result =
                    legacy.mojo_query_handle_signals_state(handle.value(), Some(&mut queried));
                debug_assert_eq!(result, MOJO_LEGACY_RESULT_OK);
                *state = queried;
            }
        }
    }
    ready_result
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s1::mojo_types::{
        MojoHandle, MojoHandleSignalsState as State, MojoInitializeOptions, MojoShutdownOptions,
        MojoTimeTicks,
    };
    use chromeos_ash_s3::mojo_core::public::c::system::trap::{
        MojoAddTriggerOptions, MojoArmTrapOptions, MojoCreateTrapOptions, MojoRemoveTriggerOptions,
        MojoTrapEventHandler,
    };
    use std::sync::Arc;

    const SIGNAL: MojoHandleSignals = 0x1;

    fn lock_std<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        match mutex.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// A trap system. It records the triggers. An armed trap reports a blocking
    /// event for the trigger of `blocking_handle`, if it is set.
    #[derive(Default)]
    struct FakeTrap {
        handler: Mutex<Option<MojoTrapEventHandler>>,
        /// (handle, signals, condition, context) of each trigger.
        triggers: Mutex<Vec<(MojoHandle, MojoHandleSignals, MojoTriggerCondition, usize)>>,
        /// The handle whose trigger is reported as a blocking event.
        blocking_handle: Option<MojoHandle>,
        /// If set, the trigger of this handle is refused as invalid.
        invalid_handle: Option<MojoHandle>,
    }

    impl TrapFunctions for FakeTrap {
        fn mojo_create_trap(
            &self,
            handler: MojoTrapEventHandler,
            _options: Option<&MojoCreateTrapOptions>,
        ) -> Result<MojoHandle, MojoResult> {
            *lock_std(&self.handler) = Some(handler);
            Ok(77)
        }

        fn mojo_add_trigger(
            &self,
            _trap_handle: MojoHandle,
            handle: MojoHandle,
            signals: MojoHandleSignals,
            condition: MojoTriggerCondition,
            context: usize,
            _options: Option<&MojoAddTriggerOptions>,
        ) -> Result<(), MojoResult> {
            if Some(handle) == self.invalid_handle {
                return Err(MOJO_LEGACY_RESULT_INVALID_ARGUMENT);
            }
            lock_std(&self.triggers).push((handle, signals, condition, context));
            Ok(())
        }

        fn mojo_remove_trigger(
            &self,
            _trap_handle: MojoHandle,
            _context: usize,
            _options: Option<&MojoRemoveTriggerOptions>,
        ) -> Result<(), MojoResult> {
            Ok(())
        }

        fn mojo_arm_trap(
            &self,
            _trap_handle: MojoHandle,
            _options: Option<&MojoArmTrapOptions>,
        ) -> (MojoResult, Vec<MojoTrapEvent>) {
            let Some(blocking) = self.blocking_handle else {
                return (MOJO_LEGACY_RESULT_OK, Vec::new());
            };
            let context = lock_std(&self.triggers)
                .iter()
                .find(|trigger| trigger.0 == blocking)
                .map(|trigger| trigger.3);
            match context {
                Some(context) => (
                    MOJO_LEGACY_RESULT_FAILED_PRECONDITION,
                    vec![MojoTrapEvent {
                        struct_size: 0,
                        flags: 0,
                        trigger_context: context,
                        result: MOJO_LEGACY_RESULT_OK,
                        signals_state: State {
                            satisfied_signals: 0x8,
                            satisfiable_signals: 0x8,
                        },
                    }],
                ),
                None => (MOJO_LEGACY_RESULT_OK, Vec::new()),
            }
        }
    }

    /// A legacy system whose handles all report `satisfied`.
    struct FakeLegacy {
        satisfied: MojoHandleSignals,
    }

    impl MojoLegacySystem for FakeLegacy {
        fn mojo_initialize(&mut self, _options: Option<&MojoInitializeOptions>) -> MojoResult {
            MOJO_LEGACY_RESULT_OK
        }

        fn mojo_shutdown(&mut self, _options: Option<&MojoShutdownOptions>) -> MojoResult {
            MOJO_LEGACY_RESULT_OK
        }

        fn mojo_get_time_ticks_now(&self) -> MojoTimeTicks {
            0
        }

        fn mojo_close(&mut self, _handle: MojoHandle) -> MojoResult {
            MOJO_LEGACY_RESULT_OK
        }

        fn mojo_query_handle_signals_state(
            &self,
            _handle: MojoHandle,
            signals_state: Option<&mut State>,
        ) -> MojoResult {
            if let Some(state) = signals_state {
                state.satisfied_signals = self.satisfied;
                state.satisfiable_signals = self.satisfied | 0x100;
            }
            MOJO_LEGACY_RESULT_OK
        }
    }

    #[test]
    fn wait_returns_blocking_event_result_and_state() {
        let trap = FakeTrap {
            blocking_handle: Some(5),
            ..FakeTrap::default()
        };
        let mut state = State::default();
        let result = wait(
            &trap,
            Handle::new(5),
            SIGNAL,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            Some(&mut state),
        );
        assert_eq!(result, MOJO_LEGACY_RESULT_OK);
        assert_eq!(state.satisfied_signals, 0x8);
        assert_eq!(lock_std(&trap.triggers).len(), 1);
    }

    #[test]
    fn wait_is_woken_by_the_trap_handler_on_another_thread() {
        let trap = Arc::new(FakeTrap::default());
        let trap_for_thread = trap.clone();
        let notifier = std::thread::spawn(move || {
            // Wait until the trigger was added, then notify with its context.
            loop {
                let context = lock_std(&trap_for_thread.triggers).first().map(|t| t.3);
                if let Some(context) = context {
                    let handler = *lock_std(&trap_for_thread.handler);
                    if let Some(handler) = handler {
                        handler(&MojoTrapEvent {
                            struct_size: 0,
                            flags: 0,
                            trigger_context: context,
                            result: MOJO_LEGACY_RESULT_OK,
                            signals_state: State {
                                satisfied_signals: 0x2,
                                satisfiable_signals: 0x2,
                            },
                        });
                    }
                    return;
                }
                std::thread::yield_now();
            }
        });
        let mut state = State::default();
        let result = wait(
            trap.as_ref(),
            Handle::new(9),
            SIGNAL,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            Some(&mut state),
        );
        assert!(notifier.join().is_ok());
        assert_eq!(result, MOJO_LEGACY_RESULT_OK);
        assert_eq!(state.satisfied_signals, 0x2);
    }

    #[test]
    fn wait_with_invalid_handle_returns_invalid_argument() {
        let trap = FakeTrap {
            invalid_handle: Some(3),
            ..FakeTrap::default()
        };
        let result = wait(
            &trap,
            Handle::new(3),
            SIGNAL,
            MOJO_LEGACY_TRIGGER_CONDITION_SIGNALS_SATISFIED,
            None,
        );
        assert_eq!(result, MOJO_LEGACY_RESULT_INVALID_ARGUMENT);
    }

    #[test]
    fn wait_many_reports_blocking_index_and_queries_the_others() {
        let trap = FakeTrap {
            blocking_handle: Some(11),
            ..FakeTrap::default()
        };
        let legacy = FakeLegacy { satisfied: 0x1 };
        let handles = [Handle::new(10), Handle::new(11), Handle::new(12)];
        let signals = [SIGNAL, SIGNAL, SIGNAL];
        let mut index = 99usize;
        let mut states = [State::default(); 3];
        let result = wait_many(
            &trap,
            &legacy,
            Some(&handles),
            Some(&signals),
            Some(&mut index),
            Some(&mut states),
        );
        assert_eq!(result, MOJO_LEGACY_RESULT_OK);
        assert_eq!(index, 1);
        // The blocking handle has the state of its event.
        assert_eq!(states[1].satisfied_signals, 0x8);
        // The other handles are queried.
        assert_eq!(states[0].satisfied_signals, 0x1);
        assert_eq!(states[2].satisfiable_signals, 0x101);
        assert_eq!(lock_std(&trap.triggers).len(), 3);
    }

    #[test]
    fn wait_many_with_invalid_handle_reports_its_index() {
        let trap = FakeTrap {
            invalid_handle: Some(12),
            ..FakeTrap::default()
        };
        let legacy = FakeLegacy { satisfied: 0 };
        let handles = [Handle::new(10), Handle::new(11), Handle::new(12)];
        let signals = [SIGNAL, SIGNAL, SIGNAL];
        let mut index = 99usize;
        let result = wait_many(
            &trap,
            &legacy,
            Some(&handles),
            Some(&signals),
            Some(&mut index),
            None,
        );
        assert_eq!(result, MOJO_LEGACY_RESULT_INVALID_ARGUMENT);
        assert_eq!(index, 2);
    }

    #[test]
    fn wait_many_with_no_handles_is_invalid_and_does_not_wait() {
        let trap = FakeTrap::default();
        let legacy = FakeLegacy { satisfied: 0 };
        let mut index = 99usize;
        assert_eq!(
            wait_many(&trap, &legacy, Some(&[]), Some(&[]), Some(&mut index), None),
            MOJO_LEGACY_RESULT_INVALID_ARGUMENT
        );
        assert_eq!(index, 99);
        assert!(lock_std(&trap.triggers).is_empty());
    }

    #[test]
    fn wait_many_with_missing_or_short_arrays_is_invalid() {
        let trap = FakeTrap::default();
        let legacy = FakeLegacy { satisfied: 0 };
        let handles = [Handle::new(10), Handle::new(11)];
        assert_eq!(
            wait_many(&trap, &legacy, None, Some(&[SIGNAL]), None, None),
            MOJO_LEGACY_RESULT_INVALID_ARGUMENT
        );
        assert_eq!(
            wait_many(&trap, &legacy, Some(&handles), None, None, None),
            MOJO_LEGACY_RESULT_INVALID_ARGUMENT
        );
        assert_eq!(
            wait_many(&trap, &legacy, Some(&handles), Some(&[SIGNAL]), None, None),
            MOJO_LEGACY_RESULT_INVALID_ARGUMENT
        );
    }
}
