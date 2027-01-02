// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/speech/deictic_word_detector_unittest.cc`.

use super::deictic_word_detector::{DeicticWordDetector, Detection};

fn det(slot_id: u64, word: &str, token_index: usize) -> Detection {
    Detection {
        slot_id,
        word: word.to_string(),
        token_index,
    }
}

#[test]
fn language_support() {
    assert!(DeicticWordDetector::is_language_supported("en"));
    assert!(DeicticWordDetector::is_language_supported("en-US"));
    assert!(DeicticWordDetector::is_language_supported("EN_gb"));
    assert!(!DeicticWordDetector::is_language_supported("fr-FR"));
    assert!(!DeicticWordDetector::is_language_supported(""));
}

#[test]
fn unsupported_language_detects_nothing() {
    let mut detector = DeicticWordDetector::new("fr-FR");
    assert!(detector
        .process_hypothesis("what is this", false)
        .detected
        .is_empty());
}

#[test]
fn detects_all_english_deictic_words() {
    let mut detector = DeicticWordDetector::new("en-US");
    let update = detector.process_hypothesis("this that here there these those", true);
    assert_eq!(
        update.detected,
        [
            det(1, "this", 0),
            det(2, "that", 1),
            det(3, "here", 2),
            det(4, "there", 3),
            det(5, "these", 4),
            det(6, "those", 5),
        ]
    );
}

#[test]
fn case_punctuation_and_contractions() {
    let mut detector = DeicticWordDetector::new("en-US");
    let update = detector.process_hypothesis("What's THIS? That's HERE, and there's more!", true);
    assert_eq!(
        update.detected,
        [
            det(1, "this", 2),
            det(2, "that", 3),
            det(3, "here", 5),
            det(4, "there", 7),
        ]
    );
}

#[test]
fn does_not_match_substrings_of_other_words() {
    let mut detector = DeicticWordDetector::new("en-US");
    assert!(detector
        .process_hypothesis("therefore whistle gather", true)
        .detected
        .is_empty());
}

#[test]
fn growing_partials_do_not_duplicate_detections() {
    let mut detector = DeicticWordDetector::new("en-US");
    assert!(detector
        .process_hypothesis("what is", false)
        .detected
        .is_empty());
    assert_eq!(
        detector.process_hypothesis("what is this", false).detected,
        [det(1, "this", 2)]
    );
    assert!(detector
        .process_hypothesis("what is this and", false)
        .detected
        .is_empty());
    assert_eq!(
        detector
            .process_hypothesis("what is this and that", false)
            .detected,
        [det(2, "that", 4)]
    );
    assert!(detector
        .process_hypothesis("what is this and that", true)
        .detected
        .is_empty());
}

#[test]
fn repeated_word_gets_separate_slots() {
    let mut detector = DeicticWordDetector::new("en-US");
    assert_eq!(
        detector.process_hypothesis("from here", false).detected,
        [det(1, "here", 1)]
    );
    assert_eq!(
        detector
            .process_hypothesis("from here to here", true)
            .detected,
        [det(2, "here", 3)]
    );
}

#[test]
fn final_settles_segment_for_next_utterance() {
    let mut detector = DeicticWordDetector::new("en-US");
    assert_eq!(
        detector.process_hypothesis("this", false).detected,
        [det(1, "this", 0)]
    );
    assert!(detector
        .process_hypothesis("this", true)
        .detected
        .is_empty());
    // The same text in the next segment starts a new slot with a higher id.
    assert_eq!(
        detector.process_hypothesis("this", false).detected,
        [det(2, "this", 0)]
    );
}

#[test]
fn reset_starts_new_segment() {
    let mut detector = DeicticWordDetector::new("en-US");
    assert_eq!(
        detector.process_hypothesis("this", false).detected,
        [det(1, "this", 0)]
    );
    detector.reset();
    assert_eq!(
        detector.process_hypothesis("this", false).detected,
        [det(2, "this", 0)]
    );
}

#[test]
fn retracts_revised_hypothesis_sequence() {
    let mut detector = DeicticWordDetector::new("en-US");
    let first = detector.process_hypothesis("Here", false);
    assert_eq!(first.detected, [det(1, "here", 0)]);
    assert!(first.retracted_slot_ids.is_empty());

    let second = detector.process_hypothesis("Clear the", false);
    assert!(second.detected.is_empty());
    assert_eq!(second.retracted_slot_ids, [1]);

    let third = detector.process_hypothesis("Clear the textbox over there", false);
    assert_eq!(third.detected, [det(2, "there", 4)]);
    assert!(third.retracted_slot_ids.is_empty());

    let settled = detector.process_hypothesis("Clear the textbox over there", true);
    assert!(settled.detected.is_empty());
    assert!(settled.retracted_slot_ids.is_empty());
    assert_eq!(settled.surviving, [det(2, "there", 4)]);
}

#[test]
fn mid_word_growth_at_end_of_partial() {
    let mut detector = DeicticWordDetector::new("en-US");
    // "the" growing into "these" detects "these".
    let first = detector.process_hypothesis("the", false);
    assert!(first.detected.is_empty());
    assert!(first.retracted_slot_ids.is_empty());

    let grown = detector.process_hypothesis("these", true);
    assert_eq!(grown.detected, [det(1, "these", 0)]);
    assert!(grown.retracted_slot_ids.is_empty());

    // "there" growing into "therefore" reports "there" at once, then retracts it.
    let partial = detector.process_hypothesis("go there", false);
    assert_eq!(partial.detected, [det(2, "there", 1)]);
    assert!(partial.retracted_slot_ids.is_empty());

    let retracted = detector.process_hypothesis("go therefore", true);
    assert!(retracted.detected.is_empty());
    assert_eq!(retracted.retracted_slot_ids, [2]);
}

