// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_promise_adapter.h` and `.cc`.
//!
//! Promises are kept by an integer id, which is what IPC and JNI can pass
//! through. The ids are unique for each thread. The promises are not `Send`,
//! so an adapter stays on the thread where it was made.

use crate::cdm_promise::{CdmPromise, Exception, ResolveParameter, SystemCode};
use crate::trace::{trace_begin, trace_end, TraceTrack};
use std::cell::Cell;
use std::collections::BTreeMap;

/// `CdmPromiseAdapter::kInvalidPromiseId`.
pub const INVALID_PROMISE_ID: u32 = 0;

/// Trace category of the promise events.
const TRACE_CATEGORY: &str = "media";

/// The name of the promise tracks.
const TRACK_NAME: &str = "CdmPromise";

thread_local! {
    /// The next promise id. The C++ counter is shared by all adapters of the
    /// process; here it is shared by the adapters of a thread.
    static NEXT_PROMISE_ID: Cell<u32> = const { Cell::new(INVALID_PROMISE_ID + 1) };
}

/// Why the promises are cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearReason {
    Destruction,
    ConnectionError,
}

/// The system code that the promises are rejected with.
fn to_system_code(reason: ClearReason) -> SystemCode {
    match reason {
        ClearReason::Destruction => SystemCode::Aborted,
        ClearReason::ConnectionError => SystemCode::ConnectionError,
    }
}

/// Returns the next id, which skips the invalid id when the counter wraps.
fn next_promise_id() -> u32 {
    NEXT_PROMISE_ID.with(|next| {
        let id = next.get();
        let mut after = id.wrapping_add(1);
        if after == INVALID_PROMISE_ID {
            after = after.wrapping_add(1);
        }
        next.set(after);
        id
    })
}

/// `CdmPromiseAdapter`: converts promises to integer ids and back.
#[derive(Default)]
pub struct CdmPromiseAdapter {
    /// The promises by id. The C++ map is a flat hash map, whose order is not
    /// defined. Here the order is by id.
    promises: BTreeMap<u32, Box<dyn CdmPromise>>,
}

impl CdmPromiseAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    /// `SavePromise`: takes ownership of the promise, and returns its id. The
    /// `operation` is the name of the operation, for the trace.
    pub fn save_promise(&mut self, promise: Box<dyn CdmPromise>, operation: &str) -> u32 {
        let promise_id = next_promise_id();
        debug_assert_ne!(INVALID_PROMISE_ID, promise_id);
        self.promises.insert(promise_id, promise);
        trace_begin(
            TRACE_CATEGORY,
            TRACK_NAME,
            TraceTrack::Named(TRACK_NAME, u64::from(promise_id)),
            &[("operation", operation)],
        );
        promise_id
    }

    /// `ResolvePromise`: takes the promise for `promise_id`, checks that its
    /// type is `T`, and resolves it with `value`. A promise that is not found,
    /// or has another type, is not resolved. A promise of another type is
    /// destroyed, which rejects it.
    pub fn resolve_promise<T: ResolveParameter>(&mut self, promise_id: u32, value: T) {
        let Some(mut promise) = self.take_promise(promise_id) else {
            // The C++ code logs this error.
            return;
        };
        trace_end(
            TRACE_CATEGORY,
            TraceTrack::Named(TRACK_NAME, u64::from(promise_id)),
            &[("status", "resolved")],
        );
        // Check the type before the conversion, as in the C++ code.
        if promise.get_resolve_parameter_type() != T::TYPE {
            // The C++ code logs the mismatch. The promise is dropped here.
            return;
        }
        let resolved = promise.resolve_value(value.into_resolve_value());
        debug_assert!(resolved, "the type of the promise was checked");
    }

    /// `RejectPromise`: takes the promise for `promise_id` and rejects it.
    pub fn reject_promise(
        &mut self,
        promise_id: u32,
        exception_code: Exception,
        system_code: u32,
        error_message: &str,
    ) {
        let Some(mut promise) = self.take_promise(promise_id) else {
            // The C++ code logs this error.
            return;
        };
        let system_code_text = system_code.to_string();
        trace_end(
            TRACE_CATEGORY,
            TraceTrack::Named(TRACK_NAME, u64::from(promise_id)),
            &[("status", "rejected"), ("system_code", &system_code_text)],
        );
        promise.reject(exception_code, system_code, error_message);
    }

    /// `Clear`: rejects all the promises with `INVALID_STATE_ERROR`, and the
    /// system code of the reason. The promises are taken out of the adapter
    /// before they are rejected, and the loop repeats until no promise is left,
    /// as in the C++ code.
    pub fn clear(&mut self, reason: ClearReason) {
        while !self.promises.is_empty() {
            let promises = std::mem::take(&mut self.promises);
            for (promise_id, mut promise) in promises {
                trace_end(
                    TRACE_CATEGORY,
                    TraceTrack::Named(TRACK_NAME, u64::from(promise_id)),
                    &[("status", "cleared")],
                );
                promise.reject(
                    Exception::InvalidStateError,
                    to_system_code(reason) as u32,
                    "Operation aborted.",
                );
            }
        }
    }

    /// `TakePromise`: takes the promise for `promise_id` out of the adapter.
    fn take_promise(&mut self, promise_id: u32) -> Option<Box<dyn CdmPromise>> {
        self.promises.remove(&promise_id)
    }
}

