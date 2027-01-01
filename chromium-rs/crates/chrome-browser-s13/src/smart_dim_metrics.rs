// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/ml/smart_dim/metrics.{h,cc}`.
//!
//! The `UMA_HISTOGRAM_ENUMERATION` macros record into a `Histograms` that the
//! caller passes in, instead of the global histogram system.

use chromium_base::metrics::Histograms;

/// `SmartDimModelResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartDimModelResult {
    Success = 0,
    PreprocessorInitializationFailed = 1,
    PreprocessorOtherError = 2,
    OtherError = 3,
    MismatchedFeatureSizeError = 4,
    MlServiceInitializationFailedError = 5,
}

impl SmartDimModelResult {
    pub const MAX_VALUE: SmartDimModelResult =
        SmartDimModelResult::MlServiceInitializationFailedError;
}

/// `SmartDimParameterResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartDimParameterResult {
    Success = 0,
    UndefinedError = 1,
    ParsingError = 2,
    UseDefaultValue = 3,
}

impl SmartDimParameterResult {
    pub const MAX_VALUE: SmartDimParameterResult = SmartDimParameterResult::UseDefaultValue;
}

/// `LoadComponentEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadComponentEvent {
    Success = 0,
    ReadComponentFilesError = 1,
    LoadPreprocessorError = 2,
    LoadMetadataError = 3,
    LoadModelError = 4,
    CreateGraphExecutorError = 5,
}

impl LoadComponentEvent {
    pub const MAX_VALUE: LoadComponentEvent = LoadComponentEvent::CreateGraphExecutorError;
}

/// `WorkerType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerType {
    BuiltinWorker = 0,
    DownloadWorker = 1,
}

impl WorkerType {
    pub const MAX_VALUE: WorkerType = WorkerType::DownloadWorker;
}

/// `ComponentVersionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentVersionType {
    Default = 0,
    Experimental = 1,
    Empty = 2,
}

impl ComponentVersionType {
    pub const MAX_VALUE: ComponentVersionType = ComponentVersionType::Empty;
}

/// Records the model result.
pub fn log_power_ml_smart_dim_model_result(histograms: &Histograms, result: SmartDimModelResult) {
    histograms.record("PowerML.SmartDimModel.Result", result as i64);
}

/// Records the parameter result.
pub fn log_power_ml_smart_dim_parameter_result(
    histograms: &Histograms,
    result: SmartDimParameterResult,
) {
    histograms.record("PowerML.SmartDimParameter.Result", result as i64);
}

/// Records the component load event.
pub fn log_load_component_event(histograms: &Histograms, event: LoadComponentEvent) {
    histograms.record("PowerML.SmartDimComponent.LoadComponentEvent", event as i64);
}

/// Records the worker type.
pub fn log_worker_type(histograms: &Histograms, worker: WorkerType) {
    histograms.record("PowerML.SmartDimComponent.WorkerType", worker as i64);
}

/// Records the component version type.
pub fn log_component_version_type(histograms: &Histograms, version: ComponentVersionType) {
    histograms.record("PowerML.SmartDimComponent.VersionType", version as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_each_histogram() {
        let histograms = Histograms::default();
        log_power_ml_smart_dim_model_result(&histograms, SmartDimModelResult::OtherError);
        log_power_ml_smart_dim_parameter_result(&histograms, SmartDimParameterResult::ParsingError);
        log_load_component_event(&histograms, LoadComponentEvent::LoadModelError);
        log_worker_type(&histograms, WorkerType::DownloadWorker);
        log_component_version_type(&histograms, ComponentVersionType::Experimental);
        assert_eq!(vec![3], histograms.samples("PowerML.SmartDimModel.Result"));
        assert_eq!(
            vec![2],
            histograms.samples("PowerML.SmartDimParameter.Result")
        );
        assert_eq!(
            vec![4],
            histograms.samples("PowerML.SmartDimComponent.LoadComponentEvent")
        );
        assert_eq!(
            vec![1],
            histograms.samples("PowerML.SmartDimComponent.WorkerType")
        );
        assert_eq!(
            vec![1],
            histograms.samples("PowerML.SmartDimComponent.VersionType")
        );
    }

    #[test]
    fn maximum_values() {
        assert_eq!(SmartDimModelResult::MAX_VALUE as i64, 5);
        assert_eq!(SmartDimParameterResult::MAX_VALUE as i64, 3);
        assert_eq!(LoadComponentEvent::MAX_VALUE as i64, 5);
        assert_eq!(WorkerType::MAX_VALUE as i64, 1);
        assert_eq!(ComponentVersionType::MAX_VALUE as i64, 2);
    }
}