#[test]
fn retracts_replaced_and_truncated_words() {
    let mut detector = DeicticWordDetector::new("en-US");
    // Replacing one deictic word with another retracts the old slot and opens a
    // new one.
    assert_eq!(
        detector.process_hypothesis("look at this", false).detected,
        [det(1, "this", 2)]
    );
    let replaced = detector.process_hypothesis("look at that", true);
    assert_eq!(replaced.retracted_slot_ids, [1]);
    assert_eq!(replaced.detected, [det(2, "that", 2)]);

    // Truncating the tail retracts only the removed word.
    assert_eq!(
        detector.process_hypothesis("this and that", false).detected,
        [det(3, "this", 0), det(4, "that", 2)]
    );
    let truncated = detector.process_hypothesis("this", true);
    assert_eq!(truncated.retracted_slot_ids, [4]);
    assert!(truncated.detected.is_empty());
    assert_eq!(truncated.surviving, [det(3, "this", 0)]);
}

#[test]
fn empty_final_retracts_all_unsettled_slots() {
    let mut detector = DeicticWordDetector::new("en-US");
    assert_eq!(
        detector
            .process_hypothesis("look at this and that", false)
            .detected,
        [det(1, "this", 2), det(2, "that", 4)]
    );
    // A recognizer may finalize a noisy partial as empty text; all unsettled
    // slots must be retracted.
    let empty_final = detector.process_hypothesis("", true);
    assert_eq!(empty_final.retracted_slot_ids, [1, 2]);
    assert!(empty_final.detected.is_empty());
}

#[test]
fn matches_by_position_not_count_and_never_retracts_final() {
    let mut detector = DeicticWordDetector::new("en-US");
    // Same word appearing later after a full rewrite retracts the first slot and
    // opens a new slot.
    assert_eq!(
        detector.process_hypothesis("this is nice", false).detected,
        [det(1, "this", 0)]
    );
    let rewritten = detector.process_hypothesis("no wait this", true);
    assert_eq!(rewritten.retracted_slot_ids, [1]);
    assert_eq!(rewritten.detected, [det(2, "this", 2)]);

    // Once settled by a final hypothesis, the next segment cannot retract it.
    let next_segment = detector.process_hypothesis("never mind", true);
    assert!(next_segment.retracted_slot_ids.is_empty());
    assert!(next_segment.detected.is_empty());
}

#[test]
fn earlier_word_revision_keeps_matching_slot() {
    let mut detector = DeicticWordDetector::new("en-US");
    assert_eq!(
        detector.process_hypothesis("click on this", false).detected,
        [det(1, "this", 2)]
    );
    let revised = detector.process_hypothesis("click in this", true);
    assert!(revised.retracted_slot_ids.is_empty());
    assert!(revised.detected.is_empty());
    assert_eq!(revised.surviving, [det(1, "this", 2)]);
}

#[test]
fn same_index_word_inside_changed_region_survives() {
    let mut detector = DeicticWordDetector::new("en-US");
    // Edits on both sides of "this" put it inside the revised middle region at
    // the same index; slot 1 survives and only "here" is added.
    assert_eq!(
        detector.process_hypothesis("on this hear", false).detected,
        [det(1, "this", 1)]
    );
    let revised = detector.process_hypothesis("in this here", true);
    assert!(revised.retracted_slot_ids.is_empty());
    assert_eq!(revised.detected, [det(2, "here", 2)]);
    assert_eq!(revised.surviving, [det(1, "this", 1)]);
}

#[test]
fn inserted_or_deleted_word_before_slot_shifts_slot() {
    let mut detector = DeicticWordDetector::new("en-US");
    assert_eq!(
        detector.process_hypothesis("look at this", false).detected,
        [det(1, "this", 2)]
    );
    // Inserting a word before "this" shifts its slot without retracting or
    // re-detecting it.
    let inserted = detector.process_hypothesis("look over at this", false);
    assert!(inserted.retracted_slot_ids.is_empty());
    assert!(inserted.detected.is_empty());
    assert_eq!(inserted.surviving, [det(1, "this", 3)]);

    // Dropping the inserted word shifts the slot back without churning it.
    let deleted = detector.process_hypothesis("look at this", false);
    assert!(deleted.retracted_slot_ids.is_empty());
    assert!(deleted.detected.is_empty());
    assert_eq!(deleted.surviving, [det(1, "this", 2)]);

    // A subsequent replacement still retracts the original slot id.
    let replaced = detector.process_hypothesis("look at that", true);
    assert_eq!(replaced.retracted_slot_ids, [1]);
    assert_eq!(replaced.detected, [det(2, "that", 2)]);
    assert!(replaced.surviving.is_empty());
}

#[test]
fn insertion_between_two_deictic_words_preserves_both() {
    let mut detector = DeicticWordDetector::new("en-US");
    assert_eq!(
        detector.process_hypothesis("this is here", false).detected,
        [det(1, "this", 0), det(2, "here", 2)]
    );
    let updated = detector.process_hypothesis("this and that is here", true);
    assert!(updated.retracted_slot_ids.is_empty());
    assert_eq!(updated.detected, [det(3, "that", 2)]);
    assert_eq!(updated.surviving, [det(1, "this", 0), det(2, "here", 4)]);

    // Final hypothesis settled the segment, so the next segment starts fresh.
    let next = detector.process_hypothesis("this", false);
    assert!(next.surviving.is_empty());
    assert_eq!(next.detected, [det(4, "this", 0)]);
}
