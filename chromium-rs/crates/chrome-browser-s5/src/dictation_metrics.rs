// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/dictation/metrics.{h,cc}`.
//!
//! The C++ code writes to the global UMA histograms and to the user action log.
//! Here both are thread-local: [`histograms`] returns the samples recorded on the
//! current thread, and [`user_actions`] the user actions, in order. Each sample
//! is the number that C++ records: the enum value, 0 or 1 for a boolean, and
//! milliseconds for a time. Bucket limits are not applied.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// `dictation::kFirstRunExitStatusHistogramName`.
pub const FIRST_RUN_EXIT_STATUS_HISTOGRAM_NAME: &str = "VoiceTyping.FirstRunExitStatus";
/// `dictation::kIsEnabledOnProfileInitHistogramName`.
pub const IS_ENABLED_ON_PROFILE_INIT_HISTOGRAM_NAME: &str = "VoiceTyping.IsEnabledOnProfileInit";
/// `dictation::kPageContextEligibilityHistogramName`.
pub const PAGE_CONTEXT_ELIGIBILITY_HISTOGRAM_NAME: &str = "VoiceTyping.PageContextEligibility";
/// `dictation::kSessionStartSourceHistogramName`.
pub const SESSION_START_SOURCE_HISTOGRAM_NAME: &str = "VoiceTyping.SessionStartSource";
/// `dictation::kSessionUrlCategoryHistogramName`.
pub const SESSION_URL_CATEGORY_HISTOGRAM_NAME: &str = "VoiceTyping.SessionUrlCategory";
/// `dictation::kStreamStartTriggerHistogramName`.
pub const STREAM_START_TRIGGER_HISTOGRAM_NAME: &str = "VoiceTyping.StreamStartTrigger";
/// `dictation::kStreamExitReasonHistogramName`.
pub const STREAM_EXIT_REASON_HISTOGRAM_NAME: &str = "VoiceTyping.StreamExitReason";
/// `dictation::kStreamStartLatencyHistogramName`.
pub const STREAM_START_LATENCY_HISTOGRAM_NAME: &str = "VoiceTyping.StreamStartLatency";
/// `dictation::kStreamAbandonedBeforeListeningHistogramName`.
pub const STREAM_ABANDONED_BEFORE_LISTENING_HISTOGRAM_NAME: &str =
    "VoiceTyping.StreamAbandonedBeforeListening";
/// `dictation::kContextMenuInvocationActionName`.
pub const CONTEXT_MENU_INVOCATION_ACTION_NAME: &str = "VoiceTyping.ContextMenuInvocation";
/// `dictation::kHotkeyInvocationActionName`.
pub const HOTKEY_INVOCATION_ACTION_NAME: &str = "VoiceTyping.HotkeyInvocation";
/// `dictation::kSelectionOverlayInvocationActionName`.
pub const SELECTION_OVERLAY_INVOCATION_ACTION_NAME: &str = "VoiceTyping.SelectionOverlayInvocation";
/// `dictation::kFirstRunExperienceAcceptedActionName`.
pub const FIRST_RUN_EXPERIENCE_ACCEPTED_ACTION_NAME: &str =
    "VoiceTyping.FirstRunExperience.Accepted";
/// `dictation::kFirstRunExperienceDismissedActionName`.
pub const FIRST_RUN_EXPERIENCE_DISMISSED_ACTION_NAME: &str =
    "VoiceTyping.FirstRunExperience.Dismissed";
/// `dictation::kStreamListeningActionName`.
pub const STREAM_LISTENING_ACTION_NAME: &str = "VoiceTyping.Stream.Listening";
/// `dictation::kStreamCancelledActionName`.
pub const STREAM_CANCELLED_ACTION_NAME: &str = "VoiceTyping.Stream.Cancelled";
/// `dictation::kTextCommittedActionName`.
pub const TEXT_COMMITTED_ACTION_NAME: &str = "VoiceTyping.TextCommitted";
/// `dictation::kTextNoneActionName`.
pub const TEXT_NONE_ACTION_NAME: &str = "VoiceTyping.TextNone";

/// `dictation::DictationFirstRunExitStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationFirstRunExitStatus {
    /// User accepted or allowed dictation.
    Completed = 0,
    /// User clicked "No thanks" or cancel, or pressed Esc.
    Cancelled = 1,
    /// Started session elsewhere, closed the tab, etc.
    Abandoned = 2,
}

impl DictationFirstRunExitStatus {
    pub const MAX_VALUE: Self = Self::Abandoned;
}

/// `dictation::DictationSessionEntryPoint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationSessionEntryPoint {
    ContextMenu = 0,
    HotkeyToggle = 1,
    SelectionOverlay = 2,
}

impl DictationSessionEntryPoint {
    pub const MAX_VALUE: Self = Self::SelectionOverlay;
}

