// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/ai/echo_ai_decision_model.{h,cc}`.
//!
//! The `blink::mojom::AIDecisionModel` types are not in `chromium-mojom`, so
//! this file has stand-ins with the mojom names and fields.

/// `blink::mojom::AIDecisionModelQuestionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AIDecisionModelQuestionType {
    Boolean,
    Choice,
    Score,
}

/// `blink::mojom::AIDecisionModelOption`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AIDecisionModelOption {
    pub label: String,
}

/// `blink::mojom::AIDecisionModelQuestion`. `options` holds nullable pointers
/// in the mojom, so each entry is an `Option`.
#[derive(Clone, Debug, PartialEq)]
pub struct AIDecisionModelQuestion {
    pub id: String,
    pub r#type: AIDecisionModelQuestionType,
    pub options: Vec<Option<AIDecisionModelOption>>,
}

/// `blink::mojom::AIDecisionModelOptionProbability`: `New(label, probability)`.
#[derive(Clone, Debug, PartialEq)]
pub struct AIDecisionModelOptionProbability {
    pub label: String,
    pub probability: f32,
}

/// `blink::mojom::AIDecisionModelDecision`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AIDecisionModelDecision {
    pub question_id: String,
    pub top_label: String,
    pub confidence: f32,
    pub probabilities: Vec<AIDecisionModelOptionProbability>,
    pub score: f32,
}

/// `blink::mojom::AIDecisionModelResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AIDecisionModelResult {
    pub decisions: Vec<AIDecisionModelDecision>,
}

/// `blink::mojom::ModelStreamingResponseStatus`, the value used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelStreamingResponseStatus {
    ErrorInvalidRequest,
}

/// `blink::mojom::AIDecisionModelDecideError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AIDecisionModelDecideError {
    pub status: ModelStreamingResponseStatus,
    /// `quota_error_info`; this model never sets it.
    pub quota_error_info: Option<()>,
}

/// `blink::mojom::AIDecisionModel::DecideCallback`: the `base::expected`
/// result of `Decide`.
pub type DecideCallback =
    Box<dyn FnOnce(Result<Box<AIDecisionModelResult>, AIDecisionModelDecideError>)>;

/// `blink::mojom::AIDecisionModel`, the interface that this model implements.
pub trait AIDecisionModel {
    /// `Decide(input, callback)`.
    fn decide(&mut self, input: &str, callback: DecideCallback);
}

/// `content::EchoAIDecisionModel`: returns canned decisions for the questions
/// it was created with.
pub struct EchoAIDecisionModel {
    questions: Vec<Option<AIDecisionModelQuestion>>,
}

/// `GetLabels(question)`: the labels that a decision can pick from.
///
/// Boolean questions have `true` and `false`. Choice and score questions use
/// the label of each non-null option, in order.
fn get_labels(question: &AIDecisionModelQuestion) -> Vec<String> {
    match question.r#type {
        AIDecisionModelQuestionType::Boolean => vec!["true".to_owned(), "false".to_owned()],
        AIDecisionModelQuestionType::Choice | AIDecisionModelQuestionType::Score => question
            .options
            .iter()
            .filter_map(|option| option.as_ref().map(|option| option.label.clone()))
            .collect(),
    }
}

fn invalid_request() -> AIDecisionModelDecideError {
    AIDecisionModelDecideError {
        status: ModelStreamingResponseStatus::ErrorInvalidRequest,
        quota_error_info: None,
    }
}

impl EchoAIDecisionModel {
    /// `EchoAIDecisionModel(questions)`.
    pub fn new(questions: Vec<Option<AIDecisionModelQuestion>>) -> Self {
        Self { questions }
    }
}

impl AIDecisionModel for EchoAIDecisionModel {
    /// `Decide(input, callback)`.
    ///
    /// An empty input, or a question without labels, fails with
    /// `ErrorInvalidRequest`. A null question is skipped.
    fn decide(&mut self, input: &str, callback: DecideCallback) {
        if input.is_empty() {
            callback(Err(invalid_request()));
            return;
        }

        let mut result = AIDecisionModelResult::default();
        for question in &self.questions {
            let Some(question) = question else {
                continue;
            };
            let labels = get_labels(question);
            if labels.is_empty() {
                callback(Err(invalid_request()));
                return;
            }

            let mut decision = AIDecisionModelDecision {
                question_id: question.id.clone(),
                ..Default::default()
            };

            match question.r#type {
                AIDecisionModelQuestionType::Boolean => {
                    decision.top_label = "false".to_owned();
                    decision.confidence = 0.85;
                    decision
                        .probabilities
                        .push(AIDecisionModelOptionProbability {
                            label: "true".to_owned(),
                            probability: 0.15,
                        });
                    decision
                        .probabilities
                        .push(AIDecisionModelOptionProbability {
                            label: "false".to_owned(),
                            probability: 0.85,
                        });
                }
                AIDecisionModelQuestionType::Choice => {
                    let n = labels.len();
                    let top_prob: f32 = if n == 1 { 1.0 } else { 0.70 };
                    let rem_prob: f32 = if n > 1 {
                        (1.0 - top_prob) / (n - 1) as f32
                    } else {
                        0.0
                    };
                    decision.top_label = labels.first().cloned().unwrap_or_default();
                    decision.confidence = top_prob;
                    for (i, label) in labels.into_iter().enumerate() {
                        let probability = if i == 0 { top_prob } else { rem_prob };
                        decision
                            .probabilities
                            .push(AIDecisionModelOptionProbability { label, probability });
                    }
                }
                AIDecisionModelQuestionType::Score => {
                    let n = labels.len();
                    let top_prob: f32 = if n == 1 { 1.0 } else { 0.60 };
                    let rem_prob: f32 = if n > 1 {
                        (1.0 - top_prob) / (n - 1) as f32
                    } else {
                        0.0
                    };
                    decision.top_label = labels.last().cloned().unwrap_or_default();
                    decision.confidence = top_prob;

                    let mut score: f32 = 0.0;
                    for (i, label) in labels.into_iter().enumerate() {
                        let p = if i + 1 == n { top_prob } else { rem_prob };
                        score += i as f32 * p;
                        decision
                            .probabilities
                            .push(AIDecisionModelOptionProbability {
                                label,
                                probability: p,
                            });
                    }
                    decision.score = score;
                }
            }

            result.decisions.push(decision);
        }

