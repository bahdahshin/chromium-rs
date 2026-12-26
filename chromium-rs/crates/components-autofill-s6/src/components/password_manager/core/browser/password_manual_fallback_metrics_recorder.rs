// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_manual_fallback_metrics_recorder.h`
//! and `.cc`.
//!
//! The C++ records to the global UMA histograms. This port records to the
//! [`Histograms`] handle given to [`PasswordManualFallbackMetricsRecorder::new`].
//! The C++ emits the metrics in its destructor, and so does this port, in
//! `Drop`.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContextMenuEntryState {
    NotShown = 0,
    Shown = 1,
    Accepted = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SuggestionState {
    NotShown = 0,
    Shown = 1,
    Filled = 2,
}

/// `PasswordManualFallbackMetricsRecorder`: records how the manual fallback
/// (the context menu entry and the suggestions) was used, and emits the metrics
/// when it is dropped.
pub struct PasswordManualFallbackMetricsRecorder {
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    latency_duration_start: Time,
    // Tracks if the manual fallback context menu entry was shown or accepted.
    not_classified_as_target_filling_context_menu_state: ContextMenuEntryState,
    classified_as_target_filling_context_menu_state: ContextMenuEntryState,
    // Tracks if suggestions were shown/filled.
    not_classified_as_target_filling_suggestion_state: SuggestionState,
    classified_as_target_filling_suggestion_state: SuggestionState,
}

impl PasswordManualFallbackMetricsRecorder {
    /// Creates a recorder that records to `histograms`. `clock` gives the time
    /// that `data_fetching_started` records.
    pub fn new(histograms: Histograms, clock: Rc<dyn Clock>) -> Self {
        Self {
            histograms,
            clock,
            latency_duration_start: Time::default(),
            not_classified_as_target_filling_context_menu_state: ContextMenuEntryState::NotShown,
            classified_as_target_filling_context_menu_state: ContextMenuEntryState::NotShown,
            not_classified_as_target_filling_suggestion_state: SuggestionState::NotShown,
            classified_as_target_filling_suggestion_state: SuggestionState::NotShown,
        }
    }

    /// Assigns the current time to the start of the latency measurement.
    pub fn data_fetching_started(&mut self) {
        self.latency_duration_start = self.clock.now();
    }

    /// Called when a suggestion is shown.
    pub fn on_did_show_suggestions(&mut self, classified_as_target_filling_password: bool) {
        let state = self.suggestion_state_mut(classified_as_target_filling_password);
        if *state != SuggestionState::Filled {
            *state = SuggestionState::Shown;
        }
    }

    /// Called when a suggestion is filled.
    pub fn on_did_fill_suggestion(&mut self, classified_as_target_filling_password: bool) {
        *self.suggestion_state_mut(classified_as_target_filling_password) = SuggestionState::Filled;
    }

    /// Called when the context menu was opened on a qualifying field.
    /// `classified_as_target_filling_password` is true if the triggering field is
    /// classified as a username or a password field.
    pub fn context_menu_entry_shown(&mut self, classified_as_target_filling_password: bool) {
        let state = self.context_menu_state_mut(classified_as_target_filling_password);
        if *state != ContextMenuEntryState::Accepted {
            *state = ContextMenuEntryState::Shown;
        }
    }

    /// Called when the fallback entry was accepted (not just hovered).
    /// `classified_as_target_filling_password` is true if the triggering field is
    /// classified as a username or a password field.
    pub fn context_menu_entry_accepted(&mut self, classified_as_target_filling_password: bool) {
        *self.context_menu_state_mut(classified_as_target_filling_password) =
            ContextMenuEntryState::Accepted;
    }

    fn context_menu_state_mut(&mut self, classified: bool) -> &mut ContextMenuEntryState {
        if classified {
            &mut self.classified_as_target_filling_context_menu_state
        } else {
            &mut self.not_classified_as_target_filling_context_menu_state
        }
    }

    fn suggestion_state_mut(&mut self, classified: bool) -> &mut SuggestionState {
        if classified {
            &mut self.classified_as_target_filling_suggestion_state
        } else {
            &mut self.not_classified_as_target_filling_suggestion_state
        }
    }