/// `dictation::DictationUrlCategory`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationUrlCategory {
    /// Standard web page loaded in a browser tab.
    Web = 0,
    /// Gemini in Chrome UI surface.
    Glic = 1,
    /// Chrome WebUI surface.
    WebUi = 2,
}

impl DictationUrlCategory {
    pub const MAX_VALUE: Self = Self::WebUi;
}

/// `dictation::DictationStreamStartTrigger`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationStreamStartTrigger {
    /// The initial stream created when a session is first started.
    SessionStart = 0,
    /// The stream was started by clicking the "Start" button in the bubble UI.
    StartButton = 1,
    /// The stream was started by the user moving focus into a new input box.
    FocusChange = 2,
    /// The stream was started from the context menu while a session was open.
    ContextMenuExistingSession = 3,
    /// The stream was started by the hotkey while a session was open.
    HotkeyToggleExistingSession = 4,
}

impl DictationStreamStartTrigger {
    pub const MAX_VALUE: Self = Self::HotkeyToggleExistingSession;
}

/// `dictation::DictationStreamExitStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationStreamExitStatus {
    /// Explicit user completion: "Done", the hotkey toggled off, or Esc or Enter
    /// during listening.
    UserDone = 0,
    /// Explicit user cancellation: "X" or "Cancel".
    UserCancelled = 1,
    /// Natural timeout or workflow action: silence, tab switch, focus change,
    /// user typing, or a new session.
    AutoDone = 2,
    /// Abrupt stream destruction before stop.
    AutoCancelled = 3,
    /// Server-sent speech recognition error or failure.
    SpeechError = 4,
}

impl DictationStreamExitStatus {
    pub const MAX_VALUE: Self = Self::SpeechError;
}

/// `dictation::DictationPageContextEligibility`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DictationPageContextEligibility {
    /// The page passed all checks and page context was allowed.
    Eligible = 0,
    /// Blocked by the Optimization Guide DICTATION_ELIGIBLE hint check.
    HintIneligible = 1,
    /// Blocked by the CSE/IRM PageContextEligibility check.
    CseIrmIneligible = 2,
}

impl DictationPageContextEligibility {
    pub const MAX_VALUE: Self = Self::CseIrmIneligible;
}

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
    static USER_ACTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The histogram samples that this thread has recorded. The clone shares the same
/// samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// The user actions that this thread has recorded, in order.
pub fn user_actions() -> Vec<String> {
    USER_ACTIONS.with(|actions| actions.borrow().clone())
}

// Stands in for the `base::UmaHistogram*` functions.
fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

// Stands in for `base::RecordAction(base::UserMetricsAction(name))`.
fn record_action(name: &str) {
    USER_ACTIONS.with(|actions| actions.borrow_mut().push(name.to_owned()));
}

/// `RecordDictationFirstRunExitStatus`.
pub fn record_dictation_first_run_exit_status(status: DictationFirstRunExitStatus) {
    record(FIRST_RUN_EXIT_STATUS_HISTOGRAM_NAME, status as i64);
    match status {
        DictationFirstRunExitStatus::Completed => {
            record_action(FIRST_RUN_EXPERIENCE_ACCEPTED_ACTION_NAME)
        }
        DictationFirstRunExitStatus::Cancelled => {
            record_action(FIRST_RUN_EXPERIENCE_DISMISSED_ACTION_NAME)
        }
        DictationFirstRunExitStatus::Abandoned => {}
    }
}

/// `RecordDictationIsEnabledOnProfileInit`.
pub fn record_dictation_is_enabled_on_profile_init(is_enabled: bool) {
    record(
        IS_ENABLED_ON_PROFILE_INIT_HISTOGRAM_NAME,
        i64::from(is_enabled),
    );
}

/// `RecordDictationPageContextEligibility`.
pub fn record_dictation_page_context_eligibility(status: DictationPageContextEligibility) {
    record(PAGE_CONTEXT_ELIGIBILITY_HISTOGRAM_NAME, status as i64);
}

/// `RecordDictationSessionStartSource`.
pub fn record_dictation_session_start_source(entry_point: DictationSessionEntryPoint) {
    record(SESSION_START_SOURCE_HISTOGRAM_NAME, entry_point as i64);
    match entry_point {
        DictationSessionEntryPoint::ContextMenu => {
            record_action(CONTEXT_MENU_INVOCATION_ACTION_NAME)
        }
        DictationSessionEntryPoint::HotkeyToggle => record_action(HOTKEY_INVOCATION_ACTION_NAME),
        DictationSessionEntryPoint::SelectionOverlay => {
            record_action(SELECTION_OVERLAY_INVOCATION_ACTION_NAME)
        }
    }
}

/// `RecordDictationSessionUrlCategory`.
pub fn record_dictation_session_url_category(category: DictationUrlCategory) {
    record(SESSION_URL_CATEGORY_HISTOGRAM_NAME, category as i64);
}

