// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/browser/translate_trigger_decision.h` and
//! `.cc`.

/// A stand-in for `base::i18n::LanguageTag`, which no crate has yet. It keeps
/// the text of the tag, such as `und` or `zh-Hans`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageTag(String);

impl LanguageTag {
    /// `base::i18n::GetKnownLanguageTag`: the tag with this text.
    pub fn known(tag: &str) -> Self {
        Self(tag.to_owned())
    }

    /// The text of the tag.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `TranslateTriggerDecision`: what the triggers of translation allow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslateTriggerDecision {
    pub ranker_events: Vec<i32>,
    pub auto_translate_target: String,
    pub href_translate_source: String,
    pub href_translate_target: String,
    pub predefined_translate_source: LanguageTag,
    pub predefined_translate_target: Option<LanguageTag>,

    // These fields are private because they should only be set one way. They
    // filter "blocklist" outcomes, so for example once `can_show_ui` is set to
    // false, it shouldn't be reset to true.
    can_auto_translate: bool,
    can_show_ui: bool,
    can_auto_href_translate: bool,
    can_show_href_translate_ui: bool,
    should_force_auto_translate: bool,
    /// Whether the UI should be shown for a predefined target language which was
    /// set via SetPredefinedTargetLanguage call.
    can_show_predefined_language_translate_ui: bool,
    can_auto_translate_for_predefined_language: bool,
    should_suppress_from_ranker: bool,
    is_in_language_blocklist: bool,
    is_in_site_blocklist: bool,
}

impl Default for TranslateTriggerDecision {
    /// `TranslateTriggerDecision()`.
    fn default() -> Self {
        Self {
            ranker_events: Vec::new(),
            auto_translate_target: String::new(),
            href_translate_source: String::new(),
            href_translate_target: String::new(),
            predefined_translate_source: LanguageTag::known("und"),
            predefined_translate_target: None,
            can_auto_translate: true,
            can_show_ui: true,
            can_auto_href_translate: true,
            can_show_href_translate_ui: true,
            should_force_auto_translate: false,
            can_show_predefined_language_translate_ui: true,
            can_auto_translate_for_predefined_language: true,
            should_suppress_from_ranker: false,
            is_in_language_blocklist: false,
            is_in_site_blocklist: false,
        }
    }
}

impl TranslateTriggerDecision {
    /// `PreventAllTriggering`.
    pub fn prevent_all_triggering(&mut self) {
        self.can_auto_translate = false;
        self.can_show_ui = false;
        self.can_auto_href_translate = false;
        self.can_show_href_translate_ui = false;
        self.can_show_predefined_language_translate_ui = false;
        self.can_auto_translate_for_predefined_language = false;
    }

    /// `PreventAutoTranslate`.
    pub fn prevent_auto_translate(&mut self) {
        self.can_auto_translate = false;
    }

    /// `ForceAutoTranslate`.
    pub fn force_auto_translate(&mut self) {
        self.should_force_auto_translate = true;
    }

    /// `can_auto_translate()`.
    pub fn can_auto_translate(&self) -> bool {
        self.can_auto_translate || self.should_force_auto_translate
    }

    /// `PreventShowingUI`.
    pub fn prevent_showing_ui(&mut self) {
        self.can_show_ui = false;
    }

    /// `can_show_ui()`.
    pub fn can_show_ui(&self) -> bool {
        self.can_show_ui
    }

    /// `PreventAutoHrefTranslate`.
    pub fn prevent_auto_href_translate(&mut self) {
        self.can_auto_href_translate = false;
    }

    /// `can_auto_href_translate()`.
    pub fn can_auto_href_translate(&self) -> bool {
        self.can_auto_href_translate
    }

    /// `PreventShowingHrefTranslateUI`.
    pub fn prevent_showing_href_translate_ui(&mut self) {
        self.can_show_href_translate_ui = false;
    }

    /// `can_show_href_translate_ui()`.
    pub fn can_show_href_translate_ui(&self) -> bool {
        self.can_show_href_translate_ui
    }

    /// `PreventShowingPredefinedLanguageTranslateUI`.
    pub fn prevent_showing_predefined_language_translate_ui(&mut self) {
        self.can_show_predefined_language_translate_ui = false;
    }

    /// `can_show_predefined_language_translate_ui()`.
    pub fn can_show_predefined_language_translate_ui(&self) -> bool {
        self.can_show_predefined_language_translate_ui
    }

    /// `PreventPredefinedLanguageAutoTranslate`.
    pub fn prevent_predefined_language_auto_translate(&mut self) {
        self.can_auto_translate_for_predefined_language = false;
    }

    /// `can_auto_translate_for_predefined_language()`.
    pub fn can_auto_translate_for_predefined_language(&self) -> bool {
        self.can_auto_translate_for_predefined_language
    }

    /// `SetIsInLanguageBlocklist`.
    pub fn set_is_in_language_blocklist(&mut self) {
        self.is_in_language_blocklist = true;
    }

