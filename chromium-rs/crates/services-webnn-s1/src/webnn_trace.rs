// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/webnn/public/cpp/webnn_trace.cc` and `.h`.
//!
//! The Rust version keeps the state of `webnn::ScopedTrace`: the trace ID, the
//! current step and the move rules. It does not emit trace events, because no
//! crate here has Perfetto or the trace-event machinery.

/// Trace category used by the C++ version. Kept for reference only.
pub const WEBNN_TRACE_CATEGORY: &str = "webnn";

/// Scope of a WebNN trace, as the C++ `ScopedTrace` keeps its state. In the C++
/// the trace starts when an object of this type is created and ends when the
/// object is dropped. This port keeps the trace ID and step, but emits no
/// events, so nothing is recorded when the object is created, given a step, or
/// dropped.
///
/// The object can be moved. The moved-from object no longer owns the trace.
#[derive(Debug, PartialEq, Eq)]
pub struct ScopedTrace {
    name: &'static str,
    /// The trace ID. `None` means the trace has been moved out of this object.
    id: Option<u64>,
    /// The current step. `None` means that either the trace has been moved out,
    /// or there is no active sub-trace.
    step_name: Option<&'static str>,
}

impl ScopedTrace {
    /// Creates a trace with the given ID. The C++ constructor takes the next
    /// global trace ID itself; here the caller supplies it.
    pub fn new(name: &'static str, id: u64) -> Self {
        ScopedTrace {
            name,
            id: Some(id),
            step_name: None,
        }
    }

    /// Starts a nested sub-trace in the current trace. The next
    /// [`ScopedTrace::add_step`] call marks the end of the previous sub-trace.
    ///
    /// # Panics
    ///
    /// Panics if the trace has been moved out of this object, as the C++ `CHECK`
    /// does.
    pub fn add_step(&mut self, step_name: &'static str) {
        assert!(self.id.is_some(), "AddStep() after move is not allowed");
        self.step_name = Some(step_name);
    }

    /// The trace ID that the C++ `track()` method wraps in a `perfetto::Track`.
    /// `None` if the trace has been moved out of this object.
    pub fn track_id(&self) -> Option<u64> {
        self.id
    }

    /// The name given at creation.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The current step name, if a sub-trace is active.
    pub fn step_name(&self) -> Option<&'static str> {
        self.step_name
    }

    /// Whether this object still owns a trace, so that dropping it would end
    /// the trace.
    pub fn is_active(&self) -> bool {
        self.id.is_some()
    }
}

impl Drop for ScopedTrace {
    /// The C++ destructor ends the trace if this object still owns it. This
    /// port emits no trace events, so dropping does nothing.
    fn drop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_transfers_the_trace() {
        let mut trace = ScopedTrace::new("Build", 7);
        trace.add_step("Compile");
        let moved = std::mem::replace(&mut trace, ScopedTrace::new("Other", 8));
        assert_eq!(moved.track_id(), Some(7));
        assert_eq!(moved.step_name(), Some("Compile"));
        assert_eq!(moved.name(), "Build");
        assert_eq!(trace.name(), "Other");
    }

    #[test]
    fn add_step_replaces_the_current_step() {
        let mut trace = ScopedTrace::new("Build", 1);
        assert_eq!(trace.step_name(), None);
        trace.add_step("First");
        trace.add_step("Second");
        assert_eq!(trace.step_name(), Some("Second"));
        assert!(trace.is_active());
    }

    #[test]
    fn moved_from_trace_is_not_active() {
        let mut trace = ScopedTrace::new("Build", 3);
        let taken = std::mem::replace(&mut trace, ScopedTrace::new("Tmp", 4));
        assert!(taken.is_active());
        assert_eq!(taken.track_id(), Some(3));
        let emptied = ScopedTrace {
            name: "Gone",
            id: None,
            step_name: None,
        };
        assert!(!emptied.is_active());
        assert_eq!(emptied.track_id(), None);
    }

    #[test]
    #[should_panic(expected = "AddStep() after move")]
    fn add_step_after_move_panics() {
        let mut trace = ScopedTrace {
            name: "Gone",
            id: None,
            step_name: None,
        };
        trace.add_step("Nope");
    }
}
