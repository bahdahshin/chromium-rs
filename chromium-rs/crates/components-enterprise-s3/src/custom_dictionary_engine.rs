// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/spellcheck/renderer/custom_dictionary_engine.{h,cc}`.
//!
//! The C++ builds the dictionary on a thread pool and replies on the engine's
//! sequence. Here the build runs as a task on the `TaskQueue` that the caller
//! passes to [`CustomDictionaryEngine::init_async`], and the reply is the same
//! task. Only the reply of the last `init_async` call is applied, as the
//! invalidated weak pointers of the C++ do.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

/// A word as UTF-16 code units, as the C++ `std::u16string`.
type Word = Vec<u16>;

/// The set of correctly spelled words.
type Dictionary = BTreeSet<Word>;

/// State that the posted replies of `init_async` reach through a `Weak`.
#[derive(Debug, Default)]
struct Shared {
    dictionary: RefCell<Dictionary>,
    /// Bumped by each `init_async`, which invalidates the earlier replies.
    generation: Cell<u64>,
}

/// Custom spellcheck dictionary. Words in this dictionary are always correctly
/// spelled. Words that are not in this dictionary may or may not be correctly
/// spelled.
#[derive(Debug, Default)]
pub struct CustomDictionaryEngine {
    shared: Rc<Shared>,
}

/// `BuildDictionary()`: the UTF-16 form of each word.
fn build_dictionary(custom_words: &[String]) -> Dictionary {
    custom_words
        .iter()
        .map(|word| word.encode_utf16().collect::<Word>())
        .collect()
}

impl CustomDictionaryEngine {
    /// `CustomDictionaryEngine()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Init()`: replaces the dictionary with `custom_words`, now.
    pub fn init(&mut self, custom_words: &BTreeSet<String>) {
        let mut dictionary = self.shared.dictionary.borrow_mut();
        dictionary.clear();
        // The strings are already UTF-8, so the conversion round-trips.
        for word in custom_words {
            dictionary.insert(word.encode_utf16().collect());
        }
    }

    /// `InitAsync()`: builds the dictionary as a task on `queue`. The words are
    /// recognized once that task has run.
    pub fn init_async(&mut self, custom_words: &[String], queue: &TaskQueue) {
        // `InvalidateWeakPtrs()`: an earlier reply must not apply any more.
        let generation = self.shared.generation.get() + 1;
        self.shared.generation.set(generation);

        let shared: Weak<Shared> = Rc::downgrade(&self.shared);
        let custom_words = custom_words.to_vec();
        queue.post(move || {
            let built = build_dictionary(&custom_words);
            if let Some(shared) = shared.upgrade() {
                if shared.generation.get() == generation {
                    CustomDictionaryEngine::on_dictionary_built(&shared, built);
                }
            }
        });
    }

    /// `OnDictionaryBuilt()`: takes the dictionary built by a reply.
    fn on_dictionary_built(shared: &Shared, dictionary: Dictionary) {
        *shared.dictionary.borrow_mut() = dictionary;
    }

    /// `OnCustomDictionaryChanged()`: adds and removes words.
    pub fn on_custom_dictionary_changed(
        &mut self,
        words_added: &BTreeSet<String>,
        words_removed: &BTreeSet<String>,
    ) {
        let mut dictionary = self.shared.dictionary.borrow_mut();
        for word in words_added {
            dictionary.insert(word.encode_utf16().collect());
        }
        for word in words_removed {
            let word: Word = word.encode_utf16().collect();
            dictionary.remove(&word);
        }
    }

    /// `SpellCheckWord()`: true when the misspelled range of `text` is in the
    /// dictionary. The range is `misspelling_len` code units from
    /// `misspelling_start`. An empty or out-of-range range is not in the
    /// dictionary.
    pub fn spell_check_word(
        &self,
        text: &[u16],
        misspelling_start: usize,
        misspelling_len: usize,
    ) -> bool {
        if misspelling_len == 0 {
            return false;
        }
        let Some(end) = misspelling_start.checked_add(misspelling_len) else {
            return false;
        };
        let Some(word) = text.get(misspelling_start..end) else {
            return false;
        };
        self.shared.dictionary.borrow().contains(word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn handles_empty_word_with_invalid_substring() {
        let mut engine = CustomDictionaryEngine::new();
        engine.init(&BTreeSet::new());
        assert!(!engine.spell_check_word(&[], 15, 23));
    }

    #[test]
    fn basic() {
        let mut engine = CustomDictionaryEngine::new();
        assert!(!engine.spell_check_word(&utf16("helllo"), 0, 6));
        let custom_words = BTreeSet::from(["helllo".to_owned()]);
        engine.init(&custom_words);
        assert!(engine.spell_check_word(&utf16("helllo"), 0, 6));
    }

    #[test]
    fn handles_null_characters() {
        let data: [u16; 4] = [u16::from(b'a'), 0, u16::from(b'b'), u16::from(b'c')];
        assert!(!CustomDictionaryEngine::new().spell_check_word(&data, 1, 1));
    }

    #[test]
    fn changes_add_and_remove_words() {
        let mut engine = CustomDictionaryEngine::new();
        let added = BTreeSet::from(["foo".to_owned()]);
        engine.on_custom_dictionary_changed(&added, &BTreeSet::new());
        assert!(engine.spell_check_word(&utf16("foo"), 0, 3));
        let removed = BTreeSet::from(["foo".to_owned()]);
        engine.on_custom_dictionary_changed(&BTreeSet::new(), &removed);
        assert!(!engine.spell_check_word(&utf16("foo"), 0, 3));
    }

    #[test]
    fn init_async() {
        let queue = TaskQueue::default();
        let mut engine = CustomDictionaryEngine::new();
        assert!(!engine.spell_check_word(&utf16("helllo"), 0, 6));
        engine.init_async(&["helllo".to_owned(), "world".to_owned()], &queue);
        // Before the task runs, the word is not yet recognized.
        assert!(!engine.spell_check_word(&utf16("helllo"), 0, 6));
        queue.run_until_idle();
        assert!(engine.spell_check_word(&utf16("helllo"), 0, 6));
        assert!(engine.spell_check_word(&utf16("world"), 0, 5));
    }

    #[test]
    fn only_the_last_init_async_applies() {
        let queue = TaskQueue::default();
        let mut engine = CustomDictionaryEngine::new();
        engine.init_async(&["first".to_owned()], &queue);
        engine.init_async(&["second".to_owned()], &queue);
        queue.run_until_idle();
        assert!(!engine.spell_check_word(&utf16("first"), 0, 5));
        assert!(engine.spell_check_word(&utf16("second"), 0, 6));
    }
}
