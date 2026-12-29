// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/integrators/custom_form_controls/
//! metrics/custom_form_control_metrics.{h,cc}`.
//!
//! The C++ records to the global UMA histograms. This port records to a
//! [`Histograms`] handle that the caller passes in. Times are recorded in
//! milliseconds, as `UmaHistogramTimes` does in the sample the handle keeps.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta};
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::CustomFormControlOperationResult;

/// `CustomFormControlOperation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomFormControlOperation {
    LoadScript,
    SetValue,
    ClosePopover,
}

/// `GetOperationName`: the name of the operation, used in the histogram name.
fn get_operation_name(operation: CustomFormControlOperation) -> &'static str {
    match operation {
        CustomFormControlOperation::LoadScript => "LoadScript",
        CustomFormControlOperation::SetValue => "SetValue",
        CustomFormControlOperation::ClosePopover => "ClosePopover",
    }
}

/// `LogCustomFormControlFillLatency`.
pub fn log_custom_form_control_fill_latency(histograms: &Histograms, latency: TimeDelta) {
    histograms.record(
        "Autofill.CustomFormControls.FillLatency",
        latency.in_millis(),
    );
}

/// `CreateCustomFormControlScriptLoadLoggingCallback`: returns a callback that
/// logs the result of loading the script. When the result is a success, it also
/// logs how long the load took, measured from now (the time of the call) to the
/// time the callback runs. `clock` supplies both times.
pub fn create_custom_form_control_script_load_logging_callback(
    histograms: Histograms,
    clock: Rc<dyn Clock>,
) -> Box<dyn FnOnce(CustomFormControlOperationResult)> {
    let load_start_time = clock.now_ticks();
    Box::new(move |result: CustomFormControlOperationResult| {
        log_custom_form_control_operation_result(
            &histograms,
            CustomFormControlOperation::LoadScript,
            result,
        );
        if result == CustomFormControlOperationResult::kSuccess {
            histograms.record(
                "Autofill.CustomFormControls.ScriptLoadLatency",
                (clock.now_ticks() - load_start_time).in_millis(),
            );
        }
    })
}

/// `LogCustomFormControlOperationResult`: records the result of `operation`
/// under the histogram for that operation.
pub fn log_custom_form_control_operation_result(
    histograms: &Histograms,
    operation: CustomFormControlOperation,
    result: CustomFormControlOperationResult,
) {
    histograms.record(
        &format!(
            "Autofill.CustomFormControls.OperationResult.{}",
            get_operation_name(operation)
        ),
        result as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TimeDelta};

    #[test]
    fn script_load_logging_callback_success() {
        let histograms = Histograms::default();
        let queue = TaskQueue::default();
        let clock: Rc<dyn Clock> = Rc::new(queue.clone());
        let callback =
            create_custom_form_control_script_load_logging_callback(histograms.clone(), clock);
        queue.fast_forward_by(TimeDelta::from_millis(30));
        callback(CustomFormControlOperationResult::kSuccess);
        assert_eq!(
            histograms.samples("Autofill.CustomFormControls.ScriptLoadLatency"),
            vec![30]
        );
        assert_eq!(
            histograms.samples("Autofill.CustomFormControls.OperationResult.LoadScript"),
            vec![CustomFormControlOperationResult::kSuccess as i64]
        );
    }

    #[test]
    fn script_load_logging_callback_failure() {
        let histograms = Histograms::default();
        let queue = TaskQueue::default();
        let clock: Rc<dyn Clock> = Rc::new(queue.clone());
        let callback =
            create_custom_form_control_script_load_logging_callback(histograms.clone(), clock);
        callback(CustomFormControlOperationResult::kScriptError);
        assert_eq!(
            histograms.total("Autofill.CustomFormControls.ScriptLoadLatency"),
            0
        );
        assert_eq!(
            histograms.samples("Autofill.CustomFormControls.OperationResult.LoadScript"),
            vec![CustomFormControlOperationResult::kScriptError as i64]
        );
    }

    #[test]
    fn operation_result() {
        let histograms = Histograms::default();
        log_custom_form_control_operation_result(
            &histograms,
            CustomFormControlOperation::LoadScript,
            CustomFormControlOperationResult::kScriptError,
        );
        log_custom_form_control_operation_result(
            &histograms,
            CustomFormControlOperation::SetValue,
            CustomFormControlOperationResult::kOptionNotFound,
        );
        log_custom_form_control_operation_result(
            &histograms,
            CustomFormControlOperation::ClosePopover,
            CustomFormControlOperationResult::kSuccess,
        );
        assert_eq!(
            histograms.samples("Autofill.CustomFormControls.OperationResult.LoadScript"),
            vec![CustomFormControlOperationResult::kScriptError as i64]
        );
        assert_eq!(
            histograms.samples("Autofill.CustomFormControls.OperationResult.SetValue"),
            vec![CustomFormControlOperationResult::kOptionNotFound as i64]
        );
        assert_eq!(
            histograms.samples("Autofill.CustomFormControls.OperationResult.ClosePopover"),
            vec![CustomFormControlOperationResult::kSuccess as i64]
        );
    }
}