    /// `is_in_language_blocklist()`.
    pub fn is_in_language_blocklist(&self) -> bool {
        self.is_in_language_blocklist
    }

    /// `SetIsInSiteBlocklist`.
    pub fn set_is_in_site_blocklist(&mut self) {
        self.is_in_site_blocklist = true;
    }

    /// `is_in_site_blocklist()`.
    pub fn is_in_site_blocklist(&self) -> bool {
        self.is_in_site_blocklist
    }

    /// `SuppressFromRanker`.
    pub fn suppress_from_ranker(&mut self) {
        self.should_suppress_from_ranker = true;
    }

    /// `should_suppress_from_ranker()`.
    pub fn should_suppress_from_ranker(&self) -> bool {
        self.should_suppress_from_ranker
    }

    /// `will_force_auto_translate()`.
    pub fn will_force_auto_translate(&self) -> bool {
        self.should_force_auto_translate
    }

    /// `IsTriggeringPossible`.
    pub fn is_triggering_possible(&self) -> bool {
        self.can_auto_translate() || self.can_show_ui
    }

    /// `ShouldAutoTranslate`.
    pub fn should_auto_translate(&self) -> bool {
        self.can_auto_translate()
    }

    /// `ShouldShowUI`: true if showing the UI is allowed, and auto translation is
    /// not chosen over it, and the ranker does not suppress it.
    pub fn should_show_ui(&self) -> bool {
        !self.can_auto_translate() && self.can_show_ui && !self.should_suppress_from_ranker
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_cpp() {
        let decision = TranslateTriggerDecision::default();
        assert!(decision.can_auto_translate());
        assert!(decision.can_show_ui());
        assert!(decision.can_auto_href_translate());
        assert!(decision.can_show_href_translate_ui());
        assert!(decision.can_show_predefined_language_translate_ui());
        assert!(decision.can_auto_translate_for_predefined_language());
        assert!(!decision.will_force_auto_translate());
        assert!(!decision.should_suppress_from_ranker());
        assert!(!decision.is_in_language_blocklist());
        assert!(!decision.is_in_site_blocklist());
        assert_eq!(decision.predefined_translate_source.as_str(), "und");
        assert_eq!(decision.predefined_translate_target, None);
        assert!(decision.ranker_events.is_empty());
    }

    #[test]
    fn prevent_all_triggering_turns_every_trigger_off() {
        let mut decision = TranslateTriggerDecision::default();
        decision.prevent_all_triggering();
        assert!(!decision.can_auto_translate());
        assert!(!decision.can_show_ui());
        assert!(!decision.can_auto_href_translate());
        assert!(!decision.can_show_href_translate_ui());
        assert!(!decision.can_show_predefined_language_translate_ui());
        assert!(!decision.can_auto_translate_for_predefined_language());
        assert!(!decision.is_triggering_possible());
        assert!(!decision.should_show_ui());
    }

    #[test]
    fn force_auto_translate_wins_over_prevent() {
        let mut decision = TranslateTriggerDecision::default();
        decision.prevent_auto_translate();
        assert!(!decision.can_auto_translate());
        decision.force_auto_translate();
        assert!(decision.can_auto_translate());
        assert!(decision.will_force_auto_translate());
        assert!(decision.should_auto_translate());
        // Auto translation is chosen, so the UI is not shown.
        assert!(!decision.should_show_ui());
    }

    #[test]
    fn show_ui_needs_no_auto_translate_and_no_suppression() {
        let mut decision = TranslateTriggerDecision::default();
        assert!(!decision.should_show_ui());
        decision.prevent_auto_translate();
        assert!(decision.should_show_ui());
        decision.suppress_from_ranker();
        assert!(!decision.should_show_ui());
    }

    #[test]
    fn prevent_showing_ui_keeps_auto_translate_possible() {
        let mut decision = TranslateTriggerDecision::default();
        decision.prevent_showing_ui();
        assert!(!decision.can_show_ui());
        assert!(decision.is_triggering_possible());
        decision.prevent_auto_translate();
        assert!(!decision.is_triggering_possible());
    }

    #[test]
    fn blocklist_flags_are_set_once() {
        let mut decision = TranslateTriggerDecision::default();
        decision.set_is_in_language_blocklist();
        decision.set_is_in_site_blocklist();
        assert!(decision.is_in_language_blocklist());
        assert!(decision.is_in_site_blocklist());
    }

    #[test]
    fn predefined_language_flags() {
        let mut decision = TranslateTriggerDecision::default();
        decision.prevent_predefined_language_auto_translate();
        decision.prevent_showing_predefined_language_translate_ui();
        decision.prevent_auto_href_translate();
        decision.prevent_showing_href_translate_ui();
        assert!(!decision.can_auto_translate_for_predefined_language());
        assert!(!decision.can_show_predefined_language_translate_ui());
        assert!(!decision.can_auto_href_translate());
        assert!(!decision.can_show_href_translate_ui());
    }
}
