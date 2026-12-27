// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The functions of `services/on_device_model/ml/chrome_ml.cc` that need only
//! the values passed in: the GPU error classifier, the histogram recorders and
//! the `Constraint*` wrappers.
//!
//! The C++ functions record to the process-wide UMA sink, call
//! `DumpWithoutCrashing` and `TerminateCurrentProcessImmediately`, and call the
//! `llg_*` library of llguidance. Here those are traits, which the caller
//! supplies. The crash keys and the `LOG(ERROR)` lines are not ported.
//!
//! The C callbacks in `ChromeMLMetricsFns` and `ChromeMLConstraintFns` have no
//! context, so they cannot be given these traits. Their tables, and
//! `GetConstraintFns`, are not ported.

use chromium_base::time::TimeDelta;
use services_device_s1::chrome_ml_api::{ChromeMLConstraint, ChromeMLConstraintMask};

/// The UMA histograms that the callbacks record to.
pub trait UmaSink {
    /// `base::UmaHistogramExactLinear`.
    fn exact_linear(&self, name: &str, sample: i32, exclusive_max: i32);
    /// `base::UmaHistogramCustomCounts`.
    fn custom_counts(&self, name: &str, sample: i32, min: i32, exclusive_max: i32, buckets: usize);
    /// `base::UmaHistogramMediumTimes`.
    fn medium_times(&self, name: &str, elapsed: TimeDelta);
    /// `base::UmaHistogramEnumeration`, with the value of the enum.
    fn enumeration(&self, name: &str, value: i32);
}

/// What the GPU error callback needs besides the histograms: the calls that end
/// the process or dump a report.
pub trait GpuErrorSink: UmaSink {
    /// `base::debug::DumpWithoutCrashing`.
    fn dump_without_crashing(&self);
    /// `base::Process::TerminateCurrentProcessImmediately`.
    fn terminate_current_process_immediately(&self, exit_code: i32);
}

/// `GpuErrorReason`, in the order of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuErrorReason {
    Other = 0,
    DxgiErrorDeviceHung = 1,
    DeviceRemoved = 2,
    DeviceCreationFailed = 3,
    OutOfMemory = 4,
    DawnProcTableInitFailed = 5,
}

/// `FatalGpuErrorFn(msg)`: classifies the error message, records the reason,
/// and then dumps a report or ends the process.
///
/// An unknown error panics, as `NOTREACHED()` does in the C++ code.
pub fn fatal_gpu_error_fn(msg: &str, sink: &dyn GpuErrorSink) {
    let error_reason = classify_gpu_error(msg);
    sink.enumeration("OnDeviceModel.GpuErrorReason", error_reason as i32);
    match error_reason {
        GpuErrorReason::Other => {
            panic!("ChromeML(GPU) Error: {msg}");
        }
        GpuErrorReason::DawnProcTableInitFailed => {
            // Collect a report, and keep the process running.
            sink.dump_without_crashing();
        }
        _ => {
            sink.terminate_current_process_immediately(0);
        }
    }
}

/// The order of the checks of `FatalGpuErrorFn`. The first match decides.
fn classify_gpu_error(msg: &str) -> GpuErrorReason {
    if msg.contains("DXGI_ERROR_DEVICE_HUNG") {
        GpuErrorReason::DxgiErrorDeviceHung
    } else if msg.contains("DXGI_ERROR_DEVICE_REMOVED") || msg.contains("VK_ERROR_DEVICE_LOST") {
        GpuErrorReason::DeviceRemoved
    } else if msg.contains("Failed to create device") {
        GpuErrorReason::DeviceCreationFailed
    } else if msg.contains("VK_ERROR_OUT_OF_DEVICE_MEMORY")
        || msg.contains("E_OUTOFMEMORY")
        || msg.contains("VirtualAlloc 1455")
        || msg.contains("Out of memory")
    {
        GpuErrorReason::OutOfMemory
    } else if msg.contains("Dawn's proc tables") {
        GpuErrorReason::DawnProcTableInitFailed
    } else {
        GpuErrorReason::Other
    }
}

/// `RecordExactLinearHistogram(name, sample, exclusive_max)`.
pub fn record_exact_linear_histogram(
    sink: &dyn UmaSink,
    name: &str,
    sample: i32,
    exclusive_max: i32,
) {
    sink.exact_linear(name, sample, exclusive_max);
}

/// `RecordCustomCountsHistogram(name, sample, min, exclusive_max, buckets)`.
pub fn record_custom_counts_histogram(
    sink: &dyn UmaSink,
    name: &str,
    sample: i32,
    min: i32,
    exclusive_max: i32,
    buckets: usize,
) {
    sink.custom_counts(name, sample, min, exclusive_max, buckets);
}

