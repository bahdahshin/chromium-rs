// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/inference/mediapipe_text_model_executor.h`
//! and `mediapipe_text_model_executor.cc`.
//!
//! [`MediapipeTextModelExecutor`] runs a text classifier on an input. The
//! MediaPipe classifier is a third-party library, so it is the trait
//! [`TextClassifierTask`], and its factory is [`TextClassifierBuilder`].

use components_optimization_guide_s4::execution_status::ExecutionStatus;

/// `ModelFile`: the part of `base::File` that the executor reads, the length of
/// the file and a read at an offset.
pub trait ModelFile {
    /// `GetLength()`. A negative value is an error.
    fn get_length(&self) -> i64;

    /// `ReadAndCheck(offset, data)`: fills `data` from `offset`. Returns false
    /// when the whole buffer cannot be read.
    fn read_and_check(&self, offset: i64, data: &mut [u8]) -> bool;
}

/// The error of a classification, `absl::Status`: whether it is a cancellation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClassifyError {
    /// `absl::IsCancelled`.
    Cancelled(String),
    /// Any other error.
    Other(String),
}

/// `mediapipe::tasks::text::text_classifier::TextClassifier`, as far as the
/// executor needs it. `Category` is `mediapipe::tasks::components::containers::Category`.
pub trait TextClassifierTask {
    /// The category type of the results.
    type Category: Clone;

    /// `TextClassifier::Classify(input)`. The result has one list of categories
    /// per classification.
    fn classify(&mut self, input: &str) -> Result<Vec<Vec<Self::Category>>, ClassifyError>;
}

/// `TextClassifier::Create` with the model in a buffer, and the op resolver of
/// the TFLite build.
pub trait TextClassifierBuilder {
    /// The classifier that is built.
    type Task: TextClassifierTask;

    /// Builds the classifier from the bytes of the model. `None` when the model
    /// cannot be loaded.
    fn create(&self, model_asset_buffer: Vec<u8>) -> Option<Self::Task>;
}

/// The callback of `GetBuildModelExecutionTaskCallback`: builds a classifier
/// from a model file.
pub type BuildModelExecutionTaskCallback<T> =
    Box<dyn Fn(&dyn ModelFile) -> Result<T, ExecutionStatus>>;

/// `BuildModelExecutionTask`: reads the model file into a buffer, and builds the
/// classifier from it.
///
/// A negative length, a failed read, or a classifier that cannot be built gives
/// `ErrorModelFileNotValid`.
pub fn build_model_execution_task<B: TextClassifierBuilder>(
    model_file: &dyn ModelFile,
    builder: &B,
) -> Result<B::Task, ExecutionStatus> {
    let buffer_size = model_file.get_length();
    // Handle potential error from `GetLength()`.
    if buffer_size < 0 {
        // The C++ logs with LOG(ERROR).
        return Err(ExecutionStatus::ErrorModelFileNotValid);
    }
    let Ok(buffer_len) = usize::try_from(buffer_size) else {
        return Err(ExecutionStatus::ErrorModelFileNotValid);
    };
    let mut buffer = vec![0u8; buffer_len];
    if !model_file.read_and_check(0, &mut buffer) {
        // The C++ logs with LOG(ERROR).
        return Err(ExecutionStatus::ErrorModelFileNotValid);
    }
    match builder.create(buffer) {
        Some(task) => Ok(task),
        None => {
            // The C++ logs with LOG(ERROR): "Failed to load model with MediaPipe".
            Err(ExecutionStatus::ErrorModelFileNotValid)
        }
    }
}

/// `MediapipeTextModelExecutor`.
#[derive(Debug, Default)]
pub struct MediapipeTextModelExecutor;

impl MediapipeTextModelExecutor {
    /// The constructor of the C++ class.
    pub fn new() -> Self {
        Self
    }

