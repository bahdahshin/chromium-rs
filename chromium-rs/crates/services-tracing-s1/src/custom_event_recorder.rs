// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::CustomEventRecorder`: writes the active processes into the trace
//! when a tracing session starts or clears its incremental state.
//!
//! Perfetto is not ported. Its session observers, which the C++ constructor and
//! destructor add the recorder to and remove it from, are the trait
//! [`TrackEventSessionObservers`], which the caller supplies with
//! [`set_track_event_session_observers`]. The C++ trace writer is the trait
//! [`RecurringUpdateSink`].
//!
//! Differences from the C++:
//! - The singleton is a thread-local, and so is the set of session observers.
//!   The recorder is added to the observers when the singleton is created, so
//!   the observers must be set before [`CustomEventRecorder::get_instance`] is
//!   called on the thread.
//! - The recorder is identified to the observers by its address, which is
//!   removed when the recorder is dropped.
//!
//! The Android branch of `EmitRecurringUpdates`, which writes the application
//! state, is left out (other system).

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

/// `base::ProcessId`, which is `pid_t` on Linux.
pub type ProcessId = i32;

/// `CustomEventRecorder::ActiveProcessesCallback`. The C++ null callback is
/// `None`.
pub type ActiveProcessesCallback = Rc<dyn Fn() -> BTreeSet<ProcessId>>;

/// Receives the custom events that the recorder writes. It is the trace writer
/// of the C++ `TRACE_EVENT_INSTANT` calls, which perfetto writes.
pub trait RecurringUpdateSink {
    /// Writes the `ActiveProcesses` event with these process IDs.
    fn emit_active_processes(&mut self, pids: &BTreeSet<ProcessId>);
}

/// The session observers of perfetto's `TrackEvent`:
/// `base::TrackEvent::AddSessionObserver` and `RemoveSessionObserver`.
pub trait TrackEventSessionObservers {
    /// Adds an observer. `id` identifies it until it is removed.
    fn add_session_observer(&self, id: usize, observer: Weak<CustomEventRecorder>);
    /// Removes the observer with this `id`.
    fn remove_session_observer(&self, id: usize);
}

thread_local! {
    static SESSION_OBSERVERS: RefCell<Option<Rc<dyn TrackEventSessionObservers>>> =
        const { RefCell::new(None) };
    static INSTANCE: RefCell<Option<Rc<CustomEventRecorder>>> = const { RefCell::new(None) };
}

/// Sets the session observers that new recorders are added to, on this thread.
/// `None` removes them.
pub fn set_track_event_session_observers(observers: Option<Rc<dyn TrackEventSessionObservers>>) {
    SESSION_OBSERVERS.with(|slot| *slot.borrow_mut() = observers);
}

/// `tracing::CustomEventRecorder`.
pub struct CustomEventRecorder {
    active_processes_callback: RefCell<Option<ActiveProcessesCallback>>,
}

impl CustomEventRecorder {
    /// `CustomEventRecorder::CustomEventRecorder`: adds the recorder to the
    /// session observers of this thread, if there are some.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|weak| {
            let observers = SESSION_OBSERVERS.with(|slot| slot.borrow().clone());
            if let Some(observers) = observers {
                observers.add_session_observer(weak.as_ptr() as usize, weak.clone());
            }
            Self {
                active_processes_callback: RefCell::new(None),
            }
        })
    }

    /// `CustomEventRecorder::GetInstance`: the recorder of this thread. The C++
    /// singleton is a `NoDestructor`; here it is created on first use.
    pub fn get_instance() -> Rc<Self> {
        let existing = INSTANCE.with(|slot| slot.borrow().clone());
        if let Some(existing) = existing {
            return existing;
        }
        let created = Self::new();
        INSTANCE.with(|slot| *slot.borrow_mut() = Some(created.clone()));
        created
    }

    /// `CustomEventRecorder::SetActiveProcessesCallback`. `None` clears it.
    pub fn set_active_processes_callback(&self, callback: Option<ActiveProcessesCallback>) {
        *self.active_processes_callback.borrow_mut() = callback;
    }

    /// `CustomEventRecorder::EmitRecurringUpdates` for the recorder of this
    /// thread. Writes the active processes if a callback is set.
    pub fn emit_recurring_updates(sink: &mut dyn RecurringUpdateSink) {
        Self::get_instance().emit_recurring_updates_for(sink);
    }

    /// The part of `EmitRecurringUpdates` that uses this recorder. The callback
    /// is run after the borrow ends, so it may set the callback again.
    fn emit_recurring_updates_for(&self, sink: &mut dyn RecurringUpdateSink) {
        let callback = self.active_processes_callback.borrow().as_ref().cloned();
        if let Some(callback) = callback {
            let pids = callback();
            sink.emit_active_processes(&pids);
        }
    }

    /// `CustomEventRecorder::OnStart`: the session has started. The C++ code
    /// calls the singleton, which is this recorder in the trace.
    pub fn on_start(&self, sink: &mut dyn RecurringUpdateSink) {
        self.emit_recurring_updates_for(sink);
    }

    /// `CustomEventRecorder::WillClearIncrementalState`: the incremental state
    /// of the session is about to be cleared.
    pub fn will_clear_incremental_state(&self, sink: &mut dyn RecurringUpdateSink) {
        self.emit_recurring_updates_for(sink);
    }
}

