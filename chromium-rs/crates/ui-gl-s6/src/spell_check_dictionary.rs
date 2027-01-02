// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/components/quick_answers/public/cpp/service/spell_check_dictionary.h`
//! and `.cc`: the dictionary of the Quick Answers spell check. It implements
//! the mojom `SpellCheckDictionary` and answers with Hunspell.
//!
//! Hunspell, `base::MemoryMappedFile` and `hunspell::BDict` are not in any
//! crate. They are the traits [`HunspellBackend`] and [`Hunspell`]. The backend
//! maps the file and copies its bytes, so the Hunspell object owns its data. The
//! C++ mapping is kept alive only for Hunspell, which refers to it.

use std::rc::Rc;

use chromium_mojom::chromeos::components::quick_answers::public::mojom::spell_check::SpellCheckDictionary as SpellCheckDictionaryMojom;
use chromium_mojom::mojo::public::mojom::base::file::ReadOnlyFile;

/// `Hunspell`: spell checks one word against a loaded dictionary.
pub trait Hunspell {
    /// `Hunspell::spell(word)`. Returns a non-zero value if the word is
    /// correct.
    fn spell(&self, word: &str) -> i32;
}

/// The parts of Hunspell and `base::MemoryMappedFile` that the dictionary uses.
pub trait HunspellBackend {
    /// `base::MemoryMappedFile::Initialize(file)` and `bytes()`: maps the
    /// whole file and returns its bytes. `None` if the file cannot be mapped.
    fn map_file(&self, file: ReadOnlyFile) -> Option<Vec<u8>>;

    /// `hunspell::BDict::Verify(bytes)`.
    fn verify(&self, dictionary: &[u8]) -> bool;

    /// `std::make_unique<Hunspell>(bytes)`: the object copies the dictionary.
    fn new_hunspell(&self, dictionary: &[u8]) -> Box<dyn Hunspell>;
}

/// `quick_answers::SpellCheckDictionary`.
pub struct SpellCheckDictionary {
    backend: Rc<dyn HunspellBackend>,
    /// `hunspell_`. `None` until `initialize` succeeds.
    hunspell: Option<Box<dyn Hunspell>>,
}

impl SpellCheckDictionary {
    /// `SpellCheckDictionary()`.
    pub fn new(backend: Rc<dyn HunspellBackend>) -> Self {
        Self {
            backend,
            hunspell: None,
        }
    }

    /// `Initialize(file)`: maps and verifies the dictionary, then makes the
    /// Hunspell object. Returns false if any step fails.
    pub fn initialize(&mut self, file: ReadOnlyFile) -> bool {
        // The C++ `LOG(ERROR)` messages of the two failures are not ported.
        let Some(bytes) = self.backend.map_file(file) else {
            return false;
        };
        if !self.backend.verify(&bytes) {
            return false;
        }
        self.hunspell = Some(self.backend.new_hunspell(&bytes));
        true
    }
}

impl SpellCheckDictionaryMojom for SpellCheckDictionary {
    /// `CheckSpelling(word, callback)`: replies true if the word is spelled
    /// correctly.
    fn check_spelling(&self, word: String, callback: Box<dyn FnOnce(bool)>) {
        match &self.hunspell {
            Some(hunspell) => callback(hunspell.spell(&word) != 0),
            None => {
                // DCHECK(hunspell_). Release builds reply false here.
                debug_assert!(false, "check_spelling before a dictionary is initialized");
                callback(false)
            }
        }
    }
}

#[cfg(test)]
mod tests;
