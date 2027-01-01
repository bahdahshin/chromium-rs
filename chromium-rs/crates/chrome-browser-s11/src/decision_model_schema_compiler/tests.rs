// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::mojom::{AiDecisionModelOption, AiDecisionModelQuestion, AiDecisionModelQuestionType};
use super::*;

fn make_question(
    id: &str,
    question_type: AiDecisionModelQuestionType,
    labels: &[&str],
) -> AiDecisionModelQuestion {
    AiDecisionModelQuestion {
        id: id.to_owned(),
        prompt: format!("Prompt for {id}"),
        r#type: question_type,
        options: labels
            .iter()
            .map(|label| AiDecisionModelOption {
                label: (*label).to_owned(),
                description: None,
            })
            .collect(),
    }
}

fn labels(question: &CompiledQuestion) -> Vec<&str> {
    question
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect()
}

fn unit_embedding(values: Vec<f32>) -> Embedding {
    let normalized = Embedding::normalize(values).expect("a non-zero vector");
    Embedding::new(normalized)
}

fn is_close(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() <= 1e-5
}

fn numbered_labels(count: usize) -> Vec<String> {
    (0..count).map(|i| i.to_string()).collect()
}

fn question_with_labels(
    id: &str,
    question_type: AiDecisionModelQuestionType,
    labels: &[String],
) -> AiDecisionModelQuestion {
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    make_question(id, question_type, &refs)
}

#[test]
fn compiles_each_question_type() {
    let max_levels = numbered_labels(DecisionModelSchemaCompiler::MAX_SCORE_LEVELS);
    let schema = DecisionModelSchemaCompiler::compile(&[
        make_question("b", AiDecisionModelQuestionType::Boolean, &[]),
        make_question("c", AiDecisionModelQuestionType::Choice, &["x", "y"]),
        make_question(
            "s3",
            AiDecisionModelQuestionType::Score,
            &["low", "mid", "high"],
        ),
        question_with_labels("s_max", AiDecisionModelQuestionType::Score, &max_levels),
    ])
    .expect("valid schema");
    assert_eq!(schema.questions.len(), 4);
    assert_eq!(labels(&schema.questions[0]), vec!["true", "false"]);
    assert_eq!(labels(&schema.questions[1]), vec!["x", "y"]);
    assert_eq!(labels(&schema.questions[2]), vec!["low", "mid", "high"]);
    assert_eq!(
        schema.questions[3].options.len(),
        DecisionModelSchemaCompiler::MAX_SCORE_LEVELS
    );
}

#[test]
fn rejects_invalid_schemas() {
    let is_err = |questions: &[AiDecisionModelQuestion]| {
        DecisionModelSchemaCompiler::compile(questions).is_err()
    };
    assert!(is_err(&[]));

    let too_many: Vec<AiDecisionModelQuestion> = (0..=DecisionModelSchemaCompiler::MAX_QUESTIONS)
        .map(|i| make_question(&format!("q{i}"), AiDecisionModelQuestionType::Boolean, &[]))
        .collect();
    assert!(is_err(&too_many));

    assert!(is_err(&[
        make_question("q", AiDecisionModelQuestionType::Boolean, &[]),
        make_question("q", AiDecisionModelQuestionType::Boolean, &[]),
    ]));

    assert!(is_err(&[make_question(
        "  ",
        AiDecisionModelQuestionType::Boolean,
        &[]
    )]));
    let mut blank_prompt = make_question("q", AiDecisionModelQuestionType::Boolean, &[]);
    blank_prompt.prompt = " \t ".to_owned();
    assert!(is_err(&[blank_prompt]));
    assert!(is_err(&[make_question(
        "b",
        AiDecisionModelQuestionType::Boolean,
        &["true"]
    )]));
    assert!(is_err(&[make_question(
        "c",
        AiDecisionModelQuestionType::Choice,
        &[]
    )]));
    assert!(is_err(&[make_question(
        "c",
        AiDecisionModelQuestionType::Choice,
        &["only_one"]
    )]));
    assert!(is_err(&[make_question(
        "c",
        AiDecisionModelQuestionType::Choice,
        &["a", " "]
    )]));
    assert!(is_err(&[make_question(
        "c",
        AiDecisionModelQuestionType::Choice,
        &["a", "a"]
    )]));

    let too_many_options = numbered_labels(DecisionModelSchemaCompiler::MAX_CHOICE_OPTIONS + 1);
    assert!(is_err(&[question_with_labels(
        "c",
        AiDecisionModelQuestionType::Choice,
        &too_many_options
    )]));

    assert!(is_err(&[make_question(
        "s",
        AiDecisionModelQuestionType::Score,
        &[]
    )]));
    assert!(is_err(&[make_question(
        "s",
        AiDecisionModelQuestionType::Score,
        &["only_one"]
    )]));

    let too_many_levels = numbered_labels(DecisionModelSchemaCompiler::MAX_SCORE_LEVELS + 1);
    assert!(is_err(&[question_with_labels(
        "s",
        AiDecisionModelQuestionType::Score,
        &too_many_levels
    )]));
}

