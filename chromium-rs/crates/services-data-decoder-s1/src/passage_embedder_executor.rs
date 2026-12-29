// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/passage_embeddings/passage_embedder_executor.h` and `.cc`: the
//! History and Gemma models, which turn token ids into an embedding.
//!
//! The model runs on the TensorFlow Lite calls in
//! [`crate::passage_embedder_execution_task`]. The `CHECK`s of the C++ are
//! `assert!`s here, with a `# Panics` note where they can fail.

use crate::passage_embedder_execution_task::{
    PassageEmbedderExecutionTask, Status, TfLiteEngine, TfLiteTensor,
};

/// `kTfLiteOk`.
const K_TF_LITE_OK: i32 = 0;

/// `EmbedderExecutionResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmbedderExecutionResult {
    pub embeddings: Vec<f32>,
    pub signature_length: u32,
}

/// `PassageEmbedderExecutor`: runs a model on token ids.
pub trait PassageEmbedderExecutor {
    /// `Execute(raw_tokens)`. `None` if the model fails.
    fn execute(&mut self, raw_tokens: &[i32]) -> Option<EmbedderExecutionResult>;
}

/// `HistoryModelExecutor`: runs the History Embeddings model, which takes a
/// fixed window of tokens.
pub struct HistoryModelExecutor {
    task: Box<PassageEmbedderExecutionTask>,
    input_window_size: u32,
    eos_id: i32,
}

impl HistoryModelExecutor {
    /// `HistoryModelExecutor(input_window_size, eos_id, tflite_engine)`.
    pub fn new(input_window_size: u32, eos_id: i32, tflite_engine: Box<dyn TfLiteEngine>) -> Self {
        Self {
            task: Box::new(PassageEmbedderExecutionTask::new(tflite_engine)),
            input_window_size,
            eos_id,
        }
    }

    /// `HistoryModelExecutor::FormatInput`. Public for testing.
    ///
    /// The tokens are cut to the window, then an end-of-sequence token follows
    /// them if there is room, then zeros pad the window. The History Embeddings
    /// model expects the zero padding after the end-of-sequence token.
    pub fn format_input(input: &[i32], input_window_size: u32, eos_id: i32) -> Vec<i32> {
        let window = usize::try_from(input_window_size).unwrap_or(usize::MAX);
        let mut formatted = Vec::with_capacity(window.min(input.len() + 1));
        let content_to_copy = input.len().min(window);
        formatted.extend(input.iter().take(content_to_copy).copied());
        if formatted.len() < window {
            formatted.push(eos_id);
        }
        formatted.resize(window, 0);
        formatted
    }
}

impl PassageEmbedderExecutor for HistoryModelExecutor {
    /// `HistoryModelExecutor::Execute`.
    fn execute(&mut self, raw_tokens: &[i32]) -> Option<EmbedderExecutionResult> {
        let output = self.task.execute(&Self::format_input(
            raw_tokens,
            self.input_window_size,
            self.eos_id,
        ))?;
        Some(EmbedderExecutionResult {
            embeddings: output,
            signature_length: self.input_window_size,
        })
    }
}

/// `GemmaModelExecutor`: runs the Gemma model, which has one signature per
/// sequence length.
pub struct GemmaModelExecutor {
    tflite_engine: Box<dyn TfLiteEngine>,
    bos_id: i32,
    eos_id: i32,
    pad_id: i32,
    available_signatures: Vec<ModelSignature>,
    last_signature_name: String,
}

/// `GemmaModelExecutor::ModelSignature`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSignature {
    pub sequence_length: usize,
    pub name: String,
}

/// `GemmaModelExecutor::kControlTokensCount`: the begin and end tokens.
pub const GEMMA_CONTROL_TOKENS_COUNT: usize = 2;

/// Returns the batch size and sequence length of a model input, if it is a
/// `[batch, sequence]` tensor of non-negative sizes.
fn input_shape(tensor: &dyn TfLiteTensor) -> Option<(usize, usize)> {
    let dims = tensor.dims()?;
    if dims.len() != 2 {
        return None;
    }
    let batch_size = usize::try_from(*dims.first()?).ok()?;
    let sequence_length = usize::try_from(*dims.get(1)?).ok()?;
    Some((batch_size, sequence_length))
}

