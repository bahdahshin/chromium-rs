// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ai/decision_model_schema_compiler.h` and `.cc`.
//!
//! The `blink::mojom::AIDecisionModel*` types are generated, and no crate has
//! them. [`mojom`] holds the fields that this file uses.

use std::collections::BTreeSet;

use components_enterprise_s1::passage_embeddings_types::Embedding;

/// The `blink::mojom` types of `ai_decision_model.mojom`, with the fields that
/// the compiler uses.
pub mod mojom {
    /// `blink::mojom::AIDecisionModelQuestionType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
    pub enum AiDecisionModelQuestionType {
        Boolean,
        #[default]
        Choice,
        Score,
    }

    /// `blink::mojom::AIDecisionModelOption`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct AiDecisionModelOption {
        pub label: String,
        pub description: Option<String>,
    }

    /// `blink::mojom::AIDecisionModelQuestion`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct AiDecisionModelQuestion {
        pub id: String,
        pub prompt: String,
        pub r#type: AiDecisionModelQuestionType,
        pub options: Vec<AiDecisionModelOption>,
    }

    /// `blink::mojom::AIDecisionModelOptionProbability`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct AiDecisionModelOptionProbability {
        pub label: String,
        pub probability: f32,
    }

    /// `blink::mojom::AIDecisionModelDecision`.
    #[derive(Clone, Debug, PartialEq)]
    pub struct AiDecisionModelDecision {
        pub question_id: String,
        pub top_label: String,
        pub confidence: f32,
        pub probabilities: Vec<AiDecisionModelOptionProbability>,
        /// Only set for score questions.
        pub score: Option<f32>,
    }

    /// `blink::mojom::AIDecisionModelResult`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct AiDecisionModelResult {
        pub decisions: Vec<AiDecisionModelDecision>,
    }
}

use mojom::{
    AiDecisionModelDecision, AiDecisionModelOptionProbability, AiDecisionModelQuestion,
    AiDecisionModelQuestionType as QuestionType, AiDecisionModelResult,
};

/// `DecisionModelSchemaCompiler::CompiledOption`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompiledOption {
    /// The label returned to the developer, such as "true", "bug" or "4".
    pub label: String,
    /// Optional criteria shown to the model next to the label.
    pub description: String,
}

/// `DecisionModelSchemaCompiler::CompiledQuestion`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompiledQuestion {
    /// Unique question identifier returned in each decision.
    pub id: String,
    /// The question or classification criteria evaluated by the model.
    pub prompt: String,
    /// Question type.
    pub question_type: QuestionType,
    /// Candidate options. Boolean questions always have "true" then "false".
    pub options: Vec<CompiledOption>,
}

/// `DecisionModelSchemaCompiler::CompiledSchema`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompiledSchema {
    /// The questions, evaluated in order by each decision call.
    pub questions: Vec<CompiledQuestion>,
}

/// `DecisionModelSchemaCompiler`: validates and compiles a decision schema,
/// decodes per-option weights into results, and formats and scores passages for
/// the embedding backend.
///
/// For score questions with L levels, [`DecisionModelSchemaCompiler::decode_result`]
/// computes the expected 0-based level index `sum(i * p_i)` in `[0, L - 1]`.
pub struct DecisionModelSchemaCompiler;

impl DecisionModelSchemaCompiler {
    // Known limit, as in the C++: the upper bounds for
    // `kChoice` and `kScore` option counts are fixed here, not per backend.
    /// `kMaxQuestions`.
    pub const MAX_QUESTIONS: usize = 16;
    /// `kMinChoiceOptions`.
    pub const MIN_CHOICE_OPTIONS: usize = 2;
    /// `kMaxChoiceOptions`.
    pub const MAX_CHOICE_OPTIONS: usize = 26;
    /// `kMinScoreLevels`.
    pub const MIN_SCORE_LEVELS: usize = 2;
    /// `kMaxScoreLevels`.
    pub const MAX_SCORE_LEVELS: usize = 11;

