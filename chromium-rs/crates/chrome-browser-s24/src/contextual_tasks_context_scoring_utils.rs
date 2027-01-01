// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Scores of the tabs that are candidates for a contextual task, from static
//! content signals and from engagement signals.
//!
//! Port of `chrome/browser/contextual_tasks/contextual_tasks_context_scoring_utils.{h,cc}`.
//!
//! The arithmetic is the C++ arithmetic: the `ProbOr` and harmonic mean helpers
//! work on `f32`, the scores that they return are stored as `f64`, and the
//! lexical score is an `f32`, as the C++ variables are.
//!
//! The `WebContents` of [`TabSignals`] is a weak pointer, `base::WeakPtr<content::WebContents>`,
//! so the type of the web contents is a parameter `W`. The scores do not use it.
//! Passage texts are `String`: the C++ passage texts are the text that the
//! page extraction gives, and the scores do not read them.

use std::rc::Weak;

use chromium_base::time::TimeDelta;

/// `ScoredPassage`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScoredPassage {
    /// `score`.
    pub score: f32,
    /// `text`.
    pub text: String,
}

/// `TabSimilarityScores`: for debugging and logging.
#[derive(Debug, Clone, PartialEq)]
pub struct TabSimilarityScores {
    /// `best`.
    pub best: ScoredPassage,
    /// `worst`: starts at a score of 1.0.
    pub worst: ScoredPassage,
}

impl Default for TabSimilarityScores {
    fn default() -> Self {
        Self {
            best: ScoredPassage::default(),
            worst: ScoredPassage {
                score: 1.0,
                text: String::new(),
            },
        }
    }
}

/// `QueryStateSignals`.
#[derive(Debug, Default)]
pub struct QueryStateSignals {
    /// `query_word_count`.
    pub query_word_count: i32,
    /// `query_active_tab_title_similarity`.
    pub query_active_tab_title_similarity: f32,
    /// `query_active_tab_passage_similarities`.
    pub query_active_tab_passage_similarities: Vec<ScoredPassage>,
    /// `query_embedding`: multi-turn embeddings.
    pub query_embedding: Vec<f32>,
    /// `conversation_thread_queries_embeddings`.
    pub conversation_thread_queries_embeddings: Vec<Vec<f32>>,
    /// `conversation_thread_titles_embeddings`.
    pub conversation_thread_titles_embeddings: Vec<Vec<f32>>,
    /// `context_tab_title_embedding`.
    pub context_tab_title_embedding: Vec<f32>,
    /// `context_tab_passages_embeddings`.
    pub context_tab_passages_embeddings: Vec<Vec<f32>>,
}

/// `TabSignals`. `W` is the type of the web contents of the candidate tab.
#[derive(Debug)]
pub struct TabSignals<W: ?Sized> {
    /// `web_contents`: a weak pointer. `None` is the null pointer.
    pub web_contents: Option<Weak<W>>,
    /// `embedding_score`.
    pub embedding_score: Option<f32>,
    /// `num_query_title_matching_words`: lexical signals.
    pub num_query_title_matching_words: i32,
    /// `query_candidate_tab_title_similarity`.
    pub query_candidate_tab_title_similarity: f32,
    /// `query_candidate_tab_passage_similarities`.
    pub query_candidate_tab_passage_similarities: Vec<ScoredPassage>,
    /// `similarity_scores`: for debugging and logging.
    pub similarity_scores: Option<TabSimilarityScores>,
    /// `active_title_candidate_title_similarity`.
    pub active_title_candidate_title_similarity: f32,
    /// `duration_since_last_active`: engagement signals.
    pub duration_since_last_active: Option<TimeDelta>,
    /// `duration_of_last_visit`.
    pub duration_of_last_visit: Option<TimeDelta>,
    /// `candidate_title_embedding`: multi-turn embeddings.
    pub candidate_title_embedding: Vec<f32>,
    /// `candidate_passages_embeddings`.
    pub candidate_passages_embeddings: Vec<Vec<f32>>,
}

impl<W: ?Sized> Default for TabSignals<W> {
    fn default() -> Self {
        Self {
            web_contents: None,
            embedding_score: None,
            num_query_title_matching_words: 0,
            query_candidate_tab_title_similarity: 0.0,
            query_candidate_tab_passage_similarities: Vec::new(),
            similarity_scores: None,
            active_title_candidate_title_similarity: 0.0,
            duration_since_last_active: None,
            duration_of_last_visit: None,
            candidate_title_embedding: Vec::new(),
            candidate_passages_embeddings: Vec::new(),
        }
    }
}

/// `ProbOr`: the probability that at least one of two independent events
/// happens.
fn prob_or(score1: f32, score2: f32) -> f32 {
    1.0 - (1.0 - score1) * (1.0 - score2)
}

/// `HarmonicMean`: 0 when both scores are 0.
fn harmonic_mean(score1: f32, score2: f32) -> f32 {
    let denominator = score1 + score2;
    if denominator == 0.0 {
        return 0.0;
    }
    (2.0 * score1 * score2) / denominator
}

/// `ComputeContentScore`: always has a value.
fn compute_content_score<W: ?Sized>(signals: &TabSignals<W>) -> Option<f64> {
    let mut score: Option<f64> = None;
    if let Some(embedding_score) = signals.embedding_score {
        score = Some(f64::from(prob_or(
            score.unwrap_or(0.0) as f32,
            embedding_score,
        )));
    }
    // Monotonically increasing; Always < 1.
    // 0 matches = 0 score; 1 match = 0.57; 2 matches = 0.81 and so on.
    let lexical_match_score =
        (1.0 - (-0.85 * f64::from(signals.num_query_title_matching_words)).exp()) as f32;
    score = Some(f64::from(prob_or(
        score.unwrap_or(0.0) as f32,
        lexical_match_score,
    )));
    score
}

