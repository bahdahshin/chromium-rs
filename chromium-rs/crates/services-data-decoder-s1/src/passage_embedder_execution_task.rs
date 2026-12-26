// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/passage_embeddings/passage_embedder_execution_task.h` and `.cc`.
//!
//! TensorFlow Lite is not ported and no crate has it. The calls that this task
//! and [`crate::passage_embedder_executor`] make on it are the traits in this
//! module, which the caller supplies.

/// `absl::Status`, as far as the embedder uses it: success, or an error message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Error(String),
}

impl Status {
    /// `absl::Status::ok()`.
    pub fn is_ok(&self) -> bool {
        matches!(self, Status::Ok)
    }
}

/// `TfLiteTensor`, with the two helpers from `task_utils.h` that the embedder
/// uses: `PopulateTensor<int>` and `PopulateVector<float>`.
pub trait TfLiteTensor {
    /// `TfLiteIntArray* dims` of the tensor, or `None` if the tensor has no
    /// dimensions set.
    fn dims(&self) -> Option<Vec<i32>>;

    /// `PopulateTensor<int>(values, tensor)`: copies `values` into the tensor.
    fn populate_ints(&mut self, values: &[i32]) -> Status;

    /// `PopulateVector<float>(tensor, &output)`: copies the tensor's values out.
    fn read_floats(&self) -> Result<Vec<f32>, Status>;
}

/// `tflite::SignatureRunner`: the inputs and outputs of one named signature.
pub trait SignatureRunner {
    /// `input_names()`.
    fn input_names(&self) -> Vec<String>;

    /// `output_names()`.
    fn output_names(&self) -> Vec<String>;

    /// `input_tensor(name)`. `None` if there is no such input.
    fn input_tensor(&mut self, name: &str) -> Option<&mut dyn TfLiteTensor>;

    /// `output_tensor(name)`. `None` if there is no such output.
    fn output_tensor(&self, name: &str) -> Option<&dyn TfLiteTensor>;

    /// `AllocateTensors()`: returns the TfLite status, `0` for `kTfLiteOk`.
    fn allocate_tensors(&mut self) -> i32;

    /// `Invoke()`: returns the TfLite status, `0` for `kTfLiteOk`.
    fn invoke(&mut self) -> i32;
}

/// `tflite::Interpreter`, as far as the embedder uses it.
pub trait Interpreter {
    /// `signature_keys()`: the names of the signatures.
    fn signature_keys(&self) -> Vec<String>;

    /// `GetSignatureRunner(key)`. `None` if there is no such signature.
    fn get_signature_runner(&mut self, key: &str) -> Option<&mut dyn SignatureRunner>;
}

/// `tflite::task::core::TfLiteEngine`: an interpreter, and the tensors and
/// calls the task needs.
pub trait TfLiteEngine {
    /// `interpreter()`. `None` if the engine has no interpreter.
    fn interpreter(&mut self) -> Option<&mut dyn Interpreter>;

    /// The input tensors of the model, in order, as `BaseTaskApi` gives them.
    fn input_tensors(&mut self) -> Vec<&mut dyn TfLiteTensor>;

    /// The output tensors of the model, in order.
    fn output_tensors(&self) -> Vec<&dyn TfLiteTensor>;

    /// Runs the model on the input tensors.
    fn invoke(&mut self) -> Status;

    /// `Cancel()`: stops a run that is in progress.
    fn cancel(&mut self);
}

/// `PassageEmbedderExecutionTask`: runs a model that takes token ids and returns
/// an embedding.
pub struct PassageEmbedderExecutionTask {
    engine: Box<dyn TfLiteEngine>,
}

impl PassageEmbedderExecutionTask {
    /// `PassageEmbedderExecutionTask(std::unique_ptr<TfLiteEngine>)`.
    pub fn new(tflite_engine: Box<dyn TfLiteEngine>) -> Self {
        Self {
            engine: tflite_engine,
        }
    }

    /// `PassageEmbedderExecutionTask::Execute`. `None` if inference fails.
    pub fn execute(&mut self, input: &[i32]) -> Option<Vec<f32>> {
        self.infer(input).ok()
    }

    /// `BaseTaskApi::Infer`, as the tflite support library runs it: the input
    /// tensors are set in `preprocess`, the model is invoked, and `postprocess`
    /// reads the output.
    fn infer(&mut self, input: &[i32]) -> Result<Vec<f32>, Status> {
        {
            let mut input_tensors = self.engine.input_tensors();
            let status = Self::preprocess(&mut input_tensors, input);
            if !status.is_ok() {
                return Err(status);
            }
        }

        let status = self.engine.invoke();
        if !status.is_ok() {
            return Err(status);
        }

        let output_tensors = self.engine.output_tensors();
        Self::postprocess(&output_tensors, input)
    }

    /// `PassageEmbedderExecutionTask::Preprocess`: copies `input` into the first
    /// input tensor. C++ indexes `input_tensors[0]` without a check, so here an
    /// empty list is an error.
    fn preprocess(input_tensors: &mut [&mut dyn TfLiteTensor], input: &[i32]) -> Status {
        match input_tensors.first_mut() {
            Some(tensor) => tensor.populate_ints(input),
            None => Status::Error("the model has no input tensor".to_string()),
        }
    }

    /// `PassageEmbedderExecutionTask::Postprocess`: reads the first output tensor
    /// as floats. As in C++, an empty list is an error here too.
    fn postprocess(
        output_tensors: &[&dyn TfLiteTensor],
        _input: &[i32],
    ) -> Result<Vec<f32>, Status> {
        let Some(tensor) = output_tensors.first() else {
            return Err(Status::Error("the model has no output tensor".to_string()));
        };
        tensor.read_floats()
    }
}

impl Drop for PassageEmbedderExecutionTask {
    /// `~PassageEmbedderExecutionTask`: cancels the engine.
    fn drop(&mut self) {
        self.engine.cancel();
    }
}