    /// `kDefaultEmbeddingTemperature`.
    pub const DEFAULT_EMBEDDING_TEMPERATURE: f32 = 0.05;

    /// `DecisionModelSchemaCompiler::Compile`: validates and compiles the
    /// schema. Returns a human-readable error if the schema is empty, too
    /// large, or malformed.
    pub fn compile(questions: &[AiDecisionModelQuestion]) -> Result<CompiledSchema, String> {
        if questions.is_empty() {
            return Err("At least one question is required.".to_owned());
        }
        if questions.len() > Self::MAX_QUESTIONS {
            return Err(format!(
                "At most {} questions are supported.",
                Self::MAX_QUESTIONS
            ));
        }

        let mut schema = CompiledSchema::default();
        let mut ids = BTreeSet::new();
        for question in questions {
            if is_blank(&question.id) {
                return Err("Question id must not be empty.".to_owned());
            }
            if is_blank(&question.prompt) {
                return Err(format!(
                    "Question prompt in question '{}' must not be empty.",
                    question.id
                ));
            }
            if !ids.insert(question.id.as_str()) {
                return Err(format!("Duplicate question id: {}", question.id));
            }

            let mut compiled = CompiledQuestion {
                id: question.id.clone(),
                prompt: question.prompt.clone(),
                question_type: question.r#type,
                options: Vec::new(),
            };

            match question.r#type {
                QuestionType::Boolean => {
                    if !question.options.is_empty() {
                        return Err(format!(
                            "Boolean question '{}' must not specify options.",
                            question.id
                        ));
                    }
                    // Known limit, as in the C++: the default boolean
                    // descriptions are not evaluated.
                    compiled.options = vec![
                        CompiledOption {
                            label: "true".to_owned(),
                            description: "true, yes, affirmative.".to_owned(),
                        },
                        CompiledOption {
                            label: "false".to_owned(),
                            description: "No, false, none, not applicable, unrelated.".to_owned(),
                        },
                    ];
                }
                QuestionType::Score => {
                    if question.options.len() < Self::MIN_SCORE_LEVELS
                        || question.options.len() > Self::MAX_SCORE_LEVELS
                    {
                        return Err(format!(
                            "Score question '{}' needs between {} and {} levels.",
                            question.id,
                            Self::MIN_SCORE_LEVELS,
                            Self::MAX_SCORE_LEVELS
                        ));
                    }
                }
                QuestionType::Choice => {
                    if question.options.len() < Self::MIN_CHOICE_OPTIONS
                        || question.options.len() > Self::MAX_CHOICE_OPTIONS
                    {
                        return Err(format!(
                            "Choice question '{}' needs between {} and {} options.",
                            question.id,
                            Self::MIN_CHOICE_OPTIONS,
                            Self::MAX_CHOICE_OPTIONS
                        ));
                    }
                }
            }

            if !question.options.is_empty() {
                let mut labels = BTreeSet::new();
                compiled.options.reserve(question.options.len());
                for option in &question.options {
                    if is_blank(&option.label) {
                        return Err(format!(
                            "Option labels in question '{}' must not be empty.",
                            question.id
                        ));
                    }
                    if !labels.insert(option.label.as_str()) {
                        return Err(format!(
                            "Duplicate option label '{}' in question '{}'.",
                            option.label, question.id
                        ));
                    }
                    compiled.options.push(CompiledOption {
                        label: option.label.clone(),
                        description: option.description.clone().unwrap_or_default(),
                    });
                }
            }

            schema.questions.push(compiled);
        }

