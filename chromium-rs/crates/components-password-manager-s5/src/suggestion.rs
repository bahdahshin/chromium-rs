// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `components/autofill/core/browser/suggestions/suggestion.h` and
//! `suggestion_type.h` that the password metrics read.
//!
//! The real `Suggestion` and `SuggestionType` are in another slice, and that
//! slice is not ported yet. Only the fields and the enumerators that the
//! metrics functions use are here. Every other `SuggestionType` value is
//! `Other`, because the metrics do not tell them apart.

/// `autofill::SuggestionType`, restricted to the values that the password
/// metrics read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SuggestionType {
    /// `kPasswordEntry`.
    PasswordEntry,
    /// `kAccountStoragePasswordEntry`.
    AccountStoragePasswordEntry,
    /// `kWebauthnCredential`.
    WebauthnCredential,
    /// `kWebauthnSignInWithAnotherDevice`.
    WebauthnSignInWithAnotherDevice,
    /// `kGeneratePasswordEntry`.
    GeneratePasswordEntry,
    /// Every other value of the C++ enum.
    #[default]
    Other,
}

/// `Suggestion::Text`: only its `value` is read here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SuggestionText {
    /// The text as UTF-16 code units.
    pub value: Vec<u16>,
}

/// `autofill::Suggestion`, restricted to the fields that the password metrics
/// read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestion {
    /// `type`.
    pub suggestion_type: SuggestionType,
    /// `main_text`.
    pub main_text: SuggestionText,
}
