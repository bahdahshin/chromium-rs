// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/net/network_diagnostics/network_diagnostics_routine.{h,cc}`:
//! the base of the network diagnostics routines. A routine reports its
//! verdict, problems and result value, and the callback receives the result
//! with the time at which the routine completed.
//!
//! The C++ class is abstract. Here the routine is a trait with the four
//! virtual methods; the state that the C++ base class keeps is in
//! [`NetworkDiagnosticsRoutineBase`], which the implementor returns from
//! [`NetworkDiagnosticsRoutine::base`] and [`NetworkDiagnosticsRoutine::base_mut`].
//!
//! ## Differences from the C++
//! - `base::Time::Now()` is read from the operating system clock, as the C++
//!   does on Linux.
//! - The callback is taken out when it runs, so `execute_callback` called a
//!   second time does nothing except stamp the timestamp.

use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};

use crate::network_diagnostics_mojom::{
    RoutineCallSource, RoutineProblems, RoutineResult, RoutineResultValue, RoutineType,
    RoutineVerdict,
};

/// `RoutineResultCallback`: receives the result by value.
pub type RoutineResultCallback = Box<dyn FnOnce(RoutineResult)>;

/// `base::Time::Now()`: the wall clock, as the C++ reads it on Linux.
pub fn system_time_now() -> Time {
    let unix_micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::from_origin(Time::UNIX_EPOCH.since_origin() + TimeDelta::from_micros(unix_micros))
}

/// The state that `NetworkDiagnosticsRoutine` keeps: `result_` and
/// `callback_`.
pub struct NetworkDiagnosticsRoutineBase {
    result: RoutineResult,
    callback: Option<RoutineResultCallback>,
}

impl NetworkDiagnosticsRoutineBase {
    /// `NetworkDiagnosticsRoutine(source)`: the verdict is `NotRun`.
    pub fn new(source: RoutineCallSource) -> Self {
        Self {
            result: RoutineResult {
                verdict: RoutineVerdict::NotRun,
                source,
                ..RoutineResult::default()
            },
            callback: None,
        }
    }

    /// The result as it is now.
    pub fn result(&self) -> &RoutineResult {
        &self.result
    }

    /// `set_verdict`.
    pub fn set_verdict(&mut self, verdict: RoutineVerdict) {
        self.result.verdict = verdict;
    }

    /// `set_problems`.
    pub fn set_problems(&mut self, problems: Option<RoutineProblems>) {
        self.result.problems = problems;
    }

    /// `set_result_value`.
    pub fn set_result_value(&mut self, result_value: Option<RoutineResultValue>) {
        self.result.result_value = result_value;
    }

    /// `set_source_for_testing`.
    pub fn set_source_for_testing(&mut self, source: RoutineCallSource) {
        self.result.source = source;
    }
}

/// `NetworkDiagnosticsRoutine`: the virtual methods are trait methods.
pub trait NetworkDiagnosticsRoutine {
    /// The base state of the routine.
    fn base(&self) -> &NetworkDiagnosticsRoutineBase;

    /// The base state of the routine, for changes.
    fn base_mut(&mut self) -> &mut NetworkDiagnosticsRoutineBase;

    /// `Type()`: the type of the routine.
    fn routine_type(&self) -> RoutineType;

    /// `CanRun()`: whether this routine is capable of being run.
    fn can_run(&mut self) -> bool {
        true
    }

    /// `Run()`: the routine logic. It reports through `execute_callback`.
    fn run(&mut self);

    /// `AnalyzeResultsAndExecuteCallback()`.
    fn analyze_results_and_execute_callback(&mut self);

    /// `RunRoutine(callback)`: runs the routine, or reports that it did not
    /// run when `can_run` says no.
    fn run_routine(&mut self, callback: RoutineResultCallback) {
        self.base_mut().callback = Some(callback);

        if !self.can_run() {
            self.execute_callback();
            return;
        }

        self.run();
    }

    /// `ExecuteCallback()`: stamps the result with the current time and passes
    /// a copy of it to the callback.
    fn execute_callback(&mut self) {
        let base = self.base_mut();
        base.result.timestamp = system_time_now();
        let result = base.result.clone();
        if let Some(callback) = base.callback.take() {
            callback(result);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    const INITIAL_VERDICT: RoutineVerdict = RoutineVerdict::NotRun;
    const VERDICT: RoutineVerdict = RoutineVerdict::NoProblem;
    const TYPE: RoutineType = RoutineType::HttpFirewall;
    const SOURCE: RoutineCallSource = RoutineCallSource::DiagnosticsUi;

    /// Minimal definition for an inherited routine. Its `run` reports at once.
    struct TestNetworkDiagnosticsRoutine {
        base: NetworkDiagnosticsRoutineBase,
    }

    impl TestNetworkDiagnosticsRoutine {
        fn new(source: RoutineCallSource) -> Self {
            Self {
                base: NetworkDiagnosticsRoutineBase::new(source),
            }
        }
    }

    impl NetworkDiagnosticsRoutine for TestNetworkDiagnosticsRoutine {
        fn base(&self) -> &NetworkDiagnosticsRoutineBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut NetworkDiagnosticsRoutineBase {
            &mut self.base
        }

        fn routine_type(&self) -> RoutineType {
            TYPE
        }

        fn run(&mut self) {
            self.execute_callback();
        }

        fn analyze_results_and_execute_callback(&mut self) {}
    }

    /// The fixture: the routine. The C++ fixture also has a `can_run_` flag
    /// that `set_can_run` sets. The C++ test routine does not override
    /// `CanRun`, so the flag has no effect, and it is not kept here.
    struct Fixture {
        routine: TestNetworkDiagnosticsRoutine,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                routine: TestNetworkDiagnosticsRoutine::new(RoutineCallSource::Unknown),
            }
        }
    }

    fn run_and_capture(routine: &mut TestNetworkDiagnosticsRoutine) -> RoutineResult {
        let captured: Rc<RefCell<Option<RoutineResult>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&captured);
        routine.run_routine(Box::new(move |result| {
            *sink.borrow_mut() = Some(result);
        }));
        let result = captured.borrow_mut().take();
        result.expect("the callback ran")
    }

    #[test]
    fn test_default_routine() {
        let mut fixture = Fixture::new();
        fixture.routine.base_mut().set_verdict(VERDICT);

        let result = run_and_capture(&mut fixture.routine);
        assert_eq!(result.verdict, VERDICT);
        assert!(!result.timestamp.is_null());
    }

    #[test]
    fn not_run_routine() {
        // `set_can_run(false)` of the C++ fixture has no effect here, see
        // `Fixture`.
        let mut fixture = Fixture::new();

        let result = run_and_capture(&mut fixture.routine);
        assert_eq!(result.verdict, INITIAL_VERDICT);
        assert!(!result.timestamp.is_null());
    }

    #[test]
    fn correct_source() {
        let mut fixture = Fixture::new();
        fixture.routine.base_mut().set_source_for_testing(SOURCE);

        let result = run_and_capture(&mut fixture.routine);
        assert_eq!(result.source, SOURCE);
        assert_eq!(result.verdict, INITIAL_VERDICT);
        assert!(!result.timestamp.is_null());
    }
}