        Ok(schema)
    }

    /// `DecisionModelSchemaCompiler::BuildOptionEmbeddingPassage`: the
    /// EmbeddingGemma document passage for an option of a question.
    ///
    /// # Panics
    ///
    /// Panics when `question_index` or `option_index` is out of range, as the
    /// C++ `CHECK_LT`s do.
    pub fn build_option_embedding_passage(
        schema: &CompiledSchema,
        question_index: usize,
        option_index: usize,
    ) -> String {
        assert!(question_index < schema.questions.len());
        let question = &schema.questions[question_index];
        assert!(option_index < question.options.len());
        let option = &question.options[option_index];

        let label = format_label(&option.label);
        let detail = if is_blank(&option.description) {
            label.as_str()
        } else {
            option.description.as_str()
        };
        // Known limit, as in the C++: passage templates are not moved to a model config,
        // and option details are truncated when long prompts exceed the token window.
        match question.question_type {
            QuestionType::Score => format!(
                "title: Level {option_index} | text: Question: {} - {detail}",
                question.prompt
            ),
            QuestionType::Boolean | QuestionType::Choice => format!(
                "title: {label} | text: Question: {} - {detail}",
                question.prompt
            ),
        }
    }

    /// `DecisionModelSchemaCompiler::BuildInputEmbeddingPassage`: the
    /// EmbeddingGemma classification query for `input`. The question prompt is
    /// left out, since schema text outweighs the input.
    pub fn build_input_embedding_passage(input: &str) -> String {
        format!("task: classification | query: {input}")
    }

    /// `DecisionModelSchemaCompiler::ScoreQuestionEmbeddings`: temperature-scaled
    /// similarity weights of the option embeddings, for EmbeddingGemma. Returns
    /// an empty list for invalid input.
    pub fn score_question_embeddings(
        input_embedding: &Embedding,
        option_embeddings: &[Embedding],
        temperature: f32,
    ) -> Vec<f32> {
        if option_embeddings.len() < 2 || !temperature.is_finite() || temperature <= 0.0 {
            return Vec::new();
        }
        let input_data = input_embedding.get_data();
        let dim = input_data.len();
        if dim == 0 {
            return Vec::new();
        }

        // Whiten the option embeddings by their weighted centroid.
        let mut weighted_centroid = vec![0.0f32; dim];
        for option in option_embeddings {
            let option_data = option.get_data();
            if option_data.len() != dim {
                return Vec::new();
            }
            for (centroid, value) in weighted_centroid.iter_mut().zip(option_data) {
                *centroid += value;
            }
        }
        let whitening_weight = if option_embeddings.len() == 2 {
            BINARY_CENTROID_WHITENING_WEIGHT
        } else {
            MULTI_OPTION_CENTROID_WHITENING_WEIGHT
        };
        let centroid_scale = whitening_weight / option_embeddings.len() as f32;
        for centroid in &mut weighted_centroid {
            *centroid *= centroid_scale;
        }

        let mut dots = vec![0.0f64; option_embeddings.len()];
        let mut total_norm_sq = 0.0f64;
        for (i, option) in option_embeddings.iter().enumerate() {
            let mut dot = 0.0f64;
            let mut norm_sq = 0.0f64;
            for ((value, input), centroid) in option
                .get_data()
                .iter()
                .zip(input_data)
                .zip(&weighted_centroid)
            {
                let whitened = f64::from(value - centroid);
                dot += f64::from(*input) * whitened;
                norm_sq += whitened * whitened;
            }
            dots[i] = dot;
            total_norm_sq += norm_sq;
        }

        // Normalize by the shared RMS residual norm, so that the temperature
        // stays calibrated without changing the ranking of the options.
        let mean_norm_sq = total_norm_sq / option_embeddings.len() as f64;
        let rms_norm = if mean_norm_sq > MIN_WHITENED_NORM_SQ {
            mean_norm_sq.sqrt()
        } else {
            0.0
        };

        let mut sims = Vec::with_capacity(option_embeddings.len());
        let mut max_sim = f32::NEG_INFINITY;
        for (i, option) in option_embeddings.iter().enumerate() {
            let sim = if rms_norm > 0.0 {
                (dots[i] / rms_norm) as f32
            } else {
                input_embedding.score_with(option)
            };
            sims.push(sim);
            max_sim = max_sim.max(sim);
        }

        sims.iter()
            .map(|sim| ((sim - max_sim) / temperature).exp())
            .collect()
    }

    /// `DecisionModelSchemaCompiler::DecodeResult`: normalizes
    /// `question_option_scores[q][o]` (one non-negative weight per option) into
    /// a result with the top label, the confidence, the full distribution and,
    /// for score questions, the expected value. Returns `None` when the shape
    /// does not match `schema`.
    pub fn decode_result(
        schema: &CompiledSchema,
        question_option_scores: &[Vec<f32>],
    ) -> Option<AiDecisionModelResult> {
        if question_option_scores.len() != schema.questions.len() {
            return None;
        }

        let mut result = AiDecisionModelResult::default();
        for (question, raw) in schema.questions.iter().zip(question_option_scores) {
            let num_options = question.options.len();
            if raw.len() != num_options || num_options == 0 {
                return None;
            }

            // Negative and non-finite weights count as zero.
            let mut probs: Vec<f32> = raw
                .iter()
                .map(|&weight| {
                    if weight.is_finite() {
                        weight.max(0.0)
                    } else {
                        0.0
                    }
                })
                .collect();
            let sum: f64 = probs.iter().map(|&p| f64::from(p)).sum();
            // Known limit, as in the C++: overflow in the sum is not handled.
            for p in &mut probs {
                *p = if sum > 0.0 {
                    (f64::from(*p) / sum) as f32
                } else {
                    1.0 / num_options as f32
                };
            }

            // The first of the largest values, as `std::max_element` gives.
            let mut top = 0;
            for (i, p) in probs.iter().enumerate() {
                if *p > probs[top] {
                    top = i;
                }
            }

            let mut decision = AiDecisionModelDecision {
                question_id: question.id.clone(),
                top_label: question.options[top].label.clone(),
                confidence: probs[top],
                probabilities: Vec::with_capacity(num_options),
                score: None,
            };
            for (option, p) in question.options.iter().zip(&probs) {
                decision
                    .probabilities
                    .push(AiDecisionModelOptionProbability {
                        label: option.label.clone(),
                        probability: *p,
                    });
            }
            if question.question_type == QuestionType::Score {
                let score: f64 = probs
                    .iter()
                    .enumerate()
                    .map(|(i, p)| i as f64 * f64::from(*p))
                    .sum();
                decision.score = Some(score as f32);
            }
            result.decisions.push(decision);
        }
        Some(result)
    }
}

