// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/keyword_search_term_util.{h,cc}`.
//!
//! The C++ reads the global `base::FeatureList`, the local time zone and
//! `base::Time::Now()`. Here the feature list, the time zone and the current
//! time are arguments. `NormalizeTerm` takes the ICU lower-casing as a
//! [`TextServices`] argument.

use std::cmp::Ordering;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use components_history_s1::features::{
    REPEATABLE_QUERIES_IGNORE_DUPLICATE_VISITS, REPEATABLE_QUERIES_MAX_AGE_DAYS,
    REPEATABLE_QUERIES_MIN_VISIT_COUNT,
};
use components_history_s2::keyword_search_term::{
    KeywordSearchTermVisit, KeywordSearchTermVisitEnumerator, KeywordSearchTermVisitList,
};
use components_segmentation_platform_s5::history::core::browser::segment_scorer::LocalTimeZone;
use third_party_api::icu::TextServices;

/// `history::SearchTermRankingPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchTermRankingPolicy {
    /// From the most recent to the least recent.
    Recency,
    /// By descending frecency score calculated by [`get_frecency_score`].
    Frecency,
}

/// `kAutocompleteDuplicateVisitIntervalThreshold`: `base::Minutes(5)`.
pub const AUTOCOMPLETE_DUPLICATE_VISIT_INTERVAL_THRESHOLD: TimeDelta = TimeDelta::from_minutes(5);

/// `IsSameSearchTerm`: the two visits have the same normalized term.
fn is_same_search_term(lhs: &KeywordSearchTermVisit, rhs: &KeywordSearchTermVisit) -> bool {
    lhs.normalized_term == rhs.normalized_term
}

/// `IsDuplicativeVisitToSearchTerm`. Called with identical search terms only.
fn is_duplicative_visit_to_search_term(
    lhs: &KeywordSearchTermVisit,
    rhs: &KeywordSearchTermVisit,
) -> bool {
    debug_assert!(is_same_search_term(lhs, rhs));
    lhs.last_visit_time - rhs.last_visit_time <= AUTOCOMPLETE_DUPLICATE_VISIT_INTERVAL_THRESHOLD
}

/// `GetMostVisitedFrecencyScore`: the score of one day's visits. Recent days
/// count more. The boost goes from 3x today to 1x at the end of the curve.
fn get_most_visited_frecency_score(visit_count: i32, day: Time, now: Time) -> f64 {
    let day_score = 1.0 + f64::from(visit_count).ln();
    // `InDays()` truncates towards zero, as `TimeDelta::in_days` does.
    let days_ago = (now - day).in_days() as f64;
    let recency_boost = 1.0 + (2.0 * (1.0 / (1.0 + days_ago / 7.0)));
    recency_boost * day_score
}

/// `GetFrecencyScore`: `(frequency ^ 1.15) * decay / (recency + decay)`, with a
/// decay unit of 60 seconds.
pub fn get_frecency_score(visit_count: i32, visit_time: Time, now: Time) -> f64 {
    // The number of seconds until the recency component decays by half.
    let recency_decay_unit = TimeDelta::from_secs(60);
    // The factor by which the frequency component is exponentiated.
    const FREQUENCY_EXPONENT: f64 = 1.15;

    // `TimeDelta / TimeDelta` is `ToDouble() / a.ToDouble()`, the two counts of
    // microseconds as doubles. The same division is done here, so that the
    // rounding is the same as in C++.
    let recency_decayed = recency_decay_unit.in_micros() as f64
        / ((now - visit_time) + recency_decay_unit).in_micros() as f64;
    let frequency_powered = f64::from(visit_count).powf(FREQUENCY_EXPONENT);
    frequency_powered * recency_decayed
}

/// `VisitTimeToTimeslot`: the local midnight of the visit day.
fn visit_time_to_timeslot(visit_time: Time, time_zone: &dyn LocalTimeZone) -> Time {
    time_zone.local_midnight(visit_time)
}

