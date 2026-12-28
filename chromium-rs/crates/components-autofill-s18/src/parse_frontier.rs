// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/form_parsing/parse_frontier.h`
//! and `.cc`: the forward dynamic-programming frontier that `AddressFieldParserNG`
//! advances across a form.

use std::collections::BTreeMap;

use components_autofill_s4::field_types::{FieldType, FieldTypeSet};
use components_autofill_s8::form_field_data::FormFieldData;

/// Prefix properties that determine legal continuations and score deltas on
/// all subsequent fields. Two partial classifications with the same key are
/// prefix-equivalent, so only the highest-scoring one is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ParseStateKey {
    pub contained_types: FieldTypeSet,
    pub prev_was_line2: bool,
}

/// Active forward dynamic-programming state at a field cursor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParseState {
    pub key: ParseStateKey,
    pub score: f64,
    /// Backpointer index of the most recent non-skip assignment along this
    /// prefix (`None` for the initial empty prefix).
    pub last_step_index: Option<usize>,
}

/// Reconstructed winning classification returned by
/// [`ParseFrontier::build_best_classification`]. This is the C++
/// `ParseFrontier::Result`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseFrontierResult<'a> {
    pub assignments: BTreeMap<FieldType, &'a FormFieldData>,
    pub contained_types: FieldTypeSet,
    /// Zero-based index of the last field assigned a real `FieldType`
    /// (ignoring any trailing skips).
    pub last_field_index: usize,
    pub score: f64,
}

/// Node in the flat per-run backpointer DAG, recording a single field-to-type
/// assignment and pointing back to the parent state's previous assignment.
#[derive(Clone, Debug)]
struct AssignmentRecord<'a> {
    parent_index: Option<usize>,
    field_type: FieldType,
    field: &'a FormFieldData,
    field_index: usize,
}

/// Score differences below this are treated as ties, so that IEEE-754
/// rounding does not break first-seen DFS tie-breaking.
const SCORE_EPSILON: f64 = 1.0e-5;

/// Blocks combinations of field types that the hierarchy constraints cannot
/// express. A house number needs extra evidence of a structured address.
fn is_classification_plausible(contained_types: &FieldTypeSet) -> bool {
    // The house number is easy to guess wrong (e.g. to mix up with a CC
    // number). Therefore, we require extra evidence.
    if contained_types.contains(FieldType::ADDRESS_HOME_HOUSE_NUMBER)
        && !contained_types.contains_any(&FieldTypeSet::from_values([
            FieldType::ADDRESS_HOME_STREET_NAME,
            FieldType::ADDRESS_HOME_OVERFLOW,
            FieldType::ADDRESS_HOME_LANDMARK,
            FieldType::ADDRESS_HOME_OVERFLOW_AND_LANDMARK,
        ]))
    {
        return false;
    }
    if contained_types.contains(FieldType::ADDRESS_HOME_APT_NUM)
        && !contained_types.contains_all(&FieldTypeSet::from_values([
            FieldType::ADDRESS_HOME_STREET_NAME,
            FieldType::ADDRESS_HOME_HOUSE_NUMBER,
        ]))
    {
        return false;
    }
    true
}

/// Returns whether `lhs` is strictly greater than `rhs`, treating scores within
/// `1.0e-5` as equal.
fn is_score_strictly_greater(lhs: f64, rhs: f64) -> bool {
    lhs - rhs >= SCORE_EPSILON
}

/// Collapses states sharing the same `ParseStateKey` to the single
/// highest-scoring state (ties go to the earliest element), keeping the
/// survivors in their original emission order.
fn deduplicate_states_in_dfs_order(states: &mut Vec<ParseState>, winners: &mut Vec<usize>) {
    if states.len() <= 1 {
        return;
    }

    // 1. Group equivalent prefixes together by sorting indices by
    //    `(key, index)` without disturbing `states` itself.
    winners.clear();
    winners.extend(0..states.len());
    winners.sort_by(|&i, &j| states[i].key.cmp(&states[j].key).then(i.cmp(&j)));

    // 2. Reduce each contiguous `ParseStateKey` group in `winners` to its
    //    highest-scoring index. `is_score_strictly_greater` keeps the first-seen
    //    prefix on ties. Writes never overtake the read position.
    let mut num_winners = 0;
    for k in 0..winners.len() {
        let idx = winners[k];
        if num_winners == 0 || states[idx].key != states[winners[num_winners - 1]].key {
            winners[num_winners] = idx;
            num_winners += 1;
        } else if is_score_strictly_greater(
            states[idx].score,
            states[winners[num_winners - 1]].score,
        ) {
            winners[num_winners - 1] = idx;
        }
    }
    if num_winners == states.len() {
        return;
    }
    winners.truncate(num_winners);

    // 3. Re-sort the winning indices into ascending emission order and compact
    //    `states` in place. `winners` is strictly increasing, so no unread
    //    winner is overwritten.
    winners.sort_unstable();
    for write_idx in 0..winners.len() {
        if write_idx != winners[write_idx] {
            states[write_idx] = states[winners[write_idx]].clone();
        }
    }
    states.truncate(winners.len());
}