// Centroid whitening weights, matching MediaPipe's `EmbeddingDecisionBackend`.
const BINARY_CENTROID_WHITENING_WEIGHT: f32 = 0.50;
const MULTI_OPTION_CENTROID_WHITENING_WEIGHT: f32 = 0.85;
const MIN_WHITENED_NORM_SQ: f64 = 1e-24;

/// `base::TrimWhitespaceASCII(text, TRIM_ALL).empty()`.
fn is_blank(text: &str) -> bool {
    chromium_base::strings::trim_ascii_whitespace(text).is_empty()
}

/// Formats an option label as words, such as "share_link" to "share link".
fn format_label(label: &str) -> String {
    // Known limit, as in the C++: this label formatting is a naive heuristic.
    let bytes = label.as_bytes();
    let formatted: Vec<u8> = bytes
        .iter()
        .enumerate()
        .map(|(i, &byte)| {
            let between_letters = byte == b'-'
                && i > 0
                && i + 1 < bytes.len()
                && bytes[i - 1].is_ascii_alphabetic()
                && bytes[i + 1].is_ascii_alphabetic();
            if byte == b'_' || between_letters {
                b' '
            } else {
                byte
            }
        })
        .collect();
    // Only ASCII bytes were replaced by ASCII spaces, so the text is still UTF-8.
    String::from_utf8(formatted).unwrap_or_else(|_| label.to_owned())
}

#[cfg(test)]
mod tests;