/// `IsInSameTimeslot`. Called with identical search terms only.
fn is_in_same_timeslot(
    lhs: &KeywordSearchTermVisit,
    rhs: &KeywordSearchTermVisit,
    time_zone: &dyn LocalTimeZone,
) -> bool {
    debug_assert!(is_same_search_term(lhs, rhs));
    visit_time_to_timeslot(lhs.last_visit_time, time_zone)
        == visit_time_to_timeslot(rhs.last_visit_time, time_zone)
}

/// `AutocompleteSearchTermHelper`: aggregates the visits of the enumerator
/// into unique search terms, with the visit counts added up.
#[derive(Default)]
struct AutocompleteSearchTermHelper {
    /// The last seen search term.
    last_search_term: Option<Box<KeywordSearchTermVisit>>,
}

impl AutocompleteSearchTermHelper {
    /// `GetNextUniqueSearchTermFromEnumerator`.
    fn get_next_unique_search_term_from_enumerator(
        &mut self,
        enumerator: &mut KeywordSearchTermVisitEnumerator,
    ) -> Option<Box<KeywordSearchTermVisit>> {
        // `next_visit` acts as the fast pointer and `last_search_term` acts as
        // the slow pointer aggregating the search term visit counts.
        while let Some(mut next_visit) = enumerator.get_next_visit() {
            match self.last_search_term.take() {
                Some(last) if is_same_search_term(&next_visit, &last) => {
                    // Ignore duplicative visits.
                    if is_duplicative_visit_to_search_term(&next_visit, &last) {
                        self.last_search_term = Some(last);
                        continue;
                    }
                    // Encountered the same search term: move forward and add up
                    // the visit count.
                    next_visit.visit_count += last.visit_count;
                    self.last_search_term = Some(next_visit);
                }
                Some(last) => {
                    // Encountered a new search term: return the old one.
                    self.last_search_term = Some(next_visit);
                    return Some(last);
                }
                None => {
                    // Encountered the first search term.
                    self.last_search_term = Some(next_visit);
                }
            }
        }
        self.last_search_term.take()
    }
}

/// `GetAutocompleteSearchTermsFromEnumerator`. Fills `search_terms` with the
/// top `count` search terms, by descending recency or frecency score. `now` is
/// `base::Time::Now()`.
pub fn get_autocomplete_search_terms_from_enumerator(
    enumerator: &mut KeywordSearchTermVisitEnumerator,
    count: usize,
    ranking_policy: SearchTermRankingPolicy,
    now: Time,
    search_terms: &mut KeywordSearchTermVisitList,
) {
    let mut helper = AutocompleteSearchTermHelper::default();
    while let Some(mut search_term) = helper.get_next_unique_search_term_from_enumerator(enumerator)
    {
        if ranking_policy == SearchTermRankingPolicy::Frecency {
            search_term.score = Some(get_frecency_score(
                search_term.visit_count,
                search_term.last_visit_time,
                now,
            ));
        }
        search_terms.push(search_term);
    }

    // Keep the top `count` search terms in descending recency or frecency
    // scores. A full sort then a truncation gives the same first elements as
    // `std::ranges::partial_sort`, apart from the order of equal elements.
    sort_and_truncate(search_terms, count, |a, b| {
        if ranking_policy == SearchTermRankingPolicy::Frecency {
            score_order(a.score, b.score)
        } else {
            b.last_visit_time.cmp(&a.last_visit_time)
        }
    });
}

/// Orders two optional scores so that the higher score comes first. An absent
/// score counts as the lowest one. `NaN` values are ordered after the others.
fn score_order(a: Option<f64>, b: Option<f64>) -> Ordering {
    let key = |s: Option<f64>| s.unwrap_or(f64::NEG_INFINITY);
    key(b).total_cmp(&key(a))
}

/// Sorts `items` by `compare` and keeps the first `count` of them.
fn sort_and_truncate<T>(items: &mut Vec<T>, count: usize, compare: impl FnMut(&T, &T) -> Ordering) {
    let num = items.len().min(count);
    items.sort_by(compare);
    items.truncate(num);
}

/// `MostRepeatedSearchTermHelper`: aggregates the visits of the enumerator
/// into unique search terms, with the visit counts and the score of each day.
#[derive(Default)]
struct MostRepeatedSearchTermHelper {
    /// The last seen search term.
    last_search_term: Option<Box<KeywordSearchTermVisit>>,
}