        callback(Ok(Box::new(result)));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    fn option(label: &str) -> Option<AIDecisionModelOption> {
        Some(AIDecisionModelOption {
            label: label.to_owned(),
        })
    }

    fn question(
        id: &str,
        r#type: AIDecisionModelQuestionType,
        options: Vec<Option<AIDecisionModelOption>>,
    ) -> Option<AIDecisionModelQuestion> {
        Some(AIDecisionModelQuestion {
            id: id.to_owned(),
            r#type,
            options,
        })
    }

    fn decide(
        model: &mut EchoAIDecisionModel,
        input: &str,
    ) -> Result<AIDecisionModelResult, AIDecisionModelDecideError> {
        let slot = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        model.decide(
            input,
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result.map(|result| *result));
            }),
        );
        let taken = slot.borrow_mut().take();
        taken.unwrap_or(Err(invalid_request()))
    }

    fn assert_near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
    }

    #[test]
    fn boolean_question_has_fixed_probabilities() {
        let mut model = EchoAIDecisionModel::new(vec![question(
            "q",
            AIDecisionModelQuestionType::Boolean,
            vec![],
        )]);
        let result = decide(&mut model, "input").expect_ok_for_test();
        let decision = &result.decisions[0];
        assert_eq!(decision.question_id, "q");
        assert_eq!(decision.top_label, "false");
        assert_near(decision.confidence, 0.85);
        assert_eq!(decision.probabilities[0].label, "true");
        assert_near(decision.probabilities[0].probability, 0.15);
        assert_eq!(decision.probabilities[1].label, "false");
        assert_near(decision.probabilities[1].probability, 0.85);
    }

    #[test]
    fn choice_question_puts_0_7_on_the_first_label() {
        let mut model = EchoAIDecisionModel::new(vec![question(
            "c",
            AIDecisionModelQuestionType::Choice,
            vec![option("A"), option("B"), option("C")],
        )]);
        let result = decide(&mut model, "input").expect_ok_for_test();
        let decision = &result.decisions[0];
        assert_eq!(decision.top_label, "A");
        assert_near(decision.confidence, 0.70);
        assert_near(decision.probabilities[0].probability, 0.70);
        assert_near(decision.probabilities[1].probability, 0.15);
        assert_near(decision.probabilities[2].probability, 0.15);
        assert_eq!(decision.score, 0.0);
    }

    #[test]
    fn score_question_uses_the_last_label_and_a_weighted_score() {
        let mut model = EchoAIDecisionModel::new(vec![question(
            "s",
            AIDecisionModelQuestionType::Score,
            vec![option("L0"), option("L1"), option("L2")],
        )]);
        let result = decide(&mut model, "input").expect_ok_for_test();
        let decision = &result.decisions[0];
        assert_eq!(decision.top_label, "L2");
        assert_near(decision.confidence, 0.60);
        assert_near(decision.probabilities[0].probability, 0.20);
        assert_near(decision.probabilities[1].probability, 0.20);
        assert_near(decision.probabilities[2].probability, 0.60);
        assert_near(decision.score, 1.4);
    }

    #[test]
    fn single_choice_has_probability_one() {
        let mut model = EchoAIDecisionModel::new(vec![question(
            "one",
            AIDecisionModelQuestionType::Choice,
            vec![option("only")],
        )]);
        let result = decide(&mut model, "input").expect_ok_for_test();
        assert_near(result.decisions[0].confidence, 1.0);
        assert_near(result.decisions[0].probabilities[0].probability, 1.0);
    }

    #[test]
    fn empty_input_is_an_invalid_request() {
        let mut model = EchoAIDecisionModel::new(vec![]);
        assert_eq!(decide(&mut model, ""), Err(invalid_request()));
    }

    #[test]
    fn question_without_labels_is_an_invalid_request() {
        let mut model = EchoAIDecisionModel::new(vec![question(
            "empty",
            AIDecisionModelQuestionType::Choice,
            vec![None],
        )]);
        assert_eq!(decide(&mut model, "input"), Err(invalid_request()));
    }

    #[test]
    fn null_question_is_skipped() {
        let mut model = EchoAIDecisionModel::new(vec![
            None,
            question("b", AIDecisionModelQuestionType::Boolean, vec![]),
        ]);
        let result = decide(&mut model, "input").expect_ok_for_test();
        assert_eq!(result.decisions.len(), 1);
        assert_eq!(result.decisions[0].question_id, "b");
    }

    trait ExpectOkForTest<T> {
        fn expect_ok_for_test(self) -> T;
    }

    impl<T, E: std::fmt::Debug> ExpectOkForTest<T> for Result<T, E> {
        fn expect_ok_for_test(self) -> T {
            match self {
                Ok(value) => value,
                Err(error) => panic!("expected Ok, got {error:?}"),
            }
        }
    }
}