    /// `Execute`: classifies `input`. Returns the categories of the one
    /// classification, and sets `out_status`.
    ///
    /// An empty input gives `ErrorEmptyOrInvalidInput`, a cancelled call gives
    /// `ErrorCancelled`, and any other error gives `ErrorUnknown`.
    ///
    /// # Panics
    ///
    /// Panics when the classifier does not return exactly one classification,
    /// as the C++ `CHECK_EQ` does.
    pub fn execute<T: TextClassifierTask>(
        &self,
        execution_task: &mut T,
        out_status: &mut ExecutionStatus,
        input: &str,
    ) -> Option<Vec<T::Category>> {
        if input.is_empty() {
            *out_status = ExecutionStatus::ErrorEmptyOrInvalidInput;
            return None;
        }
        // The C++ records a TRACE_EVENT here.
        let classifications = match execution_task.classify(input) {
            Ok(classifications) => classifications,
            Err(ClassifyError::Cancelled(_)) => {
                // The C++ logs with LOG(ERROR): "MediaPipe Execution Cancelled".
                *out_status = ExecutionStatus::ErrorCancelled;
                return None;
            }
            Err(ClassifyError::Other(_)) => {
                // The C++ logs with LOG(ERROR): "MediaPipe Execution Error".
                *out_status = ExecutionStatus::ErrorUnknown;
                return None;
            }
        };
        assert_eq!(
            classifications.len(),
            1,
            "the classifier must return one classification"
        );
        *out_status = ExecutionStatus::Success;
        classifications.into_iter().next()
    }
}

impl MediapipeTextModelExecutor {
    /// `GetBuildModelExecutionTaskCallback`: a callback that builds the
    /// classifier of a model file with `builder`.
    pub fn get_build_model_execution_task_callback<B: TextClassifierBuilder + 'static>(
        builder: B,
    ) -> BuildModelExecutionTaskCallback<B::Task> {
        Box::new(move |model_file: &dyn ModelFile| build_model_execution_task(model_file, &builder))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A classifier that returns a fixed result, in place of the MediaPipe
    /// classifier. It records the inputs it is called with.
    struct FakeClassifier {
        result: Result<Vec<Vec<String>>, ClassifyError>,
        inputs: Vec<String>,
    }

    impl FakeClassifier {
        fn new(result: Result<Vec<Vec<String>>, ClassifyError>) -> Self {
            Self {
                result,
                inputs: Vec::new(),
            }
        }
    }

    impl TextClassifierTask for FakeClassifier {
        type Category = String;

        fn classify(&mut self, input: &str) -> Result<Vec<Vec<String>>, ClassifyError> {
            self.inputs.push(input.to_string());
            self.result.clone()
        }
    }

    /// The status that the caller starts with. `Execute` replaces it on every
    /// path.
    const CALLER_STATUS: ExecutionStatus = ExecutionStatus::Unknown;

    #[test]
    fn execute_rejects_empty_input_without_classifying() {
        let executor = MediapipeTextModelExecutor::new();
        let mut classifier = FakeClassifier::new(Ok(vec![vec!["a".to_string()]]));
        let mut status = CALLER_STATUS;
        let result = executor.execute(&mut classifier, &mut status, "");
        assert_eq!(result, None);
        assert_eq!(status, ExecutionStatus::ErrorEmptyOrInvalidInput);
        assert!(classifier.inputs.is_empty());
    }

    #[test]
    fn execute_returns_the_categories_of_the_one_classification() {
        let executor = MediapipeTextModelExecutor::new();
        let mut classifier =
            FakeClassifier::new(Ok(vec![vec!["first".to_string(), "second".to_string()]]));
        let mut status = CALLER_STATUS;
        let result = executor.execute(&mut classifier, &mut status, "baseball");
        assert_eq!(
            result,
            Some(vec!["first".to_string(), "second".to_string()])
        );
        assert_eq!(status, ExecutionStatus::Success);
        assert_eq!(classifier.inputs, vec!["baseball".to_string()]);
    }

    #[test]
    fn execute_returns_none_for_a_cancelled_classification() {
        let executor = MediapipeTextModelExecutor::new();
        let mut classifier =
            FakeClassifier::new(Err(ClassifyError::Cancelled("cancelled".to_string())));
        let mut status = CALLER_STATUS;
        let result = executor.execute(&mut classifier, &mut status, "input");
        assert_eq!(result, None);
        assert_eq!(status, ExecutionStatus::ErrorCancelled);
    }

    #[test]
    fn execute_returns_none_for_another_classification_error() {
        let executor = MediapipeTextModelExecutor::new();
        let mut classifier = FakeClassifier::new(Err(ClassifyError::Other("failed".to_string())));
        let mut status = CALLER_STATUS;
        let result = executor.execute(&mut classifier, &mut status, "input");
        assert_eq!(result, None);
        assert_eq!(status, ExecutionStatus::ErrorUnknown);
    }

    #[test]
    #[should_panic(expected = "one classification")]
    fn execute_checks_that_there_is_one_classification() {
        let executor = MediapipeTextModelExecutor::new();
        let mut classifier = FakeClassifier::new(Ok(vec![Vec::new(), Vec::new()]));
        let mut status = CALLER_STATUS;
        let _ = executor.execute(&mut classifier, &mut status, "input");
    }
}