/// `RecordDictationStreamStartTrigger`.
pub fn record_dictation_stream_start_trigger(trigger: DictationStreamStartTrigger) {
    record(STREAM_START_TRIGGER_HISTOGRAM_NAME, trigger as i64);
}

/// `RecordDictationStreamExitStatus`.
pub fn record_dictation_stream_exit_status(status: DictationStreamExitStatus) {
    record(STREAM_EXIT_REASON_HISTOGRAM_NAME, status as i64);
}

/// `RecordDictationStreamStartLatency`. Records the latency in milliseconds.
pub fn record_dictation_stream_start_latency(latency: TimeDelta) {
    record(STREAM_START_LATENCY_HISTOGRAM_NAME, latency.in_millis());
    record_action(STREAM_LISTENING_ACTION_NAME);
}

/// `RecordDictationStreamAbandonedBeforeListening`. Records the elapsed time in
/// milliseconds.
pub fn record_dictation_stream_abandoned_before_listening(elapsed: TimeDelta) {
    record(
        STREAM_ABANDONED_BEFORE_LISTENING_HISTOGRAM_NAME,
        elapsed.in_millis(),
    );
    record_action(STREAM_CANCELLED_ACTION_NAME);
}

/// `RecordDictationTextCommitted`.
pub fn record_dictation_text_committed() {
    record_action(TEXT_COMMITTED_ACTION_NAME);
}

/// `RecordDictationTextNone`.
pub fn record_dictation_text_none() {
    record_action(TEXT_NONE_ACTION_NAME);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_status_records_histogram_and_action() {
        record_dictation_first_run_exit_status(DictationFirstRunExitStatus::Completed);
        record_dictation_first_run_exit_status(DictationFirstRunExitStatus::Cancelled);
        record_dictation_first_run_exit_status(DictationFirstRunExitStatus::Abandoned);
        assert_eq!(
            vec![0, 1, 2],
            histograms().samples(FIRST_RUN_EXIT_STATUS_HISTOGRAM_NAME)
        );
        assert_eq!(
            vec![
                "VoiceTyping.FirstRunExperience.Accepted".to_owned(),
                "VoiceTyping.FirstRunExperience.Dismissed".to_owned(),
            ],
            user_actions()
        );
    }

    #[test]
    fn boolean_and_enum_samples() {
        record_dictation_is_enabled_on_profile_init(true);
        record_dictation_is_enabled_on_profile_init(false);
        record_dictation_page_context_eligibility(
            DictationPageContextEligibility::CseIrmIneligible,
        );
        record_dictation_session_start_source(DictationSessionEntryPoint::SelectionOverlay);
        record_dictation_session_url_category(DictationUrlCategory::WebUi);
        record_dictation_stream_start_trigger(
            DictationStreamStartTrigger::HotkeyToggleExistingSession,
        );
        record_dictation_stream_exit_status(DictationStreamExitStatus::SpeechError);
        let all = histograms();
        assert_eq!(
            vec![1, 0],
            all.samples(IS_ENABLED_ON_PROFILE_INIT_HISTOGRAM_NAME)
        );
        assert_eq!(
            vec![2],
            all.samples(PAGE_CONTEXT_ELIGIBILITY_HISTOGRAM_NAME)
        );
        assert_eq!(vec![2], all.samples(SESSION_START_SOURCE_HISTOGRAM_NAME));
        assert_eq!(vec![2], all.samples(SESSION_URL_CATEGORY_HISTOGRAM_NAME));
        assert_eq!(vec![4], all.samples(STREAM_START_TRIGGER_HISTOGRAM_NAME));
        assert_eq!(vec![4], all.samples(STREAM_EXIT_REASON_HISTOGRAM_NAME));
    }

    #[test]
    fn times_are_recorded_in_milliseconds_with_actions() {
        record_dictation_stream_start_latency(TimeDelta::from_millis(250));
        record_dictation_stream_abandoned_before_listening(TimeDelta::from_millis(1200));
        assert_eq!(
            vec![250],
            histograms().samples(STREAM_START_LATENCY_HISTOGRAM_NAME)
        );
        assert_eq!(
            vec![1200],
            histograms().samples(STREAM_ABANDONED_BEFORE_LISTENING_HISTOGRAM_NAME)
        );
        assert_eq!(
            vec![
                "VoiceTyping.Stream.Listening".to_owned(),
                "VoiceTyping.Stream.Cancelled".to_owned(),
            ],
            user_actions()
        );
    }

    #[test]
    fn text_actions() {
        record_dictation_text_committed();
        record_dictation_text_none();
        assert_eq!(
            vec![
                "VoiceTyping.TextCommitted".to_owned(),
                "VoiceTyping.TextNone".to_owned(),
            ],
            user_actions()
        );
    }
}
