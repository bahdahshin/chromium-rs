// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the spell check dictionary. The C++ directory has no unit test of
//! its own, so these check the port with a fake Hunspell backend.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_mojom::mojo::public::mojom::base::file::ReadOnlyFile;

use super::*;

/// The words of the fake dictionary. The fake spells a word if it is listed.
struct FakeHunspell {
    words: Vec<Vec<u8>>,
}

impl Hunspell for FakeHunspell {
    fn spell(&self, word: &str) -> i32 {
        i32::from(self.words.iter().any(|w| w == word.as_bytes()))
    }
}

struct FakeBackend {
    mapped: Option<Vec<u8>>,
    valid: bool,
    made: Cell<u32>,
}

impl HunspellBackend for FakeBackend {
    fn map_file(&self, _file: ReadOnlyFile) -> Option<Vec<u8>> {
        self.mapped.clone()
    }

    fn verify(&self, _dictionary: &[u8]) -> bool {
        self.valid
    }

    fn new_hunspell(&self, dictionary: &[u8]) -> Box<dyn Hunspell> {
        self.made.set(self.made.get() + 1);
        Box::new(FakeHunspell {
            words: dictionary
                .split(|byte| *byte == b'\n')
                .filter(|word| !word.is_empty())
                .map(<[u8]>::to_vec)
                .collect(),
        })
    }
}

fn file() -> ReadOnlyFile {
    ReadOnlyFile {
        fd: chromium_mojom::bindings::Handle(3),
        r#async: false,
    }
}

fn check(dictionary: &SpellCheckDictionary, word: &str) -> bool {
    let result = Rc::new(RefCell::new(None));
    let sink = result.clone();
    SpellCheckDictionaryMojom::check_spelling(
        dictionary,
        word.to_owned(),
        Box::new(move |correct| *sink.borrow_mut() = Some(correct)),
    );
    let answer = *result.borrow();
    answer.expect("check_spelling replies")
}

#[test]
fn a_valid_dictionary_spells_its_words() {
    let backend = Rc::new(FakeBackend {
        mapped: Some(b"hello\nworld\n".to_vec()),
        valid: true,
        made: Cell::new(0),
    });
    let mut dictionary = SpellCheckDictionary::new(backend.clone());
    assert!(dictionary.initialize(file()));
    assert_eq!(backend.made.get(), 1);
    assert!(check(&dictionary, "hello"));
    assert!(!check(&dictionary, "helo"));
}

#[test]
fn a_file_that_cannot_be_mapped_fails_to_initialize() {
    let backend = Rc::new(FakeBackend {
        mapped: None,
        valid: true,
        made: Cell::new(0),
    });
    let mut dictionary = SpellCheckDictionary::new(backend.clone());
    assert!(!dictionary.initialize(file()));
    assert_eq!(backend.made.get(), 0);
}

#[test]
fn a_dictionary_that_does_not_verify_fails_to_initialize() {
    let backend = Rc::new(FakeBackend {
        mapped: Some(b"hello\n".to_vec()),
        valid: false,
        made: Cell::new(0),
    });
    let mut dictionary = SpellCheckDictionary::new(backend.clone());
    assert!(!dictionary.initialize(file()));
    assert_eq!(backend.made.get(), 0);
}
