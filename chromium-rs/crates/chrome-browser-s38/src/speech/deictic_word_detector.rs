// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/speech/deictic_word_detector.{h,cc}`.

/// `DeicticWordDetector::Detection`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detection {
    /// Unique within one `DeicticWordDetector`. Ids start at 1 and only
    /// increase, so 0 is never issued.
    pub slot_id: u64,
    pub word: String,
    pub token_index: usize,
}

/// `DeicticWordDetector::Update`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub detected: Vec<Detection>,
    /// Previously detected slots that survived into this hypothesis, with
    /// their current token indices (reported before `reset()` if `is_final`).
    pub surviving: Vec<Detection>,
    /// Slot ids reported by earlier calls in the same segment whose words were
    /// removed, replaced, or extended. Each slot id is retracted at most once.
    pub retracted_slot_ids: Vec<u64>,
}

const K_ENGLISH_WORDS: &[&str] = &["here", "that", "there", "these", "this", "those"];

/// `WordsForLocale`: the deictic word table of `locale`, or an empty table.
fn words_for_locale(locale: &str) -> &'static [&'static str] {
    let lang = match locale.find(['-', '_']) {
        Some(index) => &locale[..index],
        None => locale,
    };
    if lang.eq_ignore_ascii_case("en") {
        K_ENGLISH_WORDS
    } else {
        &[]
    }
}

/// `UnchangedTokenBoundaries`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct UnchangedTokenBoundaries {
    common_prefix: usize,
    old_suffix_start: usize,
    new_suffix_start: usize,
}

/// `FindUnchangedBoundaries`.
fn find_unchanged_boundaries(
    old_tokens: &[String],
    new_tokens: &[String],
) -> UnchangedTokenBoundaries {
    let mut common_prefix = 0;
    while common_prefix < old_tokens.len()
        && common_prefix < new_tokens.len()
        && old_tokens[common_prefix] == new_tokens[common_prefix]
    {
        common_prefix += 1;
    }
    let mut common_suffix = 0;
    while common_suffix < old_tokens.len() - common_prefix
        && common_suffix < new_tokens.len() - common_prefix
        && old_tokens[old_tokens.len() - 1 - common_suffix]
            == new_tokens[new_tokens.len() - 1 - common_suffix]
    {
        common_suffix += 1;
    }
    UnchangedTokenBoundaries {
        common_prefix,
        old_suffix_start: old_tokens.len() - common_suffix,
        new_suffix_start: new_tokens.len() - common_suffix,
    }
}

/// `DeicticWordDetector::ActiveSlot`.
#[derive(Clone, Copy, Debug)]
struct ActiveSlot {
    token_index: usize,
    slot_id: u64,
    word: &'static str,
}

/// `DeicticWordDetector`.
#[derive(Debug)]
pub struct DeicticWordDetector {
    words: &'static [&'static str],
    next_slot_id: u64,
    last_tokens: Vec<String>,
    active_slots: Vec<ActiveSlot>,
}

impl DeicticWordDetector {
    /// Returns whether `locale` (a BCP-47 tag such as "en-US" or "en") has a
    /// deictic word table.
    pub fn is_language_supported(locale: &str) -> bool {
        !words_for_locale(locale).is_empty()
    }

    /// Splits `text` into lowercase ASCII tokens using the same boundaries as
    /// `process_hypothesis()`.
    pub fn tokenize(text: &str) -> Vec<String> {
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|token| !token.is_empty())
            .map(|token| token.to_ascii_lowercase())
            .collect()
    }

    /// Creates a detector for `locale`. For an unsupported locale,
    /// `process_hypothesis()` never reports detections.
    pub fn new(locale: &str) -> Self {
        Self {
            words: words_for_locale(locale),
            next_slot_id: 1,
            last_tokens: Vec::new(),
            active_slots: Vec::new(),
        }
    }

    /// Processes the latest recognition hypothesis for the current segment.
    /// `text` is the full text of the segment so far, not a delta from the
    /// previous hypothesis. If `is_final` is true, settles the segment so the
    /// next hypothesis starts a fresh segment.
    pub fn process_hypothesis(&mut self, text: &str, is_final: bool) -> Update {
        let mut update = Update::default();
        if self.words.is_empty() {
            return update;
        }

        let tokens = Self::tokenize(text);

        // Reconcile previously detected slots against the revised hypothesis.
        // Aligning the unchanged prefix and suffix handles one contiguous changed
        // region, letting a slot survive (with its index shifted) if words were
        // inserted or removed earlier in the utterance, while still retracting a
        // full rewrite (e.g. "this is nice" -> "no wait this").
        let bounds = find_unchanged_boundaries(&self.last_tokens, &tokens);
        let mut surviving_slots = Vec::with_capacity(self.active_slots.len());
        for mut slot in std::mem::take(&mut self.active_slots) {
            if slot.token_index < bounds.common_prefix {
                // Token is in the unchanged prefix; keep it at the same index.
                surviving_slots.push(slot);
                continue;
            }
            if slot.token_index >= bounds.old_suffix_start {
                // Token is in the unchanged suffix; shift its index by the net number of
                // tokens inserted or removed before it.
                slot.token_index =
                    (slot.token_index - bounds.old_suffix_start) + bounds.new_suffix_start;
                surviving_slots.push(slot);
                continue;
            }
            if slot.token_index < bounds.new_suffix_start
                && tokens.get(slot.token_index).map(String::as_str) == Some(slot.word)
            {
                // Token is inside the revised middle region, but the same deictic word is
                // still at the same position (for example, surrounding words changed).
                surviving_slots.push(slot);
                continue;
            }
            // The word was removed or replaced (for example, "there" -> "therefore").
            update.retracted_slot_ids.push(slot.slot_id);
        }
        self.active_slots = surviving_slots;

        update.surviving.reserve(self.active_slots.len());
        for slot in &self.active_slots {
            update.surviving.push(Detection {
                slot_id: slot.slot_id,
                word: slot.word.to_string(),
                token_index: slot.token_index,
            });
        }

        // Detect any deictic words in the new hypothesis that are not already
        // tracked by a surviving slot at that token index.
        for (i, token) in tokens.iter().enumerate() {
            let Some(&word) = self.words.iter().find(|word| **word == token.as_str()) else {
                continue;
            };
            if self.active_slots.iter().any(|slot| slot.token_index == i) {
                continue;
            }
            let slot_id = self.next_slot_id;
            self.next_slot_id += 1;
            self.active_slots.push(ActiveSlot {
                token_index: i,
                slot_id,
                word,
            });
            update.detected.push(Detection {
                slot_id,
                word: token.clone(),
                token_index: i,
            });
        }

        self.last_tokens = tokens;
        if is_final {
            self.reset();
        }
        update
    }

    /// Clears state for the current unsettled segment (for example, when the
    /// recognizer restarts mid-utterance). Any unsettled slots are dropped without
    /// being reported in `retracted_slot_ids`.
    pub fn reset(&mut self) {
        self.last_tokens.clear();
        self.active_slots.clear();
    }
}