    /// If the context menu was used according to `state`, emits whether the entry
    /// was accepted into the explicit triggering metric of `bucket`.
    fn emit_explicitly_triggered_metric(&self, state: ContextMenuEntryState, bucket: &str) {
        if state == ContextMenuEntryState::NotShown {
            return;
        }
        let was_accepted = state == ContextMenuEntryState::Accepted;
        self.histograms.record(
            &format!("Autofill.ManualFallback.ExplicitlyTriggered.{bucket}.Password"),
            i64::from(was_accepted),
        );
    }

    /// If suggestions were shown, emits whether the entry was filled into the
    /// fill-after-suggestion metric of `bucket`.
    fn emit_fill_after_suggestion_metric(&self, state: SuggestionState, bucket: &str) {
        if state == SuggestionState::NotShown {
            return;
        }
        self.histograms.record(
            &format!("Autofill.Funnel.{bucket}.FillAfterSuggestion.Password"),
            i64::from(state == SuggestionState::Filled),
        );
    }
}

impl Drop for PasswordManualFallbackMetricsRecorder {
    fn drop(&mut self) {
        self.emit_explicitly_triggered_metric(
            self.classified_as_target_filling_context_menu_state,
            "ClassifiedAsTargetFilling",
        );
        self.emit_explicitly_triggered_metric(
            self.not_classified_as_target_filling_context_menu_state,
            "NotClassifiedAsTargetFilling",
        );
        self.emit_fill_after_suggestion_metric(
            self.classified_as_target_filling_suggestion_state,
            "ClassifiedAsTargetFilling",
        );
        self.emit_fill_after_suggestion_metric(
            self.not_classified_as_target_filling_suggestion_state,
            "NotClassifiedAsTargetFilling",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;

    fn recorder() -> (PasswordManualFallbackMetricsRecorder, Histograms) {
        let histograms = Histograms::default();
        let clock: Rc<dyn Clock> = Rc::new(TaskQueue::default());
        (
            PasswordManualFallbackMetricsRecorder::new(histograms.clone(), clock),
            histograms,
        )
    }

    #[test]
    fn nothing_recorded_without_events() {
        let (recorder, histograms) = recorder();
        drop(recorder);
        assert_eq!(
            histograms.total(
                "Autofill.ManualFallback.ExplicitlyTriggered.ClassifiedAsTargetFilling.Password"
            ),
            0
        );
        assert_eq!(
            histograms
                .total("Autofill.Funnel.NotClassifiedAsTargetFilling.FillAfterSuggestion.Password"),
            0
        );
    }

    #[test]
    fn context_menu_accepted_is_emitted_on_drop() {
        let (mut recorder, histograms) = recorder();
        recorder.context_menu_entry_shown(true);
        recorder.context_menu_entry_accepted(true);
        recorder.context_menu_entry_shown(false);
        drop(recorder);
        assert_eq!(
            histograms.samples(
                "Autofill.ManualFallback.ExplicitlyTriggered.ClassifiedAsTargetFilling.Password"
            ),
            vec![1]
        );
        assert_eq!(
            histograms.samples(
                "Autofill.ManualFallback.ExplicitlyTriggered.NotClassifiedAsTargetFilling.Password"
            ),
            vec![0]
        );
    }

    #[test]
    fn shown_does_not_override_accepted() {
        let (mut recorder, histograms) = recorder();
        recorder.context_menu_entry_accepted(false);
        recorder.context_menu_entry_shown(false);
        recorder.on_did_show_suggestions(true);
        recorder.on_did_fill_suggestion(true);
        recorder.on_did_show_suggestions(true);
        drop(recorder);
        assert_eq!(
            histograms.samples(
                "Autofill.ManualFallback.ExplicitlyTriggered.NotClassifiedAsTargetFilling.Password"
            ),
            vec![1]
        );
        assert_eq!(
            histograms
                .samples("Autofill.Funnel.ClassifiedAsTargetFilling.FillAfterSuggestion.Password"),
            vec![1]
        );
    }

    #[test]
    fn suggestion_shown_without_fill_is_recorded_as_not_filled() {
        let (mut recorder, histograms) = recorder();
        recorder.on_did_show_suggestions(false);
        drop(recorder);
        assert_eq!(
            histograms.samples(
                "Autofill.Funnel.NotClassifiedAsTargetFilling.FillAfterSuggestion.Password"
            ),
            vec![0]
        );
    }
}