/// `GemmaModelExecutor::ExtractSignatures`: the signatures that take one
/// sequence of at least the control tokens, sorted by sequence length.
///
/// `std::sort` is not stable, so signatures of equal length may come out in
/// another order than in C++.
fn extract_signatures(tflite_engine: &mut dyn TfLiteEngine) -> Vec<ModelSignature> {
    let Some(interpreter) = tflite_engine.interpreter() else {
        return Vec::new();
    };
    let mut available_signatures = Vec::new();
    for key in interpreter.signature_keys() {
        assert!(!key.is_empty(), "a signature has an empty name");
        // A key that the interpreter lists always has a runner.
        let Some(runner) = interpreter.get_signature_runner(&key) else {
            continue;
        };

        let input_names = runner.input_names();
        assert!(!input_names.is_empty(), "a signature has no inputs");
        let Some(input_name) = input_names.first() else {
            continue;
        };
        let Some(input_tensor) = runner.input_tensor(input_name) else {
            continue;
        };
        if let Some((batch_size, sequence_length)) = input_shape(input_tensor) {
            if batch_size == 1 && sequence_length >= GEMMA_CONTROL_TOKENS_COUNT {
                available_signatures.push(ModelSignature {
                    sequence_length,
                    name: key,
                });
            }
        }
    }

    assert!(
        !available_signatures.is_empty(),
        "the model has no usable signature"
    );

    available_signatures.sort_by_key(|signature| signature.sequence_length);
    available_signatures
}

impl GemmaModelExecutor {
    /// `GemmaModelExecutor(bos_id, eos_id, pad_id, tflite_engine)`.
    ///
    /// # Panics
    ///
    /// If the model has no interpreter, or no signature that takes a sequence of
    /// at least the control tokens. The C++ `CHECK`s these.
    pub fn new(
        bos_id: i32,
        eos_id: i32,
        pad_id: i32,
        mut tflite_engine: Box<dyn TfLiteEngine>,
    ) -> Self {
        assert!(
            tflite_engine.interpreter().is_some(),
            "the engine has no interpreter"
        );
        let available_signatures = extract_signatures(tflite_engine.as_mut());
        Self {
            tflite_engine,
            bos_id,
            eos_id,
            pad_id,
            available_signatures,
            last_signature_name: String::new(),
        }
    }

    /// `GemmaModelExecutor::FormatInput`. Public for testing.
    ///
    /// # Panics
    ///
    /// If `signature_length` is less than the control tokens count. The C++
    /// `CHECK_GE`s this.
    pub fn format_input(
        raw_tokens: &[i32],
        signature_length: usize,
        bos_id: i32,
        eos_id: i32,
        pad_id: i32,
    ) -> Vec<i32> {
        let mut tokens = Vec::with_capacity(signature_length);

        // 1. Add the start-of-sequence token.
        tokens.push(bos_id);

        // 2. Add the tokens, cut to fit the signature.
        assert!(
            signature_length >= GEMMA_CONTROL_TOKENS_COUNT,
            "the signature is shorter than the control tokens"
        );
        let max_content = signature_length - GEMMA_CONTROL_TOKENS_COUNT;
        let content_to_copy = raw_tokens.len().min(max_content);
        tokens.extend(raw_tokens.iter().take(content_to_copy).copied());

        // 3. Add the end-of-sequence token.
        tokens.push(eos_id);

        // 4. Pad with pad_id up to the exact signature length.
        tokens.resize(signature_length, pad_id);

        tokens
    }

    /// `GemmaModelExecutor::GetSignature`: the first signature whose length
    /// holds `sequence_length`, or the longest one. `None` only if there are no
    /// signatures, which the constructor does not allow. C++ returns a reference.
    pub fn get_signature(
        sequence_length: usize,
        available_signatures: &[ModelSignature],
    ) -> Option<&ModelSignature> {
        available_signatures
            .iter()
            .find(|signature| sequence_length <= signature.sequence_length)
            .or_else(|| available_signatures.last())
    }
}