/// Stack-scoped helper for `AddressFieldParserNG` that advances active
/// `ParseState` layers across a form, deduplicating prefix-equivalent states
/// and reconstructing the winning classification from backpointers.
///
/// Per-field lifecycle:
/// - Either call [`ParseFrontier::advance_with_skip`] (when the field matches
///   an exclusive `UNKNOWN_TYPE` skip), or iterate [`ParseFrontier::states`]
///   calling [`ParseFrontier::add_assignment_transition`] for compatible types
///   and [`ParseFrontier::maybe_update_best`] for states with no outgoing
///   assignments, followed by [`ParseFrontier::finish_step`].
/// - Once scanning ends, call [`ParseFrontier::build_best_classification`].
#[derive(Debug)]
pub struct ParseFrontier<'a> {
    // Active states at the current field cursor.
    states: Vec<ParseState>,
    // Scratch buffer staging transitions for the current step.
    next_states: Vec<ParseState>,
    // Reusable scratch buffer for `finish_step` deduplication indices.
    dedup_winners: Vec<usize>,
    // Append-only backpointer DAG of field assignments across all steps.
    records: Vec<AssignmentRecord<'a>>,
    // Highest-ranked plausible state observed at a dead end or end of form.
    best_state: Option<ParseState>,
}

impl Default for ParseFrontier<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> ParseFrontier<'a> {
    /// Seeds the frontier with a single empty prefix (score 0.0) before the
    /// first field cursor.
    pub fn new() -> Self {
        Self {
            states: vec![ParseState::default()],
            next_states: Vec::new(),
            dedup_winners: Vec::new(),
            records: Vec::new(),
            best_state: None,
        }
    }

    /// Returns whether no active state is left.
    pub fn empty(&self) -> bool {
        self.states.is_empty()
    }

    /// Returns the active states at the current field cursor.
    pub fn states(&self) -> &[ParseState] {
        &self.states
    }

    /// Considers `state` as a candidate for the best overall classification if
    /// it is non-empty, positive-score, and plausible.
    pub fn maybe_update_best(&mut self, state: &ParseState) {
        if state.key.contained_types.empty() || state.score <= 0.0 {
            return;
        }
        // Check `is_better_than_best` first to avoid evaluating plausibility on
        // lower-ranked candidates.
        if !self.is_better_than_best(state)
            || !is_classification_plausible(&state.key.contained_types)
        {
            return;
        }
        self.best_state = Some(state.clone());
    }

    /// Advances all non-empty active states across an exclusive `UNKNOWN_TYPE`
    /// skip and commits the step, dropping the empty prefix state.
    ///
    /// # Panics
    ///
    /// Panics if uncommitted assignment transitions are staged.
    pub fn advance_with_skip(&mut self, skip_score: f64) {
        assert!(
            self.next_states.is_empty(),
            "advance_with_skip with staged transitions"
        );
        let mut any_prev_was_line2 = false;
        for state in &self.states {
            // Drop the empty prefix state so a leading `UNKNOWN_TYPE` field
            // bails out in O(1).
            if state.key.contained_types.empty() {
                continue;
            }
            any_prev_was_line2 |= state.key.prev_was_line2;
            // Skipping keeps `contained_types` and the last real assignment,
            // but resets `prev_was_line2`.
            self.next_states.push(ParseState {
                key: ParseStateKey {
                    contained_types: state.key.contained_types.clone(),
                    prev_was_line2: false,
                },
                score: state.score + skip_score,
                last_step_index: state.last_step_index,
            });
        }
        // `states` is already deduplicated, so clearing `prev_was_line2` can
        // only introduce duplicate keys if a surviving state had it set.
        if any_prev_was_line2 {
            self.finish_step();
        } else {
            std::mem::swap(&mut self.states, &mut self.next_states);
            self.next_states.clear();
        }
    }

    /// Appends a transition assigning `field_type` to `field` at `field_index`.
    ///
    /// # Panics
    ///
    /// Panics if `field_type` is `UNKNOWN_TYPE` or is already in
    /// `state.key.contained_types`, or if `field` is the field of the state's
    /// preceding assignment, or if `field_index` does not strictly follow it.
    pub fn add_assignment_transition(
        &mut self,
        state: &ParseState,
        field_type: FieldType,
        extra_score: f64,
        field: &'a FormFieldData,
        field_index: usize,
    ) {
        assert_ne!(field_type, FieldType::UNKNOWN_TYPE);
        assert!(!state.key.contained_types.contains(field_type));
        let previous_ok = match state.last_step_index {
            None => true,
            Some(i) => self.records.get(i).is_some_and(|record| {
                !std::ptr::eq(record.field, field) && record.field_index < field_index
            }),
        };
        assert!(previous_ok, "assignment does not follow the previous one");

        // Append a backpointer node rather than copying a field map on every
        // transition; only the winning chain is materialized at the end.
        let step_index = self.records.len();
        self.records.push(AssignmentRecord {
            parent_index: state.last_step_index,
            field_type,
            field,
            field_index,
        });

        let mut next_types = state.key.contained_types.clone();
        next_types.insert(field_type);
        self.next_states.push(ParseState {
            key: ParseStateKey {
                contained_types: next_types,
                prev_was_line2: field_type == FieldType::ADDRESS_HOME_LINE2,
            },
            score: state.score + extra_score,
            last_step_index: Some(step_index),
        });
    }

    /// Deduplicates the current step's staged transitions by `ParseStateKey`,
    /// keeping the highest-score prefix for each key, and promotes the
    /// survivors to the active [`ParseFrontier::states`].
    pub fn finish_step(&mut self) {
        deduplicate_states_in_dfs_order(&mut self.next_states, &mut self.dedup_winners);
        std::mem::swap(&mut self.states, &mut self.next_states);
        self.next_states.clear();
    }

    /// Submits the surviving end-of-form states to [`ParseFrontier::maybe_update_best`]
    /// and reconstructs the winning classification from its backpointer chain,
    /// or returns `None` if no valid classification was found.
    ///
    /// # Panics
    ///
    /// Panics if staged transitions were not committed by
    /// [`ParseFrontier::finish_step`], or if the best state has no assignment.
    pub fn build_best_classification(&mut self) -> Option<ParseFrontierResult<'a>> {
        assert!(
            self.next_states.is_empty(),
            "build_best_classification with staged transitions"
        );
        // Consider all states that survived to the end of the form.
        let states = std::mem::take(&mut self.states);
        for state in &states {
            self.maybe_update_best(state);
        }
        self.states = states;

        let best = self.best_state.clone()?;
        let Some(last_record) = best
            .last_step_index
            .and_then(|index| self.records.get(index))
        else {
            panic!("the best state has no assignment");
        };
        // `advance_with_skip` leaves `last_step_index` unchanged, so this is
        // the last assigned address field, ignoring any trailing skips.
        let last_field_index = last_record.field_index;
        let assignments = self.reconstruct_assignments(&best);
        assert_eq!(assignments.len(), best.key.contained_types.size());
        Some(ParseFrontierResult {
            assignments,
            contained_types: best.key.contained_types.clone(),
            last_field_index,
            score: best.score,
        })
    }

    fn is_better_than_best(&self, state: &ParseState) -> bool {
        let Some(best) = &self.best_state else {
            return true;
        };
        if state.key.contained_types.size() != best.key.contained_types.size() {
            return state.key.contained_types.size() > best.key.contained_types.size();
        }
        is_score_strictly_greater(state.score, best.score)
    }

    /// Walks the `parent_index` chain of `winning_state` to materialize the
    /// `FieldType -> FormFieldData` map.
    fn reconstruct_assignments(
        &self,
        winning_state: &ParseState,
    ) -> BTreeMap<FieldType, &'a FormFieldData> {
        let mut entries = Vec::with_capacity(winning_state.key.contained_types.size());
        let mut index = winning_state.last_step_index;
        while let Some(i) = index {
            let Some(record) = self.records.get(i) else {
                break;
            };
            entries.push((record.field_type, record.field));
            index = record.parent_index;
        }
        entries.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s3::unique_ids::FieldRendererId;

    fn create_fields(count: usize) -> Vec<FormFieldData> {
        (0..count)
            .map(|i| {
                let mut field = FormFieldData::default();
                field.set_renderer_id(FieldRendererId::new(i as u64 + 1));
                field
            })
            .collect()
    }

    fn set(values: &[FieldType]) -> FieldTypeSet {
        FieldTypeSet::from_values(values.iter().copied())
    }

    fn assert_double_eq(actual: f64, expected: f64) {
        let tolerance = 4.0 * f64::EPSILON * actual.abs().max(expected.abs()).max(1.0);
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} != {expected}"
        );
    }

    #[test]
    fn starts_with_single_empty_state() {
        let mut frontier = ParseFrontier::new();
        assert!(!frontier.empty());
        assert_eq!(frontier.states().len(), 1);
        assert!(frontier.states()[0].key.contained_types.empty());
        assert!(!frontier.states()[0].key.prev_was_line2);
        assert_double_eq(frontier.states()[0].score, 0.0);
        assert!(frontier.states()[0].last_step_index.is_none());

        assert_eq!(frontier.build_best_classification(), None);
    }

    #[test]
    fn deduplicates_equivalent_prefixes_with_highest_score_and_first_seen_tie_break() {
        let fields = create_fields(3);

        // Higher-scoring second permutation should beat lower-scoring first
        // permutation for {CITY, STATE}.
        {
            let mut frontier = ParseFrontier::new();
            let initial = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_CITY,
                1.0,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_STATE,
                1.0,
                &fields[0],
                0,
            );
            frontier.finish_step();
            assert_eq!(frontier.states().len(), 2);

            let after_city = frontier.states()[0].clone();
            let after_state = frontier.states()[1].clone();
            // Permutation 0: [fields[0]=CITY (1.0), fields[1]=STATE (1.0)] -> 2.0.
            frontier.add_assignment_transition(
                &after_city,
                FieldType::ADDRESS_HOME_STATE,
                1.0,
                &fields[1],
                1,
            );
            // Permutation 1: [fields[0]=STATE (1.0), fields[1]=CITY (1.5)] -> 2.5.
            frontier.add_assignment_transition(
                &after_state,
                FieldType::ADDRESS_HOME_CITY,
                1.5,
                &fields[1],
                1,
            );
            frontier.finish_step();

            assert_eq!(frontier.states().len(), 1);
            assert_double_eq(frontier.states()[0].score, 2.5);
            let result = frontier.build_best_classification().expect("result");
            assert_eq!(
                result.assignments,
                BTreeMap::from([
                    (FieldType::ADDRESS_HOME_STATE, &fields[0]),
                    (FieldType::ADDRESS_HOME_CITY, &fields[1]),
                ])
            );
        }

        // Equal-score permutations should keep the first-seen prefix, and
        // distinct `prev_was_line2` values should not collide.
        {
            let mut frontier = ParseFrontier::new();
            let initial = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_LINE1,
                1.0,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_LINE2,
                1.0,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_CITY,
                1.0,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_ZIP,
                1.0,
                &fields[0],
                0,
            );
            frontier.finish_step();
            assert_eq!(frontier.states().len(), 4);

            let after_line1 = frontier.states()[0].clone();
            let after_line2 = frontier.states()[1].clone();
            let after_city = frontier.states()[2].clone();
            let after_zip = frontier.states()[3].clone();

            // Both reach {LINE1, LINE2}, but one has `prev_was_line2 == true`.
            frontier.add_assignment_transition(
                &after_line1,
                FieldType::ADDRESS_HOME_LINE2,
                1.0,
                &fields[1],
                1,
            );
            frontier.add_assignment_transition(
                &after_line2,
                FieldType::ADDRESS_HOME_LINE1,
                1.0,
                &fields[1],
                1,
            );
            // Both reach {CITY, ZIP} with equal score 2.0; the first-seen wins.
            frontier.add_assignment_transition(
                &after_city,
                FieldType::ADDRESS_HOME_ZIP,
                1.0,
                &fields[1],
                1,
            );
            frontier.add_assignment_transition(
                &after_zip,
                FieldType::ADDRESS_HOME_CITY,
                1.0,
                &fields[1],
                1,
            );
            frontier.finish_step();

            assert_eq!(frontier.states().len(), 3);
            assert!(frontier.states()[0].key.prev_was_line2);
            assert!(!frontier.states()[1].key.prev_was_line2);
            assert_eq!(
                frontier.states()[2].key.contained_types,
                set(&[FieldType::ADDRESS_HOME_CITY, FieldType::ADDRESS_HOME_ZIP])
            );

            // Extend only {CITY, ZIP} so it wins by field count.
            let city_zip_state = frontier.states()[2].clone();
            frontier.add_assignment_transition(
                &city_zip_state,
                FieldType::ADDRESS_HOME_COUNTRY,
                1.0,
                &fields[2],
                2,
            );
            frontier.finish_step();
            let result = frontier.build_best_classification().expect("result");
            assert_eq!(
                result.assignments,
                BTreeMap::from([
                    (FieldType::ADDRESS_HOME_CITY, &fields[0]),
                    (FieldType::ADDRESS_HOME_ZIP, &fields[1]),
                    (FieldType::ADDRESS_HOME_COUNTRY, &fields[2]),
                ])
            );
        }
    }

    #[test]
    fn preserves_dfs_order_when_later_duplicate_wins_score() {
        let fields = create_fields(3);

        let mut frontier = ParseFrontier::new();
        let initial = frontier.states()[0].clone();
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_CITY,
            1.0,
            &fields[0],
            0,
        );
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_STATE,
            1.0,
            &fields[0],
            0,
        );
        frontier.finish_step();
        assert_eq!(frontier.states().len(), 2);

        // Step 1 emits:
        //   idx 0: [CITY, STATE] (score 2.00)
        //   idx 1: [CITY, ZIP]   (score 2.05)
        //   idx 2: [STATE, CITY] (score 2.05) -> beats idx 0 on {CITY, STATE}.
        let after_city = frontier.states()[0].clone();
        let after_state = frontier.states()[1].clone();
        frontier.add_assignment_transition(
            &after_city,
            FieldType::ADDRESS_HOME_STATE,
            1.0,
            &fields[1],
            1,
        );
        frontier.add_assignment_transition(
            &after_city,
            FieldType::ADDRESS_HOME_ZIP,
            1.05,
            &fields[1],
            1,
        );
        frontier.add_assignment_transition(
            &after_state,
            FieldType::ADDRESS_HOME_CITY,
            1.05,
            &fields[1],
            1,
        );
        frontier.finish_step();

        assert_eq!(frontier.states().len(), 2);
        assert_eq!(
            frontier.states()[0].key.contained_types,
            set(&[FieldType::ADDRESS_HOME_CITY, FieldType::ADDRESS_HOME_ZIP])
        );
        assert_eq!(
            frontier.states()[1].key.contained_types,
            set(&[FieldType::ADDRESS_HOME_CITY, FieldType::ADDRESS_HOME_STATE])
        );

        // Step 2 extends both to {CITY, STATE, ZIP} with tied score 3.05; the
        // DFS-first [CITY, ZIP, STATE] must win over [STATE, CITY, ZIP].
        let city_zip = frontier.states()[0].clone();
        let state_city = frontier.states()[1].clone();
        frontier.add_assignment_transition(
            &city_zip,
            FieldType::ADDRESS_HOME_STATE,
            1.0,
            &fields[2],
            2,
        );
        frontier.add_assignment_transition(
            &state_city,
            FieldType::ADDRESS_HOME_ZIP,
            1.0,
            &fields[2],
            2,
        );
        frontier.finish_step();

        let result = frontier.build_best_classification().expect("result");
        assert_double_eq(result.score, 3.05);
        assert_eq!(
            result.assignments,
            BTreeMap::from([
                (FieldType::ADDRESS_HOME_CITY, &fields[0]),
                (FieldType::ADDRESS_HOME_ZIP, &fields[1]),
                (FieldType::ADDRESS_HOME_STATE, &fields[2]),
            ])
        );
    }

    #[test]
    fn treats_floating_point_rounding_noise_as_tied_in_dfs_order() {
        let fields = create_fields(3);

        // Same `ParseStateKey` ({CITY, STATE, ZIP}) reached with equal
        // mathematical score 3.1, through different addition orders.
        {
            let mut frontier = ParseFrontier::new();
            let initial = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_CITY,
                1.0,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_STATE,
                1.05,
                &fields[0],
                0,
            );
            frontier.finish_step();
            assert_eq!(frontier.states().len(), 2);

            let after_city = frontier.states()[0].clone();
            let after_state = frontier.states()[1].clone();
            frontier.add_assignment_transition(
                &after_city,
                FieldType::ADDRESS_HOME_STATE,
                1.05,
                &fields[1],
                1,
            );
            frontier.add_assignment_transition(
                &after_state,
                FieldType::ADDRESS_HOME_ZIP,
                1.05,
                &fields[1],
                1,
            );
            frontier.finish_step();
            assert_eq!(frontier.states().len(), 2);

            let city_state = frontier.states()[0].clone();
            let state_zip = frontier.states()[1].clone();
            frontier.add_assignment_transition(
                &city_state,
                FieldType::ADDRESS_HOME_ZIP,
                1.05,
                &fields[2],
                2,
            );
            frontier.add_assignment_transition(
                &state_zip,
                FieldType::ADDRESS_HOME_CITY,
                1.0,
                &fields[2],
                2,
            );
            frontier.finish_step();

            assert_eq!(frontier.states().len(), 1);
            let result = frontier.build_best_classification().expect("result");
            assert_eq!(
                result.assignments,
                BTreeMap::from([
                    (FieldType::ADDRESS_HOME_CITY, &fields[0]),
                    (FieldType::ADDRESS_HOME_STATE, &fields[1]),
                    (FieldType::ADDRESS_HOME_ZIP, &fields[2]),
                ])
            );
        }

        // Distinct keys of equal size with the same ULP discrepancy:
        // `build_best_classification` must keep the first-seen {CITY, STATE, ZIP}.
        {
            let mut frontier = ParseFrontier::new();
            let initial = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_CITY,
                1.0,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &initial,
                FieldType::ADDRESS_HOME_STATE,
                1.05,
                &fields[0],
                0,
            );
            frontier.finish_step();
            assert_eq!(frontier.states().len(), 2);

            let after_city = frontier.states()[0].clone();
            let after_state = frontier.states()[1].clone();
            frontier.add_assignment_transition(
                &after_city,
                FieldType::ADDRESS_HOME_STATE,
                1.05,
                &fields[1],
                1,
            );
            frontier.add_assignment_transition(
                &after_state,
                FieldType::ADDRESS_HOME_ZIP,
                1.05,
                &fields[1],
                1,
            );
            frontier.finish_step();
            assert_eq!(frontier.states().len(), 2);

            let city_state = frontier.states()[0].clone();
            let state_zip = frontier.states()[1].clone();
            frontier.add_assignment_transition(
                &city_state,
                FieldType::ADDRESS_HOME_ZIP,
                1.05,
                &fields[2],
                2,
            );
            frontier.add_assignment_transition(
                &state_zip,
                FieldType::ADDRESS_HOME_COUNTRY,
                1.0,
                &fields[2],
                2,
            );
            frontier.finish_step();

            assert_eq!(frontier.states().len(), 2);
            assert!(frontier.states()[0].score < frontier.states()[1].score);
            let result = frontier.build_best_classification().expect("result");
            assert_eq!(
                result.contained_types,
                set(&[
                    FieldType::ADDRESS_HOME_CITY,
                    FieldType::ADDRESS_HOME_STATE,
                    FieldType::ADDRESS_HOME_ZIP,
                ])
            );
        }
    }

    #[test]
    fn deduplicates_colliding_prev_was_line2_states_on_skip() {
        let fields = create_fields(2);
        let mut frontier = ParseFrontier::new();
        let initial = frontier.states()[0].clone();
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_LINE1,
            1.0,
            &fields[0],
            0,
        );
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_LINE2,
            1.0,
            &fields[0],
            0,
        );
        frontier.finish_step();

        // Both reach {LINE1, LINE2} with distinct `prev_was_line2` values and
        // different scores (2.0 vs 2.5).
        let after_line1 = frontier.states()[0].clone();
        let after_line2 = frontier.states()[1].clone();
        frontier.add_assignment_transition(
            &after_line1,
            FieldType::ADDRESS_HOME_LINE2,
            1.0,
            &fields[1],
            1,
        );
        frontier.add_assignment_transition(
            &after_line2,
            FieldType::ADDRESS_HOME_LINE1,
            1.5,
            &fields[1],
            1,
        );
        frontier.finish_step();
        assert_eq!(frontier.states().len(), 2);

        // Skipping resets `prev_was_line2` on both, so they collapse to the
        // single higher-scoring prefix (12.5).
        frontier.advance_with_skip(10.0);
        assert_eq!(frontier.states().len(), 1);
        assert!(!frontier.states()[0].key.prev_was_line2);
        assert_double_eq(frontier.states()[0].score, 12.5);
        let result = frontier.build_best_classification().expect("result");
        assert_eq!(
            result.assignments,
            BTreeMap::from([
                (FieldType::ADDRESS_HOME_LINE2, &fields[0]),
                (FieldType::ADDRESS_HOME_LINE1, &fields[1]),
            ])
        );
    }

    #[test]
    fn advance_with_skip_preserves_distinct_states_without_line2() {
        let fields = create_fields(1);
        let mut frontier = ParseFrontier::new();
        let initial = frontier.states()[0].clone();
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_CITY,
            1.0,
            &fields[0],
            0,
        );
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_STATE,
            1.5,
            &fields[0],
            0,
        );
        frontier.finish_step();
        assert_eq!(frontier.states().len(), 2);
        let city_step = frontier.states()[0].last_step_index;
        let state_step = frontier.states()[1].last_step_index;

        frontier.advance_with_skip(10.0);
        frontier.advance_with_skip(10.0);
        assert_eq!(frontier.states().len(), 2);
        assert_eq!(
            frontier.states()[0].key.contained_types,
            set(&[FieldType::ADDRESS_HOME_CITY])
        );
        assert!(!frontier.states()[0].key.prev_was_line2);
        assert_double_eq(frontier.states()[0].score, 21.0);
        assert_eq!(frontier.states()[0].last_step_index, city_step);

        assert_eq!(
            frontier.states()[1].key.contained_types,
            set(&[FieldType::ADDRESS_HOME_STATE])
        );
        assert!(!frontier.states()[1].key.prev_was_line2);
        assert_double_eq(frontier.states()[1].score, 21.5);
        assert_eq!(frontier.states()[1].last_step_index, state_step);
    }

    #[test]
    fn deduplicates_three_duplicate_group_preserving_middle_winner() {
        let fields = create_fields(3);
        let mut frontier = ParseFrontier::new();
        let initial = frontier.states()[0].clone();
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_CITY,
            1.0,
            &fields[0],
            0,
        );
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_STATE,
            1.0,
            &fields[0],
            0,
        );
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_ZIP,
            1.0,
            &fields[0],
            0,
        );
        frontier.finish_step();

        let after_city = frontier.states()[0].clone();
        let after_state = frontier.states()[1].clone();
        let after_zip = frontier.states()[2].clone();
        frontier.add_assignment_transition(
            &after_city,
            FieldType::ADDRESS_HOME_STATE,
            1.0,
            &fields[1],
            1,
        );
        frontier.add_assignment_transition(
            &after_state,
            FieldType::ADDRESS_HOME_ZIP,
            1.0,
            &fields[1],
            1,
        );
        frontier.add_assignment_transition(
            &after_zip,
            FieldType::ADDRESS_HOME_CITY,
            1.0,
            &fields[1],
            1,
        );
        frontier.finish_step();
        assert_eq!(frontier.states().len(), 3);

        // Step 2 emits 3 duplicates of {CITY, STATE, ZIP} at scores 2.5, 3.5,
        // 3.5 interleaved with {CITY, STATE, COUNTRY} (score 3.5).
        let cs = frontier.states()[0].clone();
        let sz = frontier.states()[1].clone();
        let zc = frontier.states()[2].clone();
        frontier.add_assignment_transition(&cs, FieldType::ADDRESS_HOME_ZIP, 0.5, &fields[2], 2);
        frontier.add_assignment_transition(
            &cs,
            FieldType::ADDRESS_HOME_COUNTRY,
            1.5,
            &fields[2],
            2,
        );
        frontier.add_assignment_transition(&sz, FieldType::ADDRESS_HOME_CITY, 1.5, &fields[2], 2);
        frontier.add_assignment_transition(&zc, FieldType::ADDRESS_HOME_STATE, 1.5, &fields[2], 2);
        frontier.finish_step();

        assert_eq!(frontier.states().len(), 2);
        assert_eq!(
            frontier.states()[0].key.contained_types,
            set(&[
                FieldType::ADDRESS_HOME_CITY,
                FieldType::ADDRESS_HOME_STATE,
                FieldType::ADDRESS_HOME_COUNTRY,
            ])
        );
        assert_eq!(
            frontier.states()[1].key.contained_types,
            set(&[
                FieldType::ADDRESS_HOME_CITY,
                FieldType::ADDRESS_HOME_STATE,
                FieldType::ADDRESS_HOME_ZIP,
            ])
        );
        // Submit the {CITY, STATE, ZIP} survivor directly to verify the
        // [STATE, ZIP, CITY] candidate won over both idx 0 and tied idx 3.
        let survivor = frontier.states()[1].clone();
        frontier.maybe_update_best(&survivor);
        frontier.finish_step();
        let result = frontier.build_best_classification().expect("result");
        assert_double_eq(result.score, 3.5);
        assert_eq!(
            result.assignments,
            BTreeMap::from([
                (FieldType::ADDRESS_HOME_STATE, &fields[0]),
                (FieldType::ADDRESS_HOME_ZIP, &fields[1]),
                (FieldType::ADDRESS_HOME_CITY, &fields[2]),
            ])
        );
    }

    #[test]
    fn drops_empty_state_and_resets_prev_was_line2_on_skip_transitions() {
        let mut empty_frontier: ParseFrontier<'_> = ParseFrontier::new();
        empty_frontier.advance_with_skip(10.0);
        assert!(empty_frontier.empty());

        let fields = create_fields(1);
        let mut frontier = ParseFrontier::new();
        let initial = frontier.states()[0].clone();
        frontier.add_assignment_transition(
            &initial,
            FieldType::ADDRESS_HOME_LINE2,
            1.0,
            &fields[0],
            0,
        );
        frontier.finish_step();
        assert_eq!(frontier.states().len(), 1);
        assert!(frontier.states()[0].key.prev_was_line2);
        let step_before_skip = frontier.states()[0].last_step_index;

        frontier.advance_with_skip(10.0);
        assert_eq!(frontier.states().len(), 1);
        assert!(!frontier.states()[0].key.prev_was_line2);
        assert_double_eq(frontier.states()[0].score, 11.0);
        assert_eq!(frontier.states()[0].last_step_index, step_before_skip);
    }

    #[test]
    fn reconstructs_assignments_and_last_field_index_via_backpointers() {
        let fields = create_fields(5);
        let mut frontier = ParseFrontier::new();
        let s0 = frontier.states()[0].clone();
        frontier.add_assignment_transition(&s0, FieldType::ADDRESS_HOME_LINE1, 1.0, &fields[0], 0);
        frontier.finish_step();

        // Interspersed skip at field 1.
        frontier.advance_with_skip(10.0);

        let s2 = frontier.states()[0].clone();
        frontier.add_assignment_transition(&s2, FieldType::ADDRESS_HOME_CITY, 1.2, &fields[2], 2);
        frontier.finish_step();

        // Multiple trailing skips at fields 3 and 4.
        frontier.advance_with_skip(10.0);
        frontier.advance_with_skip(10.0);

        let result = frontier.build_best_classification().expect("result");
        assert_eq!(
            result.contained_types,
            set(&[FieldType::ADDRESS_HOME_LINE1, FieldType::ADDRESS_HOME_CITY])
        );
        assert_double_eq(result.score, 32.2);
        assert_eq!(result.last_field_index, 2);
        assert_eq!(
            result.assignments,
            BTreeMap::from([
                (FieldType::ADDRESS_HOME_LINE1, &fields[0]),
                (FieldType::ADDRESS_HOME_CITY, &fields[2]),
            ])
        );
    }

    #[test]
    fn ranks_candidates_by_field_count_then_score_and_rejects_non_positive_scores() {
        let fields = create_fields(3);

        // Non-empty states with zero or negative score return `None`.
        {
            let mut frontier = ParseFrontier::new();
            let s0 = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_CITY,
                0.0,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_ZIP,
                -0.5,
                &fields[0],
                0,
            );
            frontier.finish_step();
            assert_eq!(frontier.build_best_classification(), None);
        }

        // Implausible-only state submitted at a dead end returns `None`.
        {
            let mut frontier = ParseFrontier::new();
            let s0 = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_HOUSE_NUMBER,
                1.1,
                &fields[0],
                0,
            );
            frontier.finish_step();
            let state = frontier.states()[0].clone();
            frontier.maybe_update_best(&state);
            frontier.finish_step();
            assert!(frontier.empty());
            assert_eq!(frontier.build_best_classification(), None);
        }

        // Higher `contained_types.size()` beats a higher skip-inflated score.
        {
            let mut frontier = ParseFrontier::new();
            let s0 = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_CITY,
                1.0,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_ZIP,
                1.0,
                &fields[0],
                0,
            );
            frontier.finish_step();

            // {CITY} stops after 2 fields with a skip-inflated score of 12.0,
            // while {ZIP} reaches 3 fields with score 3.0.
            let city_state = frontier.states()[0].clone();
            let zip_state = frontier.states()[1].clone();
            frontier.add_assignment_transition(
                &city_state,
                FieldType::ADDRESS_HOME_STATE,
                11.0,
                &fields[1],
                1,
            );
            frontier.add_assignment_transition(
                &zip_state,
                FieldType::ADDRESS_HOME_STATE,
                1.0,
                &fields[1],
                1,
            );
            frontier.finish_step();

            let first = frontier.states()[0].clone();
            frontier.maybe_update_best(&first);
            let zip_after = frontier.states()[1].clone();
            frontier.add_assignment_transition(
                &zip_after,
                FieldType::ADDRESS_HOME_COUNTRY,
                1.0,
                &fields[2],
                2,
            );
            frontier.finish_step();

            let result = frontier.build_best_classification().expect("result");
            assert_eq!(
                result.contained_types,
                set(&[
                    FieldType::ADDRESS_HOME_ZIP,
                    FieldType::ADDRESS_HOME_STATE,
                    FieldType::ADDRESS_HOME_COUNTRY,
                ])
            );
            assert_double_eq(result.score, 3.0);
        }

        // At equal field count, a tied score keeps the earlier winner, whereas
        // a strictly higher score beats an earlier candidate.
        {
            let mut frontier = ParseFrontier::new();
            let s0 = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_CITY,
                1.5,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_STATE,
                1.5,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_COUNTRY,
                1.6,
                &fields[0],
                0,
            );
            frontier.finish_step();

            // Submit {CITY} (1.5) and tied {STATE} (1.5) first; {CITY} keeps the lead.
            let country_state = frontier.states()[2].clone();
            let first = frontier.states()[0].clone();
            let second = frontier.states()[1].clone();
            frontier.maybe_update_best(&first);
            frontier.maybe_update_best(&second);
            frontier.finish_step();
            let tied_winner = frontier.build_best_classification().expect("tied winner");
            assert_eq!(
                tied_winner.contained_types,
                set(&[FieldType::ADDRESS_HOME_CITY])
            );

            // Submitting strictly higher-scoring {COUNTRY} (1.6) overrides {CITY}.
            frontier.maybe_update_best(&country_state);
            let higher_winner = frontier.build_best_classification().expect("higher winner");
            assert_eq!(
                higher_winner.contained_types,
                set(&[FieldType::ADDRESS_HOME_COUNTRY])
            );
            assert_double_eq(higher_winner.score, 1.6);
        }
    }

    #[test]
    fn filters_implausible_candidates() {
        let fields = create_fields(2);

        {
            let mut frontier = ParseFrontier::new();
            let s0 = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_CITY,
                1.0,
                &fields[0],
                0,
            );
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_ZIP,
                1.0,
                &fields[0],
                0,
            );
            frontier.finish_step();

            // {CITY} stops at field 1 and is plausible; {ZIP} extends to
            // {ZIP, HOUSE_NUMBER}, which is implausible without street evidence.
            let city_state = frontier.states()[0].clone();
            let zip_state = frontier.states()[1].clone();
            frontier.maybe_update_best(&city_state);
            frontier.add_assignment_transition(
                &zip_state,
                FieldType::ADDRESS_HOME_HOUSE_NUMBER,
                1.1,
                &fields[1],
                1,
            );
            frontier.finish_step();

            let result = frontier.build_best_classification().expect("result");
            assert_eq!(result.contained_types, set(&[FieldType::ADDRESS_HOME_CITY]));
            assert_eq!(
                result.assignments,
                BTreeMap::from([(FieldType::ADDRESS_HOME_CITY, &fields[0])])
            );
        }

        {
            let mut frontier = ParseFrontier::new();
            let s0 = frontier.states()[0].clone();
            frontier.add_assignment_transition(
                &s0,
                FieldType::ADDRESS_HOME_STREET_NAME,
                1.1,
                &fields[0],
                0,
            );
            frontier.finish_step();

            // {STREET_NAME} alone is plausible, whereas {STREET_NAME, APT_NUM}
            // without HOUSE_NUMBER is implausible.
            let street_state = frontier.states()[0].clone();
            frontier.maybe_update_best(&street_state);
            frontier.add_assignment_transition(
                &street_state,
                FieldType::ADDRESS_HOME_APT_NUM,
                1.0,
                &fields[1],
                1,
            );
            frontier.finish_step();

            let result = frontier.build_best_classification().expect("result");
            assert_eq!(
                result.contained_types,
                set(&[FieldType::ADDRESS_HOME_STREET_NAME])
            );
            assert_eq!(
                result.assignments,
                BTreeMap::from([(FieldType::ADDRESS_HOME_STREET_NAME, &fields[0])])
            );
        }
    }
}