#[test]
fn allows_surrounding_whitespace() {
    let mut question = make_question(" q ", AiDecisionModelQuestionType::Choice, &[" a\nb ", "c"]);
    question.prompt = "line 1\nline 2".to_owned();
    question.options[0].description = Some("desc 1\ndesc 2".to_owned());
    assert!(DecisionModelSchemaCompiler::compile(&[question]).is_ok());
}

#[test]
fn builds_option_and_query_passages() {
    let mut choice = make_question(
        "c",
        AiDecisionModelQuestionType::Choice,
        &["bug", "share_link", "one-time", "-2"],
    );
    choice.options[0].description = Some("Product crash or defect".to_owned());

    let mut score = make_question(
        "s",
        AiDecisionModelQuestionType::Score,
        &["low", "mid_tier", "high"],
    );
    score.options[0].description = Some("Minimal impact".to_owned());
    score.options[2].description = Some("Critical outage".to_owned());

    let schema = DecisionModelSchemaCompiler::compile(&[
        make_question("b", AiDecisionModelQuestionType::Boolean, &[]),
        choice,
        score,
    ])
    .expect("valid schema");

    let passage = |q: usize, o: usize| {
        DecisionModelSchemaCompiler::build_option_embedding_passage(&schema, q, o)
    };
    assert_eq!(
        passage(0, 0),
        "title: true | text: Question: Prompt for b - true, yes, affirmative."
    );
    assert_eq!(
        passage(0, 1),
        "title: false | text: Question: Prompt for b - No, false, none, not applicable, unrelated."
    );
    assert_eq!(
        passage(1, 0),
        "title: bug | text: Question: Prompt for c - Product crash or defect"
    );
    assert_eq!(
        passage(1, 1),
        "title: share link | text: Question: Prompt for c - share link"
    );
    assert_eq!(
        passage(1, 2),
        "title: one time | text: Question: Prompt for c - one time"
    );
    assert_eq!(
        passage(1, 3),
        "title: -2 | text: Question: Prompt for c - -2"
    );
    assert_eq!(
        passage(2, 0),
        "title: Level 0 | text: Question: Prompt for s - Minimal impact"
    );
    assert_eq!(
        passage(2, 1),
        "title: Level 1 | text: Question: Prompt for s - mid tier"
    );
    assert_eq!(
        passage(2, 2),
        "title: Level 2 | text: Question: Prompt for s - Critical outage"
    );

    assert_eq!(
        DecisionModelSchemaCompiler::build_input_embedding_passage("Checkout crashes"),
        "task: classification | query: Checkout crashes"
    );
}