impl PassageEmbedderExecutor for GemmaModelExecutor {
    /// `GemmaModelExecutor::Execute`.
    ///
    /// # Panics
    ///
    /// If the model fails at any step. The C++ `CHECK`s each step.
    fn execute(&mut self, raw_tokens: &[i32]) -> Option<EmbedderExecutionResult> {
        let signature = Self::get_signature(
            raw_tokens.len() + GEMMA_CONTROL_TOKENS_COUNT,
            &self.available_signatures,
        )?
        .clone();
        let formatted = Self::format_input(
            raw_tokens,
            signature.sequence_length,
            self.bos_id,
            self.eos_id,
            self.pad_id,
        );

        let interpreter = self.tflite_engine.interpreter()?;
        let runner = interpreter.get_signature_runner(&signature.name)?;

        if self.last_signature_name != signature.name {
            assert_eq!(runner.allocate_tensors(), K_TF_LITE_OK);
            self.last_signature_name = signature.name.clone();
        }

        let input_names = runner.input_names();
        assert!(!input_names.is_empty(), "the signature has no inputs");
        let input_name = input_names.first()?;
        let input_tensor = runner.input_tensor(input_name)?;
        assert!(
            input_tensor.populate_ints(&formatted) == Status::Ok,
            "the input does not fit the tensor"
        );

        assert_eq!(runner.invoke(), K_TF_LITE_OK);

        let output_names = runner.output_names();
        assert!(!output_names.is_empty(), "the signature has no outputs");
        let output_name = output_names.first()?;
        let output_tensor = runner.output_tensor(output_name)?;
        let output = output_tensor.read_floats();
        assert!(output.is_ok(), "the output cannot be read");
        let output = output.ok()?;

        Some(EmbedderExecutionResult {
            embeddings: output,
            signature_length: u32::try_from(signature.sequence_length).unwrap_or(u32::MAX),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The inputs and expected values are those of
    // passage_embedder_executor_unittest.cc.

    #[test]
    fn history_model_format_input() {
        // Window size 5, EOS ID 99.
        // Short sequence: the EOS token follows it, then zeros pad the window.
        let short_seq = [10, 11, 12];
        assert_eq!(
            HistoryModelExecutor::format_input(&short_seq, 5, 99),
            vec![10, 11, 12, 99, 0]
        );

        // Exact length: the EOS token is skipped, and no padding is applied.
        let exact_seq = [10, 11, 12, 13, 14];
        assert_eq!(
            HistoryModelExecutor::format_input(&exact_seq, 5, 99),
            vec![10, 11, 12, 13, 14]
        );

        // Over-length: the tokens are cut at the window, and the EOS token is
        // omitted.
        let long_seq = [10, 11, 12, 13, 14, 15, 16];
        assert_eq!(
            HistoryModelExecutor::format_input(&long_seq, 5, 99),
            vec![10, 11, 12, 13, 14]
        );
    }

    #[test]
    fn history_model_format_input_empty() {
        assert_eq!(
            HistoryModelExecutor::format_input(&[], 5, 99),
            vec![99, 0, 0, 0, 0]
        );
    }

    #[test]
    fn gemma_model_get_signature() {
        let signatures = vec![
            ModelSignature {
                sequence_length: 10,
                name: "sig_10".to_string(),
            },
            ModelSignature {
                sequence_length: 20,
                name: "sig_20".to_string(),
            },
            ModelSignature {
                sequence_length: 30,
                name: "sig_30".to_string(),
            },
        ];

        // Fits well within the first signature (10).
        let sig1 = GemmaModelExecutor::get_signature(8, &signatures);
        assert_eq!(sig1.map(|s| s.sequence_length), Some(10));
        assert_eq!(sig1.map(|s| s.name.as_str()), Some("sig_10"));

        // Exact boundary fit for the second signature (20).
        let sig2 = GemmaModelExecutor::get_signature(20, &signatures);
        assert_eq!(sig2.map(|s| s.sequence_length), Some(20));
        assert_eq!(sig2.map(|s| s.name.as_str()), Some("sig_20"));

        // Longer than every signature (30): the largest one is used.
        let sig3 = GemmaModelExecutor::get_signature(40, &signatures);
        assert_eq!(sig3.map(|s| s.sequence_length), Some(30));
        assert_eq!(sig3.map(|s| s.name.as_str()), Some("sig_30"));
    }

    #[test]
    fn gemma_model_format_input() {
        // BOS ID 1, EOS ID 2, PAD ID 0.

        // Short sequence that needs padding. Two tokens need four positions, and
        // the signature has five: BOS, 10, 11, EOS, PAD.
        let formatted1 = GemmaModelExecutor::format_input(&[10, 11], 5, 1, 2, 0);
        assert_eq!(formatted1, vec![1, 10, 11, 2, 0]);

        // Exact boundary fit: BOS, 10, 11, 12, EOS.
        let formatted2 = GemmaModelExecutor::format_input(&[10, 11, 12], 5, 1, 2, 0);
        assert_eq!(formatted2, vec![1, 10, 11, 12, 2]);

        // Over-length: the tokens are cut so that BOS and EOS still fit. Ten
        // tokens into a signature of ten leave eight for the tokens.
        let formatted3 = GemmaModelExecutor::format_input(
            &[10, 11, 12, 13, 14, 15, 16, 17, 18, 19],
            10,
            1,
            2,
            0,
        );
        assert_eq!(formatted3, vec![1, 10, 11, 12, 13, 14, 15, 16, 17, 2]);
    }

    #[test]
    fn gemma_model_format_input_empty() {
        let formatted = GemmaModelExecutor::format_input(&[], 10, 1, 2, 0);
        assert_eq!(formatted, vec![1, 2, 0, 0, 0, 0, 0, 0, 0, 0]);
    }
}