impl MostRepeatedSearchTermHelper {
    /// `GetNextUniqueSearchTermFromEnumerator`.
    fn get_next_unique_search_term_from_enumerator(
        &mut self,
        enumerator: &mut KeywordSearchTermVisitEnumerator,
        ignore_duplicative_visits: bool,
        time_zone: &dyn LocalTimeZone,
        now: Time,
    ) -> Option<Box<KeywordSearchTermVisit>> {
        // `next_visit` acts as the fast pointer and `last_search_term` acts as
        // the slow pointer accumulating the search term score across visits.
        while let Some(mut next_visit) = enumerator.get_next_visit() {
            let is_same_term = self
                .last_search_term
                .as_ref()
                .is_some_and(|last| is_same_search_term(&next_visit, last));
            match self.last_search_term.take() {
                Some(last)
                    if is_same_term && is_in_same_timeslot(&next_visit, &last, time_zone) =>
                {
                    // Ignore duplicative visits, if applicable.
                    if ignore_duplicative_visits
                        && is_duplicative_visit_to_search_term(&next_visit, &last)
                    {
                        self.last_search_term = Some(last);
                        continue;
                    }
                    // Same timeslot for the same search term: add up the visit
                    // count in the timeslot and carry over the score.
                    let score = last.score.unwrap_or(0.0);
                    next_visit.visit_count += last.visit_count;
                    next_visit.score = Some(next_visit.score.unwrap_or(0.0) + score);
                    self.last_search_term = Some(next_visit);
                }
                Some(last) if is_same_term => {
                    // Ignore duplicative visits, if applicable.
                    if ignore_duplicative_visits
                        && is_duplicative_visit_to_search_term(&next_visit, &last)
                    {
                        self.last_search_term = Some(last);
                        continue;
                    }
                    // A new timeslot for the same search term: the score of the
                    // last timeslot is added, and the new visit starts a new
                    // count.
                    let score = last.score.unwrap_or(0.0)
                        + get_most_visited_frecency_score(
                            last.visit_count,
                            visit_time_to_timeslot(last.last_visit_time, time_zone),
                            now,
                        );
                    next_visit.score = Some(score);
                    self.last_search_term = Some(next_visit);
                }
                Some(mut last) => {
                    // A new search term: add the score of the last timeslot,
                    // move forward and return the old search term.
                    let score = last.score.unwrap_or(0.0)
                        + get_most_visited_frecency_score(
                            last.visit_count,
                            visit_time_to_timeslot(last.last_visit_time, time_zone),
                            now,
                        );
                    last.score = Some(score);
                    self.last_search_term = Some(next_visit);
                    return Some(last);
                }
                None => {
                    // The first search term.
                    self.last_search_term = Some(next_visit);
                }
            }
        }

        // `last_search_term` has a value: add the score of its last timeslot.
        if let Some(last) = self.last_search_term.as_mut() {
            let score = last.score.unwrap_or(0.0)
                + get_most_visited_frecency_score(
                    last.visit_count,
                    visit_time_to_timeslot(last.last_visit_time, time_zone),
                    now,
                );
            last.score = Some(score);
        }
        self.last_search_term.take()
    }
}

/// `GetMostRepeatedSearchTermsFromEnumerator`. Fills `search_terms` with the
/// top `count` search terms by descending frecency score, leaving out the
/// searches that were not repeated recently or often enough. The feature
/// parameters come from `features`.
pub fn get_most_repeated_search_terms_from_enumerator(
    enumerator: &mut KeywordSearchTermVisitEnumerator,
    count: usize,
    features: &FeatureList,
    time_zone: &dyn LocalTimeZone,
    now: Time,
    search_terms: &mut KeywordSearchTermVisitList,
) {
    let ignore_duplicative_visits = REPEATABLE_QUERIES_IGNORE_DUPLICATE_VISITS.get(features);
    let max_age_days = REPEATABLE_QUERIES_MAX_AGE_DAYS.get(features);
    let min_visit_count = REPEATABLE_QUERIES_MIN_VISIT_COUNT.get(features);

    let mut helper = MostRepeatedSearchTermHelper::default();
    while let Some(search_term) = helper.get_next_unique_search_term_from_enumerator(
        enumerator,
        ignore_duplicative_visits,
        time_zone,
        now,
    ) {
        // Exclude searches that have not been repeated in some time.
        if now - search_term.last_visit_time > TimeDelta::from_days(i64::from(max_age_days)) {
            continue;
        }
        // Exclude searches that have not been repeated enough times.
        if search_term.visit_count < min_visit_count {
            continue;
        }
        search_terms.push(search_term);
    }

    // Keep the top `count` search terms in descending frecency scores.
    sort_and_truncate(search_terms, count, |a, b| score_order(a.score, b.score));
}

