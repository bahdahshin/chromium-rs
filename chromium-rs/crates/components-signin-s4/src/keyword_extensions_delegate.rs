// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/keyword_extensions_delegate.h` and
//! `.cc`.
//!
//! This is the dummy implementation, which does nothing. Every method has the
//! C++ result of the dummy: `IsEnabledExtension` and `Start` return false.
//!
//! The C++ constructor takes a `KeywordProvider*`, which the dummy never uses,
//! so `new` takes no argument. `Start` and `DeleteSuggestion` take a
//! `TemplateURL` and an `AutocompleteInput`, which are not in any crate. The
//! dummy ignores them, so they are type parameters. A real implementation
//! would need those types.

/// `KeywordExtensionsDelegate`: the extensions-only logic of `KeywordProvider`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeywordExtensionsDelegate;

impl KeywordExtensionsDelegate {
    /// Creates the dummy delegate.
    pub fn new() -> Self {
        KeywordExtensionsDelegate
    }

    /// Increments the input ID used to identify if the suggest results from an
    /// extension are current.
    pub fn increment_input_id(&mut self) {}

    /// Returns true if an extension is enabled. The dummy has no extensions.
    pub fn is_enabled_extension(&self, _extension_id: &str) -> bool {
        false
    }

    /// Handles the extensions portion of `KeywordProvider::Start()`. Returns
    /// true if this delegate should stay in extension keyword mode. The dummy
    /// returns false.
    pub fn start<Input: ?Sized, TemplateUrl: ?Sized>(
        &mut self,
        _input: &Input,
        _minimal_changes: bool,
        _template_url: Option<&TemplateUrl>,
        _remaining_input: &[u16],
    ) -> bool {
        false
    }

    /// Tells the extension with `extension_id` that the user typed the omnibox
    /// keyword.
    pub fn enter_extension_keyword_mode(&mut self, _extension_id: &str) {}

    /// If an extension previously entered extension keyword mode, exits
    /// extension keyword mode.
    pub fn maybe_end_extension_keyword_mode(&mut self) {}

    /// Called when the user asks to delete a match an extension previously
    /// marked deletable.
    pub fn delete_suggestion<TemplateUrl: ?Sized>(
        &mut self,
        _template_url: Option<&TemplateUrl>,
        _suggestion_text: &[u16],
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dummy_does_nothing() {
        let mut delegate = KeywordExtensionsDelegate::new();
        delegate.increment_input_id();
        assert!(!delegate.is_enabled_extension("extension"));
        assert!(!delegate.start::<(), ()>(&(), false, None, &[]));
        delegate.enter_extension_keyword_mode("extension");
        delegate.maybe_end_extension_keyword_mode();
        delegate.delete_suggestion::<()>(None, &[]);
    }
}