impl Drop for CustomEventRecorder {
    /// `CustomEventRecorder::~CustomEventRecorder`: removes the recorder from the
    /// session observers of this thread.
    fn drop(&mut self) {
        let id = self as *const Self as usize;
        // The thread-local may already be gone when the thread's singleton is
        // dropped at exit, so it is not used then.
        let observers = SESSION_OBSERVERS
            .try_with(|slot| slot.borrow().clone())
            .ok()
            .flatten();
        if let Some(observers) = observers {
            observers.remove_session_observer(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct RecordingSink {
        emitted: Vec<BTreeSet<ProcessId>>,
    }

    impl RecurringUpdateSink for RecordingSink {
        fn emit_active_processes(&mut self, pids: &BTreeSet<ProcessId>) {
            self.emitted.push(pids.clone());
        }
    }

    /// Records the add and remove calls of the observers.
    #[derive(Default)]
    struct RecordingObservers {
        added: RefCell<Vec<usize>>,
        removed: RefCell<Vec<usize>>,
    }

    impl TrackEventSessionObservers for RecordingObservers {
        fn add_session_observer(&self, id: usize, _observer: Weak<CustomEventRecorder>) {
            self.added.borrow_mut().push(id);
        }
        fn remove_session_observer(&self, id: usize) {
            self.removed.borrow_mut().push(id);
        }
    }

    #[test]
    fn nothing_is_written_without_a_callback() {
        let recorder = CustomEventRecorder::new();
        let mut sink = RecordingSink::default();
        recorder.on_start(&mut sink);
        assert!(sink.emitted.is_empty());
    }

    #[test]
    fn callback_is_run_on_start_and_on_clear() {
        let calls = Rc::new(RefCell::new(0));
        let recorder = CustomEventRecorder::new();
        let counter = calls.clone();
        recorder.set_active_processes_callback(Some(Rc::new(move || {
            *counter.borrow_mut() += 1;
            BTreeSet::from([1, 7])
        })));

        let mut sink = RecordingSink::default();
        recorder.on_start(&mut sink);
        recorder.will_clear_incremental_state(&mut sink);
        assert_eq!(*calls.borrow(), 2);
        assert_eq!(
            sink.emitted,
            vec![BTreeSet::from([1, 7]), BTreeSet::from([1, 7])]
        );
    }

    #[test]
    fn callback_can_be_cleared() {
        let recorder = CustomEventRecorder::new();
        recorder.set_active_processes_callback(Some(Rc::new(|| BTreeSet::from([3]))));
        recorder.set_active_processes_callback(None);
        let mut sink = RecordingSink::default();
        recorder.on_start(&mut sink);
        assert!(sink.emitted.is_empty());
    }

    #[test]
    fn new_recorder_is_added_to_the_observers_and_removed_on_drop() {
        let observers = Rc::new(RecordingObservers::default());
        set_track_event_session_observers(Some(observers.clone()));
        let recorder = CustomEventRecorder::new();
        let id = Rc::as_ptr(&recorder) as usize;
        assert_eq!(*observers.added.borrow(), vec![id]);
        drop(recorder);
        assert_eq!(*observers.removed.borrow(), vec![id]);
        set_track_event_session_observers(None);
    }

    #[test]
    fn get_instance_is_the_same_recorder() {
        assert!(Rc::ptr_eq(
            &CustomEventRecorder::get_instance(),
            &CustomEventRecorder::get_instance()
        ));
    }

    #[test]
    fn emit_recurring_updates_uses_the_instance() {
        let instance = CustomEventRecorder::get_instance();
        instance.set_active_processes_callback(Some(Rc::new(|| BTreeSet::from([5, 2]))));
        let mut sink = RecordingSink::default();
        CustomEventRecorder::emit_recurring_updates(&mut sink);
        instance.set_active_processes_callback(None);
        assert_eq!(sink.emitted, vec![BTreeSet::from([2, 5])]);
    }
}