/// `NormalizeTerm`: the term with runs of whitespace collapsed and trimmed,
/// then lower-cased with ICU.
pub fn normalize_term(term: &[u16], icu: &dyn TextServices) -> Vec<u16> {
    icu.to_lower(&collapse_whitespace(term, false))
}

/// `base::IsUnicodeWhitespace`: the characters of `base::kWhitespaceUTF16`.
fn is_unicode_whitespace(c: u16) -> bool {
    matches!(
        c,
        0x09..=0x0D
            | 0x20
            | 0x85
            | 0xA0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

/// `base::CollapseWhitespace(text, trim_sequences_with_line_breaks)`. Each run
/// of whitespace becomes one space. Leading and trailing whitespace is removed.
/// With `trim_sequences_with_line_breaks`, a run that holds a line break is
/// removed entirely.
pub fn collapse_whitespace(text: &[u16], trim_sequences_with_line_breaks: bool) -> Vec<u16> {
    const LF: u16 = b'\n' as u16;
    const CR: u16 = b'\r' as u16;
    const SPACE: u16 = b' ' as u16;

    let mut result: Vec<u16> = Vec::with_capacity(text.len());
    // Pretend that we are already in a trimmed whitespace sequence, so that
    // leading whitespace is trimmed.
    let mut in_whitespace = true;
    let mut already_trimmed = true;

    for &c in text {
        if is_unicode_whitespace(c) {
            if !in_whitespace {
                // Reduce each whitespace sequence to a single space.
                in_whitespace = true;
                result.push(SPACE);
            }
            if trim_sequences_with_line_breaks && !already_trimmed && (c == LF || c == CR) {
                // A sequence that contains CR or LF is removed entirely.
                already_trimmed = true;
                result.pop();
            }
        } else {
            // Non-whitespace characters are copied straight across.
            in_whitespace = false;
            already_trimmed = false;
            result.push(c);
        }
    }

    if in_whitespace && !already_trimmed {
        // Trailing whitespace is removed.
        result.pop();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// `base::CollapseWhitespace` with no line break trimming: runs of
    /// whitespace become one space, and the ends are trimmed.
    #[test]
    fn collapse_whitespace_reduces_runs_and_trims_the_ends() {
        assert_eq!(
            collapse_whitespace(&utf16("  a \t b  "), false),
            utf16("a b")
        );
        assert_eq!(collapse_whitespace(&utf16("a \n b"), false), utf16("a b"));
        assert_eq!(collapse_whitespace(&utf16(" \u{3000} "), false), utf16(""));
    }

    /// With line break trimming, a run that holds CR or LF is removed.
    #[test]
    fn collapse_whitespace_removes_runs_with_line_breaks_when_asked() {
        assert_eq!(collapse_whitespace(&utf16("a \n b"), true), utf16("ab"));
        assert_eq!(collapse_whitespace(&utf16("a b"), true), utf16("a b"));
    }

    /// The recency decay is 1 when the visit is now, and 0.5 when the decay
    /// unit (60 seconds) has passed.
    #[test]
    fn frecency_score_decays_with_the_recency_of_the_visit() {
        let now = Time::from_origin(TimeDelta::from_secs(1000));
        let same_time = Time::from_origin(TimeDelta::from_secs(1000));
        let a_minute_ago = Time::from_origin(TimeDelta::from_secs(940));
        assert_eq!(get_frecency_score(1, same_time, now), 1.0);
        assert_eq!(get_frecency_score(1, a_minute_ago, now), 0.5);
    }
}