#[test]
fn score_question_embeddings() {
    let opt0 = unit_embedding(vec![1.0, 1.0, 0.0]);
    let opt1 = unit_embedding(vec![1.0, -1.0, 0.0]);
    let query = unit_embedding(vec![1.0, 0.8, 0.0]);
    let weights = DecisionModelSchemaCompiler::score_question_embeddings(
        &query,
        &[opt0.clone(), opt1.clone()],
        DecisionModelSchemaCompiler::DEFAULT_EMBEDDING_TEMPERATURE,
    );
    assert_eq!(weights.len(), 2);
    assert!(weights[0] > weights[1] * 20.0);

    // Centroid whitening keeps the margin when the options share a component.
    let shared0 = unit_embedding(vec![10.0, 1.0, 0.0]);
    let shared1 = unit_embedding(vec![10.0, 0.0, 1.0]);
    let shared2 = unit_embedding(vec![10.0, -1.0, 0.0]);
    let whitened = DecisionModelSchemaCompiler::score_question_embeddings(
        &unit_embedding(vec![1.0, 1.0, 0.0]),
        &[shared0, shared1, shared2],
        DecisionModelSchemaCompiler::DEFAULT_EMBEDDING_TEMPERATURE,
    );
    assert_eq!(whitened.len(), 3);
    assert!(whitened[0] > whitened[1] * 10.0);
    assert!(whitened[1] > whitened[2] * 10.0);

    // No options, mismatched dimensions or an invalid temperature give nothing.
    let d = DecisionModelSchemaCompiler::DEFAULT_EMBEDDING_TEMPERATURE;
    assert!(DecisionModelSchemaCompiler::score_question_embeddings(&query, &[], d).is_empty());
    assert!(DecisionModelSchemaCompiler::score_question_embeddings(
        &query,
        &[
            unit_embedding(vec![1.0, 0.0]),
            unit_embedding(vec![0.0, 1.0])
        ],
        d
    )
    .is_empty());
    assert!(
        DecisionModelSchemaCompiler::score_question_embeddings(&query, &[opt0, opt1], 0.0)
            .is_empty()
    );
}

#[test]
fn decode_result_scores_by_zero_based_position() {
    let schema = DecisionModelSchemaCompiler::compile(&[
        make_question("b", AiDecisionModelQuestionType::Boolean, &[]),
        make_question(
            "numeric",
            AiDecisionModelQuestionType::Score,
            &["0", "5", "10"],
        ),
        make_question(
            "words",
            AiDecisionModelQuestionType::Score,
            &["low", "mid", "high"],
        ),
        make_question(
            "mixed",
            AiDecisionModelQuestionType::Score,
            &["1", "2", "3+"],
        ),
    ])
    .expect("valid schema");

    let result = DecisionModelSchemaCompiler::decode_result(
        &schema,
        &[
            vec![0.2, 0.6],
            vec![0.0, 0.5, 0.5],
            vec![0.0, 0.5, 0.5],
            vec![0.0, 0.0, 1.0],
        ],
    )
    .expect("a result");
    assert_eq!(result.decisions.len(), 4);

    assert_eq!(result.decisions[0].top_label, "false");
    assert!(is_close(result.decisions[0].confidence, 0.75));
    assert_eq!(result.decisions[0].probabilities.len(), 2);
    assert_eq!(result.decisions[0].probabilities[0].label, "true");
    assert!(is_close(
        result.decisions[0].probabilities[0].probability,
        0.25
    ));
    assert_eq!(result.decisions[0].score, None);

    // Score questions use 0-based level indices, whatever the labels are.
    assert!(is_close(result.decisions[1].score.expect("score"), 1.5));
    assert!(is_close(result.decisions[2].score.expect("score"), 1.5));
    assert!(is_close(result.decisions[3].score.expect("score"), 2.0));

    // Negative and non-finite weights count as zero.
    let clamped = DecisionModelSchemaCompiler::decode_result(
        &schema,
        &[
            vec![-1.0, 2.0],
            vec![f32::NAN, -5.0, 4.0],
            vec![2.0, f32::INFINITY, -1.0],
            vec![-f32::INFINITY, 3.0, -1.0],
        ],
    )
    .expect("a result");
    assert_eq!(clamped.decisions[0].top_label, "false");
    assert!(is_close(clamped.decisions[0].confidence, 1.0));
    assert!(is_close(clamped.decisions[1].score.expect("score"), 2.0));
    assert!(is_close(clamped.decisions[2].score.expect("score"), 0.0));
    assert!(is_close(clamped.decisions[3].score.expect("score"), 1.0));

    // All-zero weights give a uniform distribution.
    let uniform = DecisionModelSchemaCompiler::decode_result(
        &schema,
        &[
            vec![0.0, 0.0],
            vec![0.0, 0.0, 0.0],
            vec![0.0, 0.0, 0.0],
            vec![0.0, 0.0, 0.0],
        ],
    )
    .expect("a result");
    assert!(is_close(uniform.decisions[0].confidence, 0.5));
    assert!(is_close(uniform.decisions[1].score.expect("score"), 1.0));

    // A shape that does not match the schema gives nothing.
    assert_eq!(
        DecisionModelSchemaCompiler::decode_result(&schema, &[vec![1.0]]),
        None
    );
}
