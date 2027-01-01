// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/ime/public/cpp/assistive_suggestions.h` and
//! `.cc`.
//!
//! The texts are `std::string` in C++, which holds any bytes, so they are
//! `Vec<u8>` here. A new `AssistiveWindow` has `type` [`AssistiveWindowType::None`].

/// `ime::AssistiveSuggestionMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AssistiveSuggestionMode {
    /// `kPrediction`.
    #[default]
    Prediction = 0,
    /// `kCompletion`.
    Completion = 1,
}

/// `ime::AssistiveSuggestionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AssistiveSuggestionType {
    /// `kAssistivePersonalInfo`.
    #[default]
    AssistivePersonalInfo = 0,
    /// `kAssistiveEmoji`.
    AssistiveEmoji = 1,
    /// `kMultiWord`.
    MultiWord = 2,
    /// `kGrammar`.
    Grammar = 3,
    /// `kLongpressDiacritic`.
    LongpressDiacritic = 4,
}

/// `ime::AssistiveSuggestion`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssistiveSuggestion {
    /// `mode`.
    pub mode: AssistiveSuggestionMode,
    /// `type`.
    pub r#type: AssistiveSuggestionType,
    /// `text`.
    pub text: Vec<u8>,
    /// `confirmed_length`.
    pub confirmed_length: usize,
}

/// `ime::SuggestionsTextContext`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SuggestionsTextContext {
    /// `last_n_chars`.
    pub last_n_chars: Vec<u8>,
    /// `surrounding_text_length`.
    pub surrounding_text_length: usize,
}

/// `ime::DecoderCompletionCandidate`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DecoderCompletionCandidate {
    /// `text`.
    pub text: Vec<u8>,
    /// `score`.
    pub score: f32,
}

/// `ime::AssistiveWindowType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AssistiveWindowType {
    /// `kNone`.
    #[default]
    None,
    /// `kUndoWindow`.
    UndoWindow,
    /// `kPersonalInfoSuggestion`.
    PersonalInfoSuggestion,
    /// `kGrammarSuggestion`.
    GrammarSuggestion,
    /// `kMultiWordSuggestion`.
    MultiWordSuggestion,
    /// `kLongpressDiacriticsSuggestion`.
    LongpressDiacriticsSuggestion,
    /// `kLearnMore`.
    LearnMore,
}

/// `ime::AssistiveWindow`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssistiveWindow {
    /// `type`.
    pub r#type: AssistiveWindowType,
    /// `candidates`.
    pub candidates: Vec<AssistiveSuggestion>,
}