/// `RecordMediumTimesHistogram(name, milliseconds)`.
pub fn record_medium_times_histogram(sink: &dyn UmaSink, name: &str, milliseconds: i64) {
    sink.medium_times(name, TimeDelta::from_millis(milliseconds));
}

/// The llguidance library, as the `llg_*` functions that the `Constraint*`
/// wrappers call.
pub trait LlguidanceApi {
    /// `llg_free_constraint`.
    fn free_constraint(&self, constraint: ChromeMLConstraint);
    /// `llg_compute_mask`. `None` when the call fails.
    fn compute_mask(&self, constraint: ChromeMLConstraint) -> Option<ChromeMLConstraintMask>;
    /// `llg_commit_token`. Returns the library's status, which is negative on
    /// failure.
    fn commit_token(&self, constraint: ChromeMLConstraint, token: u32) -> i32;
    /// `llg_is_stopped`.
    fn is_stopped(&self, constraint: ChromeMLConstraint) -> bool;
    /// `llg_get_error`. `None` for a null pointer.
    fn get_error(&self, constraint: ChromeMLConstraint) -> Option<String>;
    /// `llg_clone_constraint`.
    fn clone_constraint(&self, constraint: ChromeMLConstraint) -> ChromeMLConstraint;
}

/// `ConstraintDelete`.
pub fn constraint_delete(api: &dyn LlguidanceApi, constraint: ChromeMLConstraint) {
    api.free_constraint(constraint);
}

/// `ConstraintComputeMask`. Writes `mask` only when the call succeeds.
pub fn constraint_compute_mask(
    api: &dyn LlguidanceApi,
    constraint: ChromeMLConstraint,
    mask: &mut ChromeMLConstraintMask,
) -> bool {
    match api.compute_mask(constraint) {
        Some(result) => {
            *mask = result;
            true
        }
        None => false,
    }
}

/// `ConstraintCommitToken`: the library's status is not negative.
pub fn constraint_commit_token(
    api: &dyn LlguidanceApi,
    constraint: ChromeMLConstraint,
    token: u32,
) -> bool {
    api.commit_token(constraint, token) >= 0
}

/// `ConstraintIsStopped`.
pub fn constraint_is_stopped(api: &dyn LlguidanceApi, constraint: ChromeMLConstraint) -> bool {
    api.is_stopped(constraint)
}

/// `ConstraintGetError`.
pub fn constraint_get_error(
    api: &dyn LlguidanceApi,
    constraint: ChromeMLConstraint,
) -> Option<String> {
    api.get_error(constraint)
}