impl Drop for CdmPromiseAdapter {
    /// `~CdmPromiseAdapter`: rejects the promises that are left. The C++
    /// warning about them is not logged here.
    fn drop(&mut self) {
        self.clear(ClearReason::Destruction);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdm_key_information::KeyStatus;
    use crate::cdm_promise::test_util::{Log, RecordingState, StringPromise, VoidPromise};
    use crate::cdm_promise::REJECT_ON_DESTRUCTION_MESSAGE;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn new_log() -> Log {
        Rc::new(RefCell::new(Vec::new()))
    }

    #[test]
    fn ids_start_at_one_and_skip_the_invalid_id() {
        assert_eq!(INVALID_PROMISE_ID, 0);
        let log = new_log();
        let mut adapter = CdmPromiseAdapter::new();
        let first = adapter.save_promise(
            Box::new(VoidPromise(RecordingState::new("a", log.clone()))),
            "",
        );
        let second = adapter.save_promise(
            Box::new(VoidPromise(RecordingState::new("b", log.clone()))),
            "",
        );
        assert_eq!(first, 1);
        assert_eq!(second, 2);
        adapter.clear(ClearReason::Destruction);
    }

    #[test]
    fn resolve_with_the_right_type_resolves_the_promise() {
        let log = new_log();
        let mut adapter = CdmPromiseAdapter::new();
        let id = adapter.save_promise(
            Box::new(StringPromise(RecordingState::new("s", log.clone()))),
            "load",
        );
        adapter.resolve_promise(id, "session-1".to_string());
        assert_eq!(*log.borrow(), vec!["s resolve session-1".to_string()]);
        // The promise has been taken, so a second resolve finds nothing.
        adapter.resolve_promise(id, "again".to_string());
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn resolve_with_the_wrong_type_drops_the_promise_and_rejects_it() {
        let log = new_log();
        let mut adapter = CdmPromiseAdapter::new();
        let id = adapter.save_promise(
            Box::new(StringPromise(RecordingState::new("s", log.clone()))),
            "",
        );
        adapter.resolve_promise(id, KeyStatus::Usable);
        assert_eq!(
            *log.borrow(),
            vec![format!(
                "s reject InvalidStateError {} {}",
                SystemCode::Aborted as u32,
                REJECT_ON_DESTRUCTION_MESSAGE
            )]
        );
    }

    #[test]
    fn resolve_unknown_id_does_nothing() {
        let log = new_log();
        let mut adapter = CdmPromiseAdapter::new();
        adapter.resolve_promise(99, ());
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn reject_passes_the_arguments_on() {
        let log = new_log();
        let mut adapter = CdmPromiseAdapter::new();
        let id = adapter.save_promise(
            Box::new(VoidPromise(RecordingState::new("v", log.clone()))),
            "",
        );
        adapter.reject_promise(id, Exception::NotSupportedError, 42, "nope");
        assert_eq!(
            *log.borrow(),
            vec!["v reject NotSupportedError 42 nope".to_string()]
        );
        adapter.reject_promise(id, Exception::TypeError, 0, "again");
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn clear_rejects_every_promise_with_the_reason_code() {
        let log = new_log();
        let mut adapter = CdmPromiseAdapter::new();
        adapter.save_promise(
            Box::new(VoidPromise(RecordingState::new("a", log.clone()))),
            "",
        );
        adapter.save_promise(
            Box::new(StringPromise(RecordingState::new("b", log.clone()))),
            "",
        );
        adapter.clear(ClearReason::ConnectionError);
        assert_eq!(
            *log.borrow(),
            vec![
                format!(
                    "a reject InvalidStateError {} Operation aborted.",
                    SystemCode::ConnectionError as u32
                ),
                format!(
                    "b reject InvalidStateError {} Operation aborted.",
                    SystemCode::ConnectionError as u32
                ),
            ]
        );
        // Nothing is left to clear.
        adapter.clear(ClearReason::Destruction);
        assert_eq!(log.borrow().len(), 2);
    }

    #[test]
    fn dropping_the_adapter_aborts_the_promises_left() {
        let log = new_log();
        {
            let mut adapter = CdmPromiseAdapter::new();
            adapter.save_promise(
                Box::new(VoidPromise(RecordingState::new("a", log.clone()))),
                "",
            );
        }
        assert_eq!(
            *log.borrow(),
            vec![format!(
                "a reject InvalidStateError {} Operation aborted.",
                SystemCode::Aborted as u32
            )]
        );
    }
}