/// `ComputeEngagementScore`: `None` unless both durations are set.
fn compute_engagement_score<W: ?Sized>(signals: &TabSignals<W>) -> Option<f64> {
    let since_last_active = signals.duration_since_last_active?;
    let last_visit = signals.duration_of_last_visit?;
    // The C++ divides the int64 seconds by 180 as integers.
    let recency_score = 0.7_f64.powf((since_last_active.in_secs() / 180) as f64);
    let duration_score = 1.0 - 0.3_f64.powf(last_visit.in_secs() as f64 / 5.0);
    Some(f64::from(harmonic_mean(
        recency_score as f32,
        duration_score as f32,
    )))
}

/// `GetScoreWithStaticSignals`: the content score.
pub fn get_score_with_static_signals<W: ?Sized>(signals: &TabSignals<W>) -> f64 {
    compute_content_score(signals).unwrap_or(0.0)
}

/// `GetScoreWithAllSignals`: the content score and the engagement score, combined.
pub fn get_score_with_all_signals<W: ?Sized>(signals: &TabSignals<W>) -> f64 {
    let score_based_on_static_signals = compute_content_score(signals);
    let score_based_on_engagement_signals = compute_engagement_score(signals);
    let mut score = 0.0_f64;
    if let Some(static_score) = score_based_on_static_signals {
        score = f64::from(prob_or(score as f32, static_score as f32));
    }
    if let Some(engagement_score) = score_based_on_engagement_signals {
        score = f64::from(prob_or(score as f32, engagement_score as f32));
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The type of the web contents in these tests: none is needed.
    type NoWebContents = ();

    fn signals() -> TabSignals<NoWebContents> {
        TabSignals::default()
    }

    fn near(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} is not within {tolerance} of {expected}"
        );
    }

    #[test]
    fn empty_signals_score_zero() {
        assert_eq!(get_score_with_all_signals(&signals()), 0.0);
    }

    #[test]
    fn only_the_embedding_signal_is_available() {
        let mut s = signals();
        s.embedding_score = Some(0.5);
        assert_eq!(get_score_with_static_signals(&s), 0.5);
        assert_eq!(get_score_with_all_signals(&s), 0.5);
    }

    #[test]
    fn engagement_signals_need_both_durations() {
        let mut s = signals();
        s.duration_since_last_active = Some(TimeDelta::from_secs(0));
        assert_eq!(get_score_with_all_signals(&s), 0.0);
        s.duration_since_last_active = None;
        s.duration_of_last_visit = Some(TimeDelta::from_secs(100));
        assert_eq!(get_score_with_all_signals(&s), 0.0);
    }

    #[test]
    fn only_the_engagement_signals_are_available() {
        let mut s = signals();
        s.duration_since_last_active = Some(TimeDelta::from_secs(0));
        s.duration_of_last_visit = Some(TimeDelta::from_secs(100));
        near(get_score_with_all_signals(&s), 1.0, 0.001);
        s.duration_since_last_active = Some(TimeDelta::from_secs(180));
        near(get_score_with_all_signals(&s), 0.8235, 0.001);
        s.duration_of_last_visit = Some(TimeDelta::from_secs(5));
        near(get_score_with_all_signals(&s), 0.7, 0.001);
    }

    #[test]
    fn only_the_lexical_match_score_is_available() {
        let mut s = signals();
        s.num_query_title_matching_words = 0;
        assert_eq!(get_score_with_all_signals(&s), 0.0);
        s.num_query_title_matching_words = 1;
        near(get_score_with_all_signals(&s), 0.572, 0.001);
    }

    #[test]
    fn combined_scores() {
        let mut s = signals();
        s.embedding_score = Some(0.5);
        s.duration_since_last_active = Some(TimeDelta::from_secs(180));
        s.duration_of_last_visit = Some(TimeDelta::from_secs(5));
        near(get_score_with_all_signals(&s), 0.85, 0.001);
        near(get_score_with_static_signals(&s), 0.5, 0.001);
    }

    #[test]
    fn recency_score_is_a_step_function() {
        let mut s = signals();
        s.duration_of_last_visit = Some(TimeDelta::from_secs(100));
        s.duration_since_last_active = Some(TimeDelta::from_secs(179));
        near(get_score_with_all_signals(&s), 1.0, 0.001);
        s.duration_since_last_active = Some(TimeDelta::from_secs(359));
        near(get_score_with_all_signals(&s), 0.8235, 0.001);
    }

    #[test]
    fn helpers_follow_the_formulas() {
        assert_eq!(prob_or(0.0, 0.5), 0.5);
        near(f64::from(prob_or(0.5, 0.7)), 0.85, 0.0001);
        assert_eq!(harmonic_mean(0.0, 0.0), 0.0);
        near(f64::from(harmonic_mean(0.7, 1.0)), 0.8235, 0.0001);
    }

    #[test]
    fn default_similarity_scores_have_a_worst_of_one() {
        let scores = TabSimilarityScores::default();
        assert_eq!(scores.best.score, 0.0);
        assert_eq!(scores.worst.score, 1.0);
        assert!(scores.worst.text.is_empty());
    }

    #[test]
    fn a_weak_web_contents_is_optional() {
        let s = signals();
        assert!(s.web_contents.is_none());
    }
}