/// `ConstraintClone`.
pub fn constraint_clone(
    api: &dyn LlguidanceApi,
    constraint: ChromeMLConstraint,
) -> ChromeMLConstraint {
    api.clone_constraint(constraint)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Records the calls to the sinks.
    #[derive(Default)]
    struct FakeSink {
        calls: RefCell<Vec<String>>,
    }

    impl UmaSink for FakeSink {
        fn exact_linear(&self, name: &str, sample: i32, exclusive_max: i32) {
            self.calls
                .borrow_mut()
                .push(format!("exact {name} {sample} {exclusive_max}"));
        }
        fn custom_counts(
            &self,
            name: &str,
            sample: i32,
            min: i32,
            exclusive_max: i32,
            buckets: usize,
        ) {
            self.calls.borrow_mut().push(format!(
                "custom {name} {sample} {min} {exclusive_max} {buckets}"
            ));
        }
        fn medium_times(&self, name: &str, elapsed: TimeDelta) {
            self.calls
                .borrow_mut()
                .push(format!("medium {name} {}", elapsed.in_micros()));
        }
        fn enumeration(&self, name: &str, value: i32) {
            self.calls.borrow_mut().push(format!("enum {name} {value}"));
        }
    }

    impl GpuErrorSink for FakeSink {
        fn dump_without_crashing(&self) {
            self.calls.borrow_mut().push("dump".to_string());
        }
        fn terminate_current_process_immediately(&self, exit_code: i32) {
            self.calls
                .borrow_mut()
                .push(format!("terminate {exit_code}"));
        }
    }

    #[test]
    fn classifies_each_message() {
        assert_eq!(
            classify_gpu_error("DXGI_ERROR_DEVICE_HUNG here"),
            GpuErrorReason::DxgiErrorDeviceHung
        );
        assert_eq!(
            classify_gpu_error("VK_ERROR_DEVICE_LOST"),
            GpuErrorReason::DeviceRemoved
        );
        assert_eq!(
            classify_gpu_error("Failed to create device"),
            GpuErrorReason::DeviceCreationFailed
        );
        assert_eq!(
            classify_gpu_error("E_OUTOFMEMORY"),
            GpuErrorReason::OutOfMemory
        );
        assert_eq!(
            classify_gpu_error("Dawn's proc tables"),
            GpuErrorReason::DawnProcTableInitFailed
        );
    }

    #[test]
    fn device_removed_wins_over_later_matches() {
        // The first matching check decides, as in the C++ `else if` chain.
        assert_eq!(
            classify_gpu_error("DXGI_ERROR_DEVICE_REMOVED and Out of memory"),
            GpuErrorReason::DeviceRemoved
        );
    }

    #[test]
    fn dawn_error_is_recorded_and_reported_without_exit() {
        let sink = FakeSink::default();
        fatal_gpu_error_fn("Failed to initialize Dawn's proc tables.", &sink);
        assert_eq!(
            *sink.calls.borrow(),
            vec![
                "enum OnDeviceModel.GpuErrorReason 5".to_string(),
                "dump".to_string()
            ]
        );
    }

    #[test]
    fn device_loss_terminates_the_process() {
        let sink = FakeSink::default();
        fatal_gpu_error_fn("VK_ERROR_DEVICE_LOST", &sink);
        assert_eq!(
            *sink.calls.borrow(),
            vec![
                "enum OnDeviceModel.GpuErrorReason 2".to_string(),
                "terminate 0".to_string()
            ]
        );
    }

    #[test]
    #[should_panic(expected = "ChromeML(GPU) Error: something else")]
    fn unknown_gpu_error_panics() {
        let sink = FakeSink::default();
        fatal_gpu_error_fn("something else", &sink);
    }

    #[test]
    fn recorders_pass_their_arguments() {
        let sink = FakeSink::default();
        record_exact_linear_histogram(&sink, "A", 3, 10);
        record_custom_counts_histogram(&sink, "B", 4, 1, 100, 20);
        record_medium_times_histogram(&sink, "C", 250);
        assert_eq!(
            *sink.calls.borrow(),
            vec![
                "exact A 3 10".to_string(),
                "custom B 4 1 100 20".to_string(),
                "medium C 250000".to_string(),
            ]
        );
    }

    /// The llguidance library with fixed answers.
    struct FakeLlg {
        mask_ok: bool,
        commit_status: i32,
    }

    impl LlguidanceApi for FakeLlg {
        fn free_constraint(&self, _constraint: ChromeMLConstraint) {}
        fn compute_mask(&self, _constraint: ChromeMLConstraint) -> Option<ChromeMLConstraintMask> {
            self.mask_ok.then(|| ChromeMLConstraintMask {
                sample_mask: vec![1, 2],
                is_stop: true,
            })
        }
        fn commit_token(&self, _constraint: ChromeMLConstraint, _token: u32) -> i32 {
            self.commit_status
        }
        fn is_stopped(&self, _constraint: ChromeMLConstraint) -> bool {
            true
        }
        fn get_error(&self, _constraint: ChromeMLConstraint) -> Option<String> {
            None
        }
        fn clone_constraint(&self, constraint: ChromeMLConstraint) -> ChromeMLConstraint {
            constraint + 1
        }
    }

    #[test]
    fn compute_mask_writes_only_on_success() {
        let mut mask = ChromeMLConstraintMask::default();
        let ok = FakeLlg {
            mask_ok: true,
            commit_status: 0,
        };
        assert!(constraint_compute_mask(&ok, 7, &mut mask));
        assert_eq!(mask.sample_mask, vec![1, 2]);
        assert!(mask.is_stop);

        let mut untouched = ChromeMLConstraintMask::default();
        let failed = FakeLlg {
            mask_ok: false,
            commit_status: 0,
        };
        assert!(!constraint_compute_mask(&failed, 7, &mut untouched));
        assert_eq!(untouched, ChromeMLConstraintMask::default());
    }

    #[test]
    fn commit_token_accepts_a_zero_status_and_rejects_a_negative_one() {
        let zero = FakeLlg {
            mask_ok: true,
            commit_status: 0,
        };
        let negative = FakeLlg {
            mask_ok: true,
            commit_status: -1,
        };
        assert!(constraint_commit_token(&zero, 1, 42));
        assert!(!constraint_commit_token(&negative, 1, 42));
        assert_eq!(constraint_clone(&zero, 5), 6);
        assert!(constraint_is_stopped(&zero, 5));
        assert_eq!(constraint_get_error(&zero, 5), None);
    }
}
