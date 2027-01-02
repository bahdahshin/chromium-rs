// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/compose/core/browser/compose_metrics.{h,cc}`.
//!
//! The C++ functions record to the global UMA and UKM systems. Here the
//! histogram samples go to a [`Histograms`] that the caller passes in, and the
//! user actions go to a [`UserActionSink`]. The UKM entries go to the recorder
//! of the thread, as in C++.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder;
use services_tracing_s4::metrics_utils::get_exponential_bucket_min_for_counts_1000;

use crate::compose_enums::ComposeStatus;

// Compose histogram names.
pub const COMPOSE_DIALOG_INNER_TEXT_SHORTENED_BY: &str = "Compose.Dialog.InnerTextShortenedBy";
pub const COMPOSE_DIALOG_INNER_TEXT_SIZE: &str = "Compose.Dialog.InnerTextSize";
pub const COMPOSE_DIALOG_OPEN_LATENCY: &str = "Compose.Dialog.OpenLatency";
pub const COMPOSE_DIALOG_SELECTION_LENGTH: &str = "Compose.Dialog.SelectionLength";
pub const COMPOSE_REQUEST_REASON: &str = "Compose.Request.Reason";
pub const COMPOSE_REQUEST_DURATION_OK_SUFFIX: &str = ".Request.Duration.Ok";
pub const COMPOSE_REQUEST_DURATION_ERROR_SUFFIX: &str = ".Request.Duration.Error";
pub const COMPOSE_REQUEST_STATUS: &str = "Compose.Request.Status";
pub const COMPOSE_SESSION_COMPOSE_COUNT: &str = "Compose.Session.ComposeCount";
pub const COMPOSE_SESSION_CLOSE_REASON: &str = "Compose.Session.CloseReason";
pub const COMPOSE_SESSION_DIALOG_SHOWN_COUNT: &str = "Compose.Session.DialogShownCount";
pub const COMPOSE_SESSION_EVENT_COUNTS: &str = "Compose.Session.EventCounts";
pub const COMPOSE_SESSION_DURATION: &str = "Compose.Session.Duration";
pub const COMPOSE_SESSION_OVER_ONE_DAY: &str = "Compose.Session.Duration.OverOneDay";
pub const COMPOSE_SESSION_UNDO_COUNT: &str = "Compose.Session.UndoCount";
pub const COMPOSE_SESSION_UPDATE_INPUT_COUNT: &str = "Compose.Session.SubmitEditCount";
pub const COMPOSE_SHOW_STATUS: &str = "Compose.ContextMenu.ShowStatus";
pub const COMPOSE_MSBB_SESSION_CLOSE_REASON: &str = "Compose.Session.FRE.MSBB.CloseReason";
pub const COMPOSE_MSBB_SESSION_DIALOG_SHOWN_COUNT: &str =
    "Compose.Session.FRE.MSBB.DialogShownCount";
pub const COMPOSE_FIRST_RUN_SESSION_CLOSE_REASON: &str =
    "Compose.Session.FRE.Disclaimer.CloseReason";
pub const COMPOSE_FIRST_RUN_SESSION_DIALOG_SHOWN_COUNT: &str =
    "Compose.Session.FRE.Disclaimer.DialogShownCount";
pub const COMPOSE_CONTEXT_MENU_CTR: &str = "Compose.ContextMenu.CTR";
pub const COMPOSE_PROACTIVE_NUDGE_CTR: &str = "Compose.ProactiveNudge.CTR";
pub const COMPOSE_PROACTIVE_NUDGE_SHOW_STATUS: &str = "Compose.ProactiveNudge.ShowStatus";
pub const OPEN_COMPOSE_DIALOG_RESULT: &str = "Compose.ContextMenu.OpenComposeDialogResult";
pub const COMPOSE_START_SESSION_ENTRY_POINT: &str = "Compose.EntryPoint.SessionStart";
pub const COMPOSE_RESUME_SESSION_ENTRY_POINT: &str = "Compose.EntryPoint.SessionResume";

/// `kMaxSelectedTextLength` in UTF-16 bytes, divided by 2: the largest
/// selection length in code points that the selection histogram covers.
pub const MAX_SELECTION_SIZE: i64 = 51200 / 2;

/// Stands in for `base::RecordAction`, which records a user action globally.
pub trait UserActionSink {
    /// Records the action with this name, as `base::UserMetricsAction` does.
    fn record_action(&self, action: &str);
}

impl UserActionSink for std::cell::RefCell<Vec<String>> {
    fn record_action(&self, action: &str) {
        self.borrow_mut().push(action.to_owned());
    }
}

/// Converts a C++ `unsigned int` or `int` count to the sample that the
/// histogram receives: the C++ conversion keeps the low 32 bits.
fn int_sample(count: u32) -> i64 {
    i64::from(count as i32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeContextMenuCtrEvent {
    MenuItemDisplayed = 0,
    MenuItemClicked = 1,
}

impl ComposeContextMenuCtrEvent {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MenuItemClicked;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeRequestReason {
    FirstRequest = 0,
    RetryRequest = 1,
    UpdateRequest = 2,
    LengthShortenRequest = 3,
    LengthElaborateRequest = 4,
    ToneCasualRequest = 5,
    ToneFormalRequest = 6,
    FirstRequestPolishMode = 7,
    FirstRequestElaborateMode = 8,
    FirstRequestFormalizeMode = 9,
}

impl ComposeRequestReason {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FirstRequestFormalizeMode;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeFreOrMsbbSessionCloseReason {
    Abandoned = 0,
    CloseButtonPressed = 1,
    AckedOrAcceptedWithoutInsert = 2,
    AckedOrAcceptedWithInsert = 3,
    ReplacedWithNewSession = 4,
    ExceededMaxDuration = 5,
}

impl ComposeFreOrMsbbSessionCloseReason {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ExceededMaxDuration;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeSessionCloseReason {
    InsertedResponse = 0,
    CloseButtonPressed = 1,
    Abandoned = 2,
    ReplacedWithNewSession = 3,
    CanceledBeforeResponseReceived = 4,
    ExceededMaxDuration = 5,
    EndedAtFre = 6,
    AckedFreEndedAtMsbb = 7,
    EndedAtMsbb = 8,
}

impl ComposeSessionCloseReason {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::EndedAtMsbb;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeSessionEventTypes {
    MainDialogShown = 0,
    FREShown = 1,
    FREAccepted = 2,
    MSBBShown = 3,
    MSBBSettingsOpened = 4,
    MSBBEnabled = 5,
    StartedWithSelection = 6,
    CreateClicked = 7,
    UpdateClicked = 8,
    RetryClicked = 9,
    UndoClicked = 10,
    ShortenClicked = 11,
    ElaborateClicked = 12,
    CasualClicked = 13,
    FormalClicked = 14,
    ThumbsDown = 15,
    ThumbsUp = 16,
    InsertClicked = 17,
    CloseClicked = 18,
    EditClicked = 19,
    CancelEditClicked = 20,
    AnyModifierUsed = 21,
    RedoClicked = 22,
    ResultEdited = 23,
    EditedResultInserted = 24,
    SuccessfulRequest = 25,
    FailedRequest = 26,
    ComposeDialogOpened = 27,
}

impl ComposeSessionEventTypes {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ComposeDialogOpened;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeShowStatus {
    ShouldShow = 0,
    GenericBlocked = 1,
    IncompatibleFieldType = 2,
    SignedOut = 4,
    UnsupportedLanguage = 5,
    FormFieldInCrossOriginFrame = 6,
    PerUrlChecksFailed = 7,
    UserNotAllowedByOptimizationGuide = 8,
    NotComposeEligible = 9,
    IncorrectScheme = 10,
    FormFieldNestedInFencedFrame = 11,
    DisabledOnChromeOS = 13,
    AutocompleteOff = 14,
    WritingSuggestionsFalse = 15,
    ProactiveNudgeFeatureDisabled = 16,
    ProactiveNudgeDisabledGloballyByUserPreference = 17,
    ProactiveNudgeDisabledForSiteByUserPreference = 18,
    ProactiveNudgeDisabledByServerConfig = 19,
    ProactiveNudgeUnknownServerConfig = 20,
    ProactiveNudgeDisabledByMSBB = 22,
    ProactiveNudgeBlockedBySegmentationPlatform = 23,
    ComposeNotEnabledInCountry = 24,
    UndefinedCountry = 25,
}

impl ComposeShowStatus {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UndefinedCountry;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeNudgeCtrEvent {
    NudgeDisplayed = 0,
    DialogOpened = 1,
    UserDisabledProactiveNudge = 2,
    UserDisabledSite = 3,
    OpenSettings = 4,
}

impl ComposeNudgeCtrEvent {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::OpenSettings;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeEntryPoint {
    ContextMenu = 0,
    ProactiveNudge = 1,
    SavedStateNudge = 3,
    SavedStateNotification = 4,
}

impl ComposeEntryPoint {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SavedStateNotification;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EvalLocation {
    Server = 0,
    OnDevice = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SessionEvalLocation {
    None = 0,
    Server = 1,
    OnDevice = 2,
    Mixed = 3,
}

impl SessionEvalLocation {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Mixed;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComposeRequestFeedback {
    NoFeedback = 0,
    PositiveFeedback = 1,
    NegativeFeedback = 2,
    RequestError = 3,
}

impl ComposeRequestFeedback {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::RequestError;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProactiveNudgeDerivedEngagement {
    Ignored = 0,
    NudgeDisabledOnSingleSite = 1,
    NudgeDisabledOnAllSites = 2,
    OpenedComposeMinimalUse = 3,
    GeneratedComposeSuggestion = 4,
    AcceptedComposeSuggestion = 5,
}

impl ProactiveNudgeDerivedEngagement {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AcceptedComposeSuggestion;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpenComposeDialogResult {
    Success = 0,
    NoChromeComposeClient = 1,
    NoRenderFrameHost = 2,
    NoContentAutofillDriver = 3,
    AutofillFormDataNotFound = 4,
    AutofillFormFieldDataNotFound = 5,
    NoWebContents = 6,
    FailedCreatingComposeDialogView = 7,
    AutofillFormDataNotFoundAfterSelectAll = 8,
}

impl OpenComposeDialogResult {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AutofillFormDataNotFoundAfterSelectAll;
}

/// `ComposeSessionEvents`: the counters and flags of one Compose session.
///
/// The C++ copy constructor and copy assignment are deleted, so this type is
/// not `Clone`.
#[derive(Debug, Default)]
pub struct ComposeSessionEvents {
    // Logging counters.
    /// Times we have opened Compose to any section (main, FRE, or MSBB).
    pub compose_dialog_open_count: u32,
    /// Times we have shown the Compose prompt (i.e. past the FRE & MSBB).
    pub compose_prompt_view_count: u32,
    /// The total number of Compose Requests for the session.
    pub compose_requests_count: u32,
    /// The total number of successful Compose requests.
    pub successful_requests_count: u32,
    /// The total number of Compose requests with an error.
    pub failed_requests_count: u32,
    /// Times we have shown the first run view.
    pub fre_view_count: u32,
    /// Times we have shown the view to enable MSBB.
    pub msbb_view_count: u32,
    /// Times the user has pressed "undo" this session.
    pub undo_count: u32,
    /// Times the user has pressed "redo" this session.
    pub redo_count: u32,
    /// Times the user has edited the result text this session.
    pub result_edit_count: u32,
    /// Compose request after input edited.
    pub update_input_count: u32,
    /// Times the user has pressed the "Retry" button.
    pub regenerate_count: u32,
    /// Times the user has picked the "Shorter" option.
    pub shorten_count: u32,
    /// Times the user has picked the "Elaborate" option.
    pub lengthen_count: u32,
    /// Times the user has picked the "Formal" option.
    pub formal_count: u32,
    /// Times the user has picked the "Casual" option.
    pub casual_count: u32,

    // Logging flags.
    /// True if the FRE was completed in the session.
    pub fre_completed_in_session: bool,
    /// True if the MSBB settings were opened.
    pub msbb_settings_opened: bool,
    /// True if the MSBB was enabled in the session.
    pub msbb_enabled_in_session: bool,

    /// True if the session started from the proactive nudge.
    pub started_with_proactive_nudge: bool,
    /// True if the session started with selected text.
    pub has_initial_text: bool,
    /// True if thumbs up was ever clicked during the session.
    pub has_thumbs_up: bool,
    /// True if thumbs down was ever clicked during the session.
    pub has_thumbs_down: bool,

    /// True if the results were eventually inserted back to the web page.
    pub inserted_results: bool,
    /// True if an edited result was eventually inserted back to the web page.
    pub edited_result_inserted: bool,
    /// True if the user closed the compose session via the "x" button.
    pub close_clicked: bool,
    /// True if the user has pressed the "Edit" button this session.
    pub did_click_edit: bool,
    /// True if the user has pressed "Cancel" on the editing view for this session.
    pub did_click_cancel_on_edit: bool,
    /// Number of on-device responses received.
    pub on_device_responses: u32,
    /// Number of server responses received.
    pub server_responses: u32,

    /// True if any compose response was filtered.
    pub session_contained_filtered_response: bool,
    /// True if any compose response contained error.
    pub session_contained_any_error: bool,
}

/// `PageUkmTracker`: records the page-level Compose UKM when it is dropped, if
/// any of the events below happened during its lifetime.
#[derive(Debug)]
pub struct PageUkmTracker {
    event_was_recorded: bool,
    menu_item_shown_count: u32,
    menu_item_clicked_count: u32,

    compose_text_inserted_count: u32,

    proactive_nudge_should_show_count: u32,
    proactive_nudge_shown_count: u32,
    proactive_nudge_opened_count: u32,

    proactive_nudge_disabled_globally: bool,
    proactive_nudge_disabled_for_site: bool,

    missing_form_data_count: u32,
    missing_form_field_data_count: u32,

    /// The `source_id` member of the C++ class.
    pub source_id: SourceId,
}

/// The exponential bucket of a count, as `ukm::GetExponentialBucketMinForCounts1000`.
fn exponential_bucket(count: u32) -> i64 {
    get_exponential_bucket_min_for_counts_1000(i64::from(count))
}

impl PageUkmTracker {
    /// The C++ constructor.
    pub fn new(source_id: SourceId) -> Self {
        Self {
            event_was_recorded: false,
            menu_item_shown_count: 0,
            menu_item_clicked_count: 0,
            compose_text_inserted_count: 0,
            proactive_nudge_should_show_count: 0,
            proactive_nudge_shown_count: 0,
            proactive_nudge_opened_count: 0,
            proactive_nudge_disabled_globally: false,
            proactive_nudge_disabled_for_site: false,
            missing_form_data_count: 0,
            missing_form_field_data_count: 0,
            source_id,
        }
    }

    /// The compose menu item was shown in a context menu.
    pub fn menu_item_shown(&mut self) {
        self.event_was_recorded = true;
        self.menu_item_shown_count = self.menu_item_shown_count.wrapping_add(1);
    }

    /// The compose menu item was clicked, opening Compose.
    pub fn menu_item_clicked(&mut self) {
        self.event_was_recorded = true;
        self.menu_item_clicked_count = self.menu_item_clicked_count.wrapping_add(1);
    }

    /// The composed text was accepted and inserted into the webpage by the user.
    pub fn compose_text_inserted(&mut self) {
        self.event_was_recorded = true;
        self.compose_text_inserted_count = self.compose_text_inserted_count.wrapping_add(1);
    }

    /// Records that the proactive nudge should show. Recorded anytime the
    /// proactive nudge could be shown even if the nudge is eventually blocked.
    pub fn compose_proactive_nudge_should_show(&mut self) {
        self.event_was_recorded = true;
        self.proactive_nudge_should_show_count =
            self.proactive_nudge_should_show_count.wrapping_add(1);
    }

    /// The compose proactive nudge was shown.
    pub fn proactive_nudge_shown(&mut self) {
        self.event_was_recorded = true;
        self.proactive_nudge_shown_count = self.proactive_nudge_shown_count.wrapping_add(1);
    }

    /// The compose proactive nudge was opened.
    pub fn proactive_nudge_opened(&mut self) {
        self.event_was_recorded = true;
        self.proactive_nudge_opened_count = self.proactive_nudge_opened_count.wrapping_add(1);
    }

    /// Marks that proactive nudge preferences were set globally during this page load.
    pub fn proactive_nudge_disabled_globally(&mut self) {
        self.event_was_recorded = true;
        self.proactive_nudge_disabled_globally = true;
    }

    /// Marks that proactive nudge preferences were set for this site during this page load.
    pub fn proactive_nudge_disabled_for_site(&mut self) {
        self.event_was_recorded = true;
        self.proactive_nudge_disabled_for_site = true;
    }

    /// The compose dialog was requested but not shown due to problems obtaining
    /// form data from Autofill.
    pub fn show_dialog_aborted_due_to_missing_form_data(&mut self) {
        self.event_was_recorded = true;
        self.missing_form_data_count = self.missing_form_data_count.wrapping_add(1);
    }

    /// The compose dialog was requested but not shown due to problems obtaining
    /// form field data from Autofill.
    pub fn show_dialog_aborted_due_to_missing_form_field_data(&mut self) {
        self.event_was_recorded = true;
        self.missing_form_field_data_count = self.missing_form_field_data_count.wrapping_add(1);
    }

    /// Records UKM if any of the above events happened during this object's
    /// lifetime. Called when the tracker is dropped.
    pub fn maybe_log_ukm(&self) {
        if !self.event_was_recorded {
            return;
        }

        let mut builder = UkmEntryBuilder::new(self.source_id, "Compose.PageEvents");
        builder
            .set_metric(
                "MenuItemShown",
                exponential_bucket(self.menu_item_shown_count),
            )
            .set_metric(
                "MenuItemClicked",
                exponential_bucket(self.menu_item_clicked_count),
            )
            .set_metric(
                "ComposeTextInserted",
                exponential_bucket(self.compose_text_inserted_count),
            )
            .set_metric(
                "ProactiveNudgeShouldShow",
                exponential_bucket(self.proactive_nudge_should_show_count),
            )
            .set_metric(
                "ProactiveNudgeShown",
                exponential_bucket(self.proactive_nudge_shown_count),
            )
            .set_metric(
                "ProactiveNudgeOpened",
                exponential_bucket(self.proactive_nudge_opened_count),
            )
            .set_metric(
                "ProactiveNudgeDisabledGlobally",
                i64::from(self.proactive_nudge_disabled_globally),
            )
            .set_metric(
                "ProactiveNudgeDisabledForSite",
                i64::from(self.proactive_nudge_disabled_for_site),
            )
            .set_metric(
                "MissingFormData",
                exponential_bucket(self.missing_form_data_count),
            )
            .set_metric(
                "MissingFormFieldData",
                exponential_bucket(self.missing_form_field_data_count),
            );
        let recorder = ukm_recorder::get();
        builder.record(recorder.as_deref());
    }
}

impl Drop for PageUkmTracker {
    /// The C++ destructor calls `MaybeLogUkm`.
    fn drop(&mut self) {
        self.maybe_log_ukm();
    }
}

/// The name of the eval location, used in histogram names.
fn eval_location_string(location: EvalLocation) -> &'static str {
    match location {
        EvalLocation::Server => "Server",
        EvalLocation::OnDevice => "OnDevice",
    }
}

fn has_acked_fre_or_accepted_msbb(reason: ComposeFreOrMsbbSessionCloseReason) -> bool {
    match reason {
        ComposeFreOrMsbbSessionCloseReason::AckedOrAcceptedWithoutInsert
        | ComposeFreOrMsbbSessionCloseReason::AckedOrAcceptedWithInsert => true,
        ComposeFreOrMsbbSessionCloseReason::CloseButtonPressed
        | ComposeFreOrMsbbSessionCloseReason::Abandoned
        | ComposeFreOrMsbbSessionCloseReason::ReplacedWithNewSession
        | ComposeFreOrMsbbSessionCloseReason::ExceededMaxDuration => false,
    }
}

/// `LogComposeContextMenuCtr`.
pub fn log_compose_context_menu_ctr(histograms: &Histograms, event: ComposeContextMenuCtrEvent) {
    histograms.record(COMPOSE_CONTEXT_MENU_CTR, event as i64);
}

/// `LogComposeContextMenuShowStatus`.
pub fn log_compose_context_menu_show_status(histograms: &Histograms, status: ComposeShowStatus) {
    histograms.record(COMPOSE_SHOW_STATUS, status as i64);
}

/// `LogComposeProactiveNudgeCtr`.
pub fn log_compose_proactive_nudge_ctr(histograms: &Histograms, event: ComposeNudgeCtrEvent) {
    histograms.record(COMPOSE_PROACTIVE_NUDGE_CTR, event as i64);
}

/// `LogComposeProactiveNudgeShowStatus`.
pub fn log_compose_proactive_nudge_show_status(histograms: &Histograms, status: ComposeShowStatus) {
    histograms.record(COMPOSE_PROACTIVE_NUDGE_SHOW_STATUS, status as i64);
}

/// `LogOpenComposeDialogResult`.
pub fn log_open_compose_dialog_result(histograms: &Histograms, result: OpenComposeDialogResult) {
    histograms.record(OPEN_COMPOSE_DIALOG_RESULT, result as i64);
}

/// `LogStartSessionEntryPoint`. Records the user action for the context menu
/// and the proactive nudge; the saved-state entry points record none.
pub fn log_start_session_entry_point(
    histograms: &Histograms,
    actions: &dyn UserActionSink,
    entry_point: ComposeEntryPoint,
) {
    histograms.record(COMPOSE_START_SESSION_ENTRY_POINT, entry_point as i64);

    match entry_point {
        ComposeEntryPoint::ContextMenu => {
            actions.record_action("Compose.StartedSession.ContextMenu");
        }
        ComposeEntryPoint::ProactiveNudge => {
            actions.record_action("Compose.StartedSession.ProactiveNudge");
        }
        ComposeEntryPoint::SavedStateNudge | ComposeEntryPoint::SavedStateNotification => {}
    }
}

/// `LogResumeSessionEntryPoint`.
pub fn log_resume_session_entry_point(histograms: &Histograms, entry_point: ComposeEntryPoint) {
    histograms.record(COMPOSE_RESUME_SESSION_ENTRY_POINT, entry_point as i64);
}

/// `LogComposeRequestReason(reason)`.
pub fn log_compose_request_reason(histograms: &Histograms, reason: ComposeRequestReason) {
    histograms.record(COMPOSE_REQUEST_REASON, reason as i64);
}

/// `LogComposeRequestReason(eval_location, reason)`.
pub fn log_compose_request_reason_for_location(
    histograms: &Histograms,
    eval_location: EvalLocation,
    reason: ComposeRequestReason,
) {
    histograms.record(
        &format!(
            "Compose.{}.Request.Reason",
            eval_location_string(eval_location)
        ),
        reason as i64,
    );
}

/// `LogComposeRequestStatus(status)`.
pub fn log_compose_request_status(histograms: &Histograms, status: ComposeStatus) {
    histograms.record(COMPOSE_REQUEST_STATUS, status as i64);
}

/// `LogComposeRequestStatus(eval_location, status)`.
pub fn log_compose_request_status_for_location(
    histograms: &Histograms,
    eval_location: EvalLocation,
    status: ComposeStatus,
) {
    histograms.record(
        &format!(
            "Compose.{}.Request.Status",
            eval_location_string(eval_location)
        ),
        status as i64,
    );
}

/// `LogComposeRequestDuration`. Records the duration in milliseconds, in the
/// location-agnostic histogram and in the one for `eval_location`.
pub fn log_compose_request_duration(
    histograms: &Histograms,
    duration: TimeDelta,
    eval_location: EvalLocation,
    is_ok: bool,
) {
    let suffix = if is_ok {
        COMPOSE_REQUEST_DURATION_OK_SUFFIX
    } else {
        COMPOSE_REQUEST_DURATION_ERROR_SUFFIX
    };
    histograms.record(&format!("Compose{suffix}"), duration.in_millis());
    histograms.record(
        &format!("Compose.{}{suffix}", eval_location_string(eval_location)),
        duration.in_millis(),
    );
}

/// `LogComposeSessionCloseReason`.
pub fn log_compose_session_close_reason(
    histograms: &Histograms,
    reason: ComposeSessionCloseReason,
) {
    histograms.record(COMPOSE_SESSION_CLOSE_REASON, reason as i64);
}

/// `LogComposeFirstRunSessionCloseReason`.
pub fn log_compose_first_run_session_close_reason(
    histograms: &Histograms,
    reason: ComposeFreOrMsbbSessionCloseReason,
) {
    histograms.record(COMPOSE_FIRST_RUN_SESSION_CLOSE_REASON, reason as i64);
}

/// `LogComposeFirstRunSessionDialogShownCount`.
pub fn log_compose_first_run_session_dialog_shown_count(
    histograms: &Histograms,
    reason: ComposeFreOrMsbbSessionCloseReason,
    dialog_shown_count: i32,
) {
    let suffix = if has_acked_fre_or_accepted_msbb(reason) {
        ".Acknowledged"
    } else {
        ".Ignored"
    };
    histograms.record(
        &format!("{COMPOSE_FIRST_RUN_SESSION_DIALOG_SHOWN_COUNT}{suffix}"),
        i64::from(dialog_shown_count),
    );
}

/// `LogComposeMSBBSessionCloseReason`.
pub fn log_compose_msbb_session_close_reason(
    histograms: &Histograms,
    reason: ComposeFreOrMsbbSessionCloseReason,
) {
    histograms.record(COMPOSE_MSBB_SESSION_CLOSE_REASON, reason as i64);
}

/// `LogComposeMSBBSessionDialogShownCount`.
pub fn log_compose_msbb_session_dialog_shown_count(
    histograms: &Histograms,
    reason: ComposeFreOrMsbbSessionCloseReason,
    dialog_shown_count: i32,
) {
    let suffix = if has_acked_fre_or_accepted_msbb(reason) {
        ".Accepted"
    } else {
        ".Ignored"
    };
    histograms.record(
        &format!("{COMPOSE_MSBB_SESSION_DIALOG_SHOWN_COUNT}{suffix}"),
        i64::from(dialog_shown_count),
    );
}

/// `GetSessionEvalLocationFromEvents`.
pub fn get_session_eval_location_from_events(
    session_events: &ComposeSessionEvents,
) -> SessionEvalLocation {
    if session_events.server_responses == 0 && session_events.on_device_responses == 0 {
        SessionEvalLocation::None
    } else if session_events.server_responses > 0 && session_events.on_device_responses > 0 {
        SessionEvalLocation::Mixed
    } else if session_events.server_responses > 0 {
        SessionEvalLocation::Server
    } else {
        SessionEvalLocation::OnDevice
    }
}

/// `GetEvalLocationFromEvents`. Returns `None` when no responses were
/// evaluated, or when they were evaluated in both places.
pub fn get_eval_location_from_events(
    session_events: &ComposeSessionEvents,
) -> Option<EvalLocation> {
    match get_session_eval_location_from_events(session_events) {
        SessionEvalLocation::None | SessionEvalLocation::Mixed => None,
        SessionEvalLocation::Server => Some(EvalLocation::Server),
        SessionEvalLocation::OnDevice => Some(EvalLocation::OnDevice),
    }
}

/// `LogComposeSessionCloseMetrics`. Should only be called once per session.
///
/// # Panics
///
/// Panics if `reason` is `EndedAtFre`, `AckedFreEndedAtMsbb` or `EndedAtMsbb`:
/// the C++ code treats these as `NOTREACHED`, and they are never passed here.
pub fn log_compose_session_close_metrics(
    histograms: &Histograms,
    reason: ComposeSessionCloseReason,
    session_events: &ComposeSessionEvents,
) {
    let status = match reason {
        ComposeSessionCloseReason::InsertedResponse => ".Accepted",
        ComposeSessionCloseReason::CloseButtonPressed
        | ComposeSessionCloseReason::Abandoned
        | ComposeSessionCloseReason::ReplacedWithNewSession
        | ComposeSessionCloseReason::CanceledBeforeResponseReceived
        | ComposeSessionCloseReason::ExceededMaxDuration => ".Ignored",
        ComposeSessionCloseReason::EndedAtFre
        | ComposeSessionCloseReason::AckedFreEndedAtMsbb
        | ComposeSessionCloseReason::EndedAtMsbb => {
            panic!("LogComposeSessionCloseMetrics: NOTREACHED for {reason:?}")
        }
    };

    // Report all location-agnostic metrics.
    log_compose_session_close_reason(histograms, reason);
    histograms.record(
        &format!("{COMPOSE_SESSION_COMPOSE_COUNT}{status}"),
        int_sample(session_events.compose_requests_count),
    );
    histograms.record(
        &format!("{COMPOSE_SESSION_DIALOG_SHOWN_COUNT}{status}"),
        int_sample(session_events.compose_prompt_view_count),
    );
    histograms.record(
        &format!("{COMPOSE_SESSION_UNDO_COUNT}{status}"),
        int_sample(session_events.undo_count),
    );
    histograms.record(
        &format!("{COMPOSE_SESSION_UPDATE_INPUT_COUNT}{status}"),
        int_sample(session_events.update_input_count),
    );
    log_compose_session_event_counts(histograms, None, session_events);

    // Report all eval location specific metrics.
    let session_eval_location = get_session_eval_location_from_events(session_events);
    let eval_location = get_eval_location_from_events(session_events);
    histograms.record("Compose.Session.EvalLocation", session_eval_location as i64);
    if let Some(eval_location) = eval_location {
        let location = eval_location_string(eval_location);
        histograms.record(
            &format!("Compose.{location}.Session.CloseReason"),
            reason as i64,
        );
        histograms.record(
            &format!("Compose.{location}.Session.ComposeCount{status}"),
            int_sample(session_events.compose_requests_count),
        );
        histograms.record(
            &format!("Compose.{location}.Session.DialogShownCount{status}"),
            int_sample(session_events.compose_prompt_view_count),
        );
        histograms.record(
            &format!("Compose.{location}.Session.UndoCount{status}"),
            int_sample(session_events.undo_count),
        );
        histograms.record(
            &format!("Compose.{location}.Session.SubmitEditCount{status}"),
            int_sample(session_events.update_input_count),
        );
        log_compose_session_event_counts(histograms, Some(eval_location), session_events);
    }
}

/// `LogComposeSessionCloseUkmMetrics`. Records the session UKM with the
/// recorder of this thread.
pub fn log_compose_session_close_ukm_metrics(
    source_id: SourceId,
    session_events: &ComposeSessionEvents,
) {
    // Log the UKM metrics for this session.
    let mut builder = UkmEntryBuilder::new(source_id, "Compose.SessionProgress");
    builder
        .set_metric(
            "DialogShownCount",
            exponential_bucket(session_events.compose_prompt_view_count),
        )
        .set_metric(
            "ComposeCount",
            exponential_bucket(session_events.compose_requests_count),
        )
        .set_metric("ShortenCount", i64::from(session_events.shorten_count))
        .set_metric(
            "LengthenCount",
            exponential_bucket(session_events.lengthen_count),
        )
        .set_metric(
            "FormalCount",
            exponential_bucket(session_events.formal_count),
        )
        .set_metric(
            "CasualCount",
            exponential_bucket(session_events.casual_count),
        )
        .set_metric(
            "RegenerateCount",
            exponential_bucket(session_events.regenerate_count),
        )
        .set_metric("UndoCount", exponential_bucket(session_events.undo_count))
        .set_metric(
            "InsertedResults",
            i64::from(session_events.inserted_results),
        )
        .set_metric("Canceled", i64::from(session_events.close_clicked))
        .set_metric(
            "StartedWithProactiveNudge",
            i64::from(session_events.started_with_proactive_nudge),
        );
    let recorder = ukm_recorder::get();
    builder.record(recorder.as_deref());
}

/// `LogComposeDialogInnerTextShortenedBy`.
pub fn log_compose_dialog_inner_text_shortened_by(histograms: &Histograms, shortened_by: i32) {
    histograms.record(
        COMPOSE_DIALOG_INNER_TEXT_SHORTENED_BY,
        i64::from(shortened_by),
    );
}

/// `LogComposeDialogInnerTextSize`.
pub fn log_compose_dialog_inner_text_size(histograms: &Histograms, size: i32) {
    histograms.record(COMPOSE_DIALOG_INNER_TEXT_SIZE, i64::from(size));
}

/// `LogComposeDialogOpenLatency`.
pub fn log_compose_dialog_open_latency(histograms: &Histograms, duration: TimeDelta) {
    histograms.record(COMPOSE_DIALOG_OPEN_LATENCY, duration.in_millis());
}

/// `LogComposeDialogSelectionLength`. The histogram covers 1 to
/// [`MAX_SELECTION_SIZE`] + 1; the stand-in records the sample itself.
pub fn log_compose_dialog_selection_length(histograms: &Histograms, length: i32) {
    histograms.record(COMPOSE_DIALOG_SELECTION_LENGTH, i64::from(length));
}

/// `LogComposeSessionDuration`. `session_suffix` is added to the histogram
/// names; `eval_location`, when set, adds the per-location histogram.
pub fn log_compose_session_duration(
    histograms: &Histograms,
    session_duration: TimeDelta,
    session_suffix: &str,
    eval_location: Option<EvalLocation>,
) {
    histograms.record(
        &format!("{COMPOSE_SESSION_DURATION}{session_suffix}"),
        session_duration.in_millis(),
    );
    if let Some(eval_location) = eval_location {
        histograms.record(
            &format!(
                "Compose.{}.Session.Duration{session_suffix}",
                eval_location_string(eval_location)
            ),
            session_duration.in_millis(),
        );
    }

    histograms.record(
        COMPOSE_SESSION_OVER_ONE_DAY,
        i64::from(session_duration.in_days() > 1),
    );
}

/// `LogComposeRequestFeedback`.
pub fn log_compose_request_feedback(
    histograms: &Histograms,
    eval_location: EvalLocation,
    feedback: ComposeRequestFeedback,
) {
    histograms.record(
        &format!(
            "Compose.{}.Request.Feedback",
            eval_location_string(eval_location)
        ),
        feedback as i64,
    );
}

/// `LogComposeSessionEventCounts`. Emits one sample for each kind of event that
/// the session contains, in the order of the C++ code.
pub fn log_compose_session_event_counts(
    histograms: &Histograms,
    eval_location: Option<EvalLocation>,
    session_events: &ComposeSessionEvents,
) {
    let histogram = match eval_location {
        None => COMPOSE_SESSION_EVENT_COUNTS.to_owned(),
        Some(eval_location) => format!(
            "Compose.{}.Session.EventCounts",
            eval_location_string(eval_location)
        ),
    };
    let record = |event: ComposeSessionEventTypes| {
        histograms.record(&histogram, event as i64);
    };

    if session_events.compose_dialog_open_count > 0 {
        record(ComposeSessionEventTypes::ComposeDialogOpened);
    }
    if session_events.compose_prompt_view_count > 0 {
        record(ComposeSessionEventTypes::MainDialogShown);
    }
    if session_events.successful_requests_count > 0 {
        record(ComposeSessionEventTypes::SuccessfulRequest);
    }
    if session_events.failed_requests_count > 0 {
        record(ComposeSessionEventTypes::FailedRequest);
    }
    if session_events.fre_view_count > 0 {
        record(ComposeSessionEventTypes::FREShown);
    }
    if session_events.fre_completed_in_session {
        record(ComposeSessionEventTypes::FREAccepted);
    }
    if session_events.msbb_view_count > 0 {
        record(ComposeSessionEventTypes::MSBBShown);
    }
    if session_events.msbb_settings_opened {
        record(ComposeSessionEventTypes::MSBBSettingsOpened);
    }
    if session_events.msbb_enabled_in_session {
        record(ComposeSessionEventTypes::MSBBEnabled);
    }
    if session_events.has_initial_text {
        record(ComposeSessionEventTypes::StartedWithSelection);
    }
    if session_events.compose_requests_count > 0 {
        // The first Compose event has to be "Create".
        record(ComposeSessionEventTypes::CreateClicked);
    }
    if session_events.update_input_count > 0 {
        record(ComposeSessionEventTypes::UpdateClicked);
    }
    if session_events.regenerate_count > 0 {
        record(ComposeSessionEventTypes::RetryClicked);
    }
    if session_events.undo_count > 0 {
        record(ComposeSessionEventTypes::UndoClicked);
    }
    if session_events.redo_count > 0 {
        record(ComposeSessionEventTypes::RedoClicked);
    }
    if session_events.result_edit_count > 0 {
        record(ComposeSessionEventTypes::ResultEdited);
    }
    let mut has_used_modifier = false;
    if session_events.shorten_count > 0 {
        has_used_modifier = true;
        record(ComposeSessionEventTypes::ShortenClicked);
    }
    if session_events.lengthen_count > 0 {
        has_used_modifier = true;
        record(ComposeSessionEventTypes::ElaborateClicked);
    }
    if session_events.casual_count > 0 {
        has_used_modifier = true;
        record(ComposeSessionEventTypes::CasualClicked);
    }
    if session_events.formal_count > 0 {
        has_used_modifier = true;
        record(ComposeSessionEventTypes::FormalClicked);
    }
    if has_used_modifier {
        record(ComposeSessionEventTypes::AnyModifierUsed);
    }
    if session_events.has_thumbs_down {
        record(ComposeSessionEventTypes::ThumbsDown);
    }
    if session_events.has_thumbs_up {
        record(ComposeSessionEventTypes::ThumbsUp);
    }
    if session_events.inserted_results {
        record(ComposeSessionEventTypes::InsertClicked);
    }
    if session_events.edited_result_inserted {
        record(ComposeSessionEventTypes::EditedResultInserted);
    }
    if session_events.close_clicked {
        record(ComposeSessionEventTypes::CloseClicked);
    }
    if session_events.did_click_edit {
        record(ComposeSessionEventTypes::EditClicked);
    }
    if session_events.did_click_cancel_on_edit {
        record(ComposeSessionEventTypes::CancelEditClicked);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events_with_responses(server: u32, on_device: u32) -> ComposeSessionEvents {
        ComposeSessionEvents {
            server_responses: server,
            on_device_responses: on_device,
            ..Default::default()
        }
    }

    #[test]
    fn histogram_names_are_the_cpp_names() {
        assert_eq!("Compose.Dialog.OpenLatency", COMPOSE_DIALOG_OPEN_LATENCY);
        assert_eq!("Compose.Request.Reason", COMPOSE_REQUEST_REASON);
        assert_eq!(".Request.Duration.Ok", COMPOSE_REQUEST_DURATION_OK_SUFFIX);
        assert_eq!(
            ".Request.Duration.Error",
            COMPOSE_REQUEST_DURATION_ERROR_SUFFIX
        );
        assert_eq!(
            "Compose.Session.SubmitEditCount",
            COMPOSE_SESSION_UPDATE_INPUT_COUNT
        );
        assert_eq!(
            "Compose.Session.FRE.Disclaimer.DialogShownCount",
            COMPOSE_FIRST_RUN_SESSION_DIALOG_SHOWN_COUNT
        );
        assert_eq!(
            "Compose.ContextMenu.OpenComposeDialogResult",
            OPEN_COMPOSE_DIALOG_RESULT
        );
        assert_eq!(25600, MAX_SELECTION_SIZE);
    }

    #[test]
    fn enum_values_are_the_persisted_values() {
        assert_eq!(0, ComposeSessionCloseReason::InsertedResponse as i64);
        assert_eq!(8, ComposeSessionCloseReason::EndedAtMsbb as i64);
        assert_eq!(8, ComposeSessionCloseReason::MAX_VALUE as i64);
        assert_eq!(4, ComposeShowStatus::SignedOut as i64);
        assert_eq!(25, ComposeShowStatus::UndefinedCountry as i64);
        assert_eq!(27, ComposeSessionEventTypes::ComposeDialogOpened as i64);
        assert_eq!(3, ComposeEntryPoint::SavedStateNudge as i64);
        assert_eq!(4, ComposeEntryPoint::SavedStateNotification as i64);
        assert_eq!(
            5,
            ProactiveNudgeDerivedEngagement::AcceptedComposeSuggestion as i64
        );
        assert_eq!(8, OpenComposeDialogResult::MAX_VALUE as i64);
    }

    #[test]
    fn context_menu_and_nudge_samples() {
        let h = Histograms::default();
        log_compose_context_menu_ctr(&h, ComposeContextMenuCtrEvent::MenuItemClicked);
        log_compose_context_menu_show_status(&h, ComposeShowStatus::ShouldShow);
        log_compose_proactive_nudge_ctr(&h, ComposeNudgeCtrEvent::OpenSettings);
        log_compose_proactive_nudge_show_status(&h, ComposeShowStatus::ShouldShow);
        log_open_compose_dialog_result(&h, OpenComposeDialogResult::NoWebContents);
        assert_eq!(vec![1], h.samples(COMPOSE_CONTEXT_MENU_CTR));
        assert_eq!(vec![0], h.samples(COMPOSE_SHOW_STATUS));
        assert_eq!(vec![4], h.samples(COMPOSE_PROACTIVE_NUDGE_CTR));
        assert_eq!(vec![0], h.samples(COMPOSE_PROACTIVE_NUDGE_SHOW_STATUS));
        assert_eq!(vec![6], h.samples(OPEN_COMPOSE_DIALOG_RESULT));
    }

    #[test]
    fn entry_points_record_actions_only_for_context_menu_and_nudge() {
        let h = Histograms::default();
        let actions = std::cell::RefCell::new(Vec::new());
        log_start_session_entry_point(&h, &actions, ComposeEntryPoint::ContextMenu);
        log_start_session_entry_point(&h, &actions, ComposeEntryPoint::ProactiveNudge);
        log_start_session_entry_point(&h, &actions, ComposeEntryPoint::SavedStateNudge);
        log_start_session_entry_point(&h, &actions, ComposeEntryPoint::SavedStateNotification);
        log_resume_session_entry_point(&h, ComposeEntryPoint::SavedStateNudge);
        assert_eq!(
            vec![
                "Compose.StartedSession.ContextMenu".to_owned(),
                "Compose.StartedSession.ProactiveNudge".to_owned(),
            ],
            *actions.borrow()
        );
        assert_eq!(
            vec![0, 1, 3, 4],
            h.samples(COMPOSE_START_SESSION_ENTRY_POINT)
        );
        assert_eq!(vec![3], h.samples(COMPOSE_RESUME_SESSION_ENTRY_POINT));
    }

    #[test]
    fn request_reason_and_status_per_location() {
        let h = Histograms::default();
        log_compose_request_reason(&h, ComposeRequestReason::UpdateRequest);
        log_compose_request_reason_for_location(
            &h,
            EvalLocation::OnDevice,
            ComposeRequestReason::FirstRequestPolishMode,
        );
        log_compose_request_status(&h, ComposeStatus::Filtered);
        log_compose_request_status_for_location(&h, EvalLocation::Server, ComposeStatus::Offline);
        assert_eq!(vec![2], h.samples("Compose.Request.Reason"));
        assert_eq!(vec![7], h.samples("Compose.OnDevice.Request.Reason"));
        assert_eq!(vec![13], h.samples("Compose.Request.Status"));
        assert_eq!(vec![17], h.samples("Compose.Server.Request.Status"));
    }

    #[test]
    fn request_duration_records_both_histograms() {
        let h = Histograms::default();
        log_compose_request_duration(&h, TimeDelta::from_millis(1234), EvalLocation::Server, true);
        log_compose_request_duration(&h, TimeDelta::from_millis(7), EvalLocation::OnDevice, false);
        assert_eq!(vec![1234], h.samples("Compose.Request.Duration.Ok"));
        assert_eq!(vec![1234], h.samples("Compose.Server.Request.Duration.Ok"));
        assert_eq!(vec![7], h.samples("Compose.Request.Duration.Error"));
        assert_eq!(
            vec![7],
            h.samples("Compose.OnDevice.Request.Duration.Error")
        );
        assert!(h
            .samples("Compose.Server.Request.Duration.Error")
            .is_empty());
    }

    #[test]
    fn first_run_and_msbb_suffixes() {
        let h = Histograms::default();
        log_compose_first_run_session_dialog_shown_count(
            &h,
            ComposeFreOrMsbbSessionCloseReason::AckedOrAcceptedWithInsert,
            2,
        );
        log_compose_first_run_session_dialog_shown_count(
            &h,
            ComposeFreOrMsbbSessionCloseReason::Abandoned,
            3,
        );
        log_compose_msbb_session_dialog_shown_count(
            &h,
            ComposeFreOrMsbbSessionCloseReason::AckedOrAcceptedWithoutInsert,
            4,
        );
        log_compose_msbb_session_dialog_shown_count(
            &h,
            ComposeFreOrMsbbSessionCloseReason::ExceededMaxDuration,
            5,
        );
        log_compose_first_run_session_close_reason(
            &h,
            ComposeFreOrMsbbSessionCloseReason::CloseButtonPressed,
        );
        log_compose_msbb_session_close_reason(
            &h,
            ComposeFreOrMsbbSessionCloseReason::ReplacedWithNewSession,
        );
        assert_eq!(
            vec![2],
            h.samples("Compose.Session.FRE.Disclaimer.DialogShownCount.Acknowledged")
        );
        assert_eq!(
            vec![3],
            h.samples("Compose.Session.FRE.Disclaimer.DialogShownCount.Ignored")
        );
        assert_eq!(
            vec![4],
            h.samples("Compose.Session.FRE.MSBB.DialogShownCount.Accepted")
        );
        assert_eq!(
            vec![5],
            h.samples("Compose.Session.FRE.MSBB.DialogShownCount.Ignored")
        );
        assert_eq!(vec![1], h.samples(COMPOSE_FIRST_RUN_SESSION_CLOSE_REASON));
        assert_eq!(vec![4], h.samples(COMPOSE_MSBB_SESSION_CLOSE_REASON));
    }

    #[test]
    fn eval_location_from_responses() {
        assert_eq!(
            SessionEvalLocation::None,
            get_session_eval_location_from_events(&events_with_responses(0, 0))
        );
        assert_eq!(
            SessionEvalLocation::Mixed,
            get_session_eval_location_from_events(&events_with_responses(2, 1))
        );
        assert_eq!(
            SessionEvalLocation::Server,
            get_session_eval_location_from_events(&events_with_responses(1, 0))
        );
        assert_eq!(
            SessionEvalLocation::OnDevice,
            get_session_eval_location_from_events(&events_with_responses(0, 3))
        );
        assert_eq!(
            None,
            get_eval_location_from_events(&events_with_responses(0, 0))
        );
        assert_eq!(
            None,
            get_eval_location_from_events(&events_with_responses(1, 1))
        );
        assert_eq!(
            Some(EvalLocation::Server),
            get_eval_location_from_events(&events_with_responses(4, 0))
        );
        assert_eq!(
            Some(EvalLocation::OnDevice),
            get_eval_location_from_events(&events_with_responses(0, 4))
        );
    }

    #[test]
    fn close_metrics_for_an_accepted_session() {
        let h = Histograms::default();
        let events = ComposeSessionEvents {
            compose_requests_count: 2,
            compose_prompt_view_count: 1,
            undo_count: 1,
            update_input_count: 3,
            server_responses: 2,
            ..Default::default()
        };
        log_compose_session_close_metrics(&h, ComposeSessionCloseReason::InsertedResponse, &events);
        assert_eq!(vec![0], h.samples(COMPOSE_SESSION_CLOSE_REASON));
        assert_eq!(vec![2], h.samples("Compose.Session.ComposeCount.Accepted"));
        assert_eq!(
            vec![1],
            h.samples("Compose.Session.DialogShownCount.Accepted")
        );
        assert_eq!(vec![1], h.samples("Compose.Session.UndoCount.Accepted"));
        assert_eq!(
            vec![3],
            h.samples("Compose.Session.SubmitEditCount.Accepted")
        );
        assert_eq!(vec![1], h.samples("Compose.Session.EvalLocation"));
        assert_eq!(vec![0], h.samples("Compose.Server.Session.CloseReason"));
        assert_eq!(
            vec![2],
            h.samples("Compose.Server.Session.ComposeCount.Accepted")
        );
        assert_eq!(
            vec![1],
            h.samples("Compose.Server.Session.UndoCount.Accepted")
        );
        assert_eq!(
            vec![3],
            h.samples("Compose.Server.Session.SubmitEditCount.Accepted")
        );
        assert_eq!(
            vec![
                ComposeSessionEventTypes::MainDialogShown as i64,
                ComposeSessionEventTypes::CreateClicked as i64,
                ComposeSessionEventTypes::UpdateClicked as i64,
                ComposeSessionEventTypes::UndoClicked as i64,
            ],
            h.samples(COMPOSE_SESSION_EVENT_COUNTS)
        );
        assert_eq!(
            h.samples(COMPOSE_SESSION_EVENT_COUNTS),
            h.samples("Compose.Server.Session.EventCounts")
        );
    }

    #[test]
    fn close_metrics_for_an_ignored_mixed_session_have_no_location() {
        let h = Histograms::default();
        let events = ComposeSessionEvents {
            compose_requests_count: 1,
            server_responses: 1,
            on_device_responses: 1,
            ..Default::default()
        };
        log_compose_session_close_metrics(&h, ComposeSessionCloseReason::Abandoned, &events);
        assert_eq!(vec![1], h.samples("Compose.Session.ComposeCount.Ignored"));
        assert_eq!(vec![3], h.samples("Compose.Session.EvalLocation"));
        assert!(h.samples("Compose.Server.Session.CloseReason").is_empty());
        assert!(h.samples("Compose.OnDevice.Session.CloseReason").is_empty());
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn close_metrics_panic_for_a_first_run_reason() {
        let h = Histograms::default();
        log_compose_session_close_metrics(
            &h,
            ComposeSessionCloseReason::EndedAtFre,
            &ComposeSessionEvents::default(),
        );
    }

    #[test]
    fn event_counts_for_each_event_in_order() {
        let h = Histograms::default();
        let events = ComposeSessionEvents {
            compose_dialog_open_count: 1,
            shorten_count: 1,
            casual_count: 1,
            has_thumbs_up: true,
            did_click_cancel_on_edit: true,
            ..Default::default()
        };
        log_compose_session_event_counts(&h, Some(EvalLocation::OnDevice), &events);
        assert_eq!(
            vec![
                ComposeSessionEventTypes::ComposeDialogOpened as i64,
                ComposeSessionEventTypes::ShortenClicked as i64,
                ComposeSessionEventTypes::CasualClicked as i64,
                ComposeSessionEventTypes::AnyModifierUsed as i64,
                ComposeSessionEventTypes::ThumbsUp as i64,
                ComposeSessionEventTypes::CancelEditClicked as i64,
            ],
            h.samples("Compose.OnDevice.Session.EventCounts")
        );
        assert!(h.samples(COMPOSE_SESSION_EVENT_COUNTS).is_empty());
    }

    #[test]
    fn session_duration_and_over_one_day() {
        let h = Histograms::default();
        log_compose_session_duration(
            &h,
            TimeDelta::from_days(2),
            ".Ignored",
            Some(EvalLocation::Server),
        );
        log_compose_session_duration(&h, TimeDelta::from_hours(23), "", None);
        assert_eq!(
            vec![2 * 24 * 3600 * 1000],
            h.samples("Compose.Session.Duration.Ignored")
        );
        assert_eq!(
            vec![2 * 24 * 3600 * 1000],
            h.samples("Compose.Server.Session.Duration.Ignored")
        );
        assert_eq!(vec![23 * 3600 * 1000], h.samples(COMPOSE_SESSION_DURATION));
        assert_eq!(vec![1, 0], h.samples(COMPOSE_SESSION_OVER_ONE_DAY));
    }

    #[test]
    fn dialog_measurements_and_feedback() {
        let h = Histograms::default();
        log_compose_dialog_inner_text_shortened_by(&h, 10);
        log_compose_dialog_inner_text_size(&h, 300);
        log_compose_dialog_open_latency(&h, TimeDelta::from_millis(45));
        log_compose_dialog_selection_length(&h, 12);
        log_compose_request_feedback(
            &h,
            EvalLocation::Server,
            ComposeRequestFeedback::RequestError,
        );
        assert_eq!(vec![10], h.samples(COMPOSE_DIALOG_INNER_TEXT_SHORTENED_BY));
        assert_eq!(vec![300], h.samples(COMPOSE_DIALOG_INNER_TEXT_SIZE));
        assert_eq!(vec![45], h.samples(COMPOSE_DIALOG_OPEN_LATENCY));
        assert_eq!(vec![12], h.samples(COMPOSE_DIALOG_SELECTION_LENGTH));
        assert_eq!(vec![3], h.samples("Compose.Server.Request.Feedback"));
    }

    #[test]
    fn page_ukm_tracker_is_silent_without_events() {
        // Without a recorder on this thread, Drop must not panic.
        let tracker = PageUkmTracker::new(7);
        drop(tracker);
    }
}

#[cfg(test)]
mod ukm_tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::metrics_hashes::hash_metric_name;
    use chromium_base::observers::ObserverList;
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
    use services_network_s8::metrics::public::cpp::ukm_recorder::{
        self, AppType, Observer, UkmRecorder,
    };
    use services_tracing_s4::ukm_source::NavigationData;
    use url_s2::gurl::GURL;

    use super::*;

    #[derive(Default)]
    struct FakeRecorder {
        observers: ObserverList<dyn Observer>,
        entries: RefCell<Vec<UkmEntry>>,
    }

    impl UkmRecorder for FakeRecorder {
        fn observers(&self) -> &ObserverList<dyn Observer> {
            &self.observers
        }
        fn add_entry(&self, entry: Box<UkmEntry>) {
            self.entries.borrow_mut().push(*entry);
        }
        fn record_web_dx_features(&self, _: SourceId, _: &BTreeSet<i32>, _: usize) {}
        fn update_source_url(&self, _: SourceId, _: &GURL) {}
        fn update_app_url(&self, _: SourceId, _: &GURL, _: AppType) {}
        fn record_navigation(&self, _: SourceId, _: &NavigationData) {}
        fn mark_source_for_deletion(&self, _: SourceId) {}
    }

    /// Installs a fake recorder for this thread, and returns it.
    fn install_recorder() -> Rc<FakeRecorder> {
        let recorder = Rc::new(FakeRecorder::default());
        ukm_recorder::set_delegating_recorder(Some(recorder.clone()));
        recorder
    }

    fn metric(entry: &UkmEntry, name: &str) -> Option<i64> {
        entry.metrics.get(&hash_metric_name(name)).copied()
    }

    #[test]
    fn page_tracker_logs_its_counts_when_dropped() {
        let recorder = install_recorder();
        {
            let mut tracker = PageUkmTracker::new(42);
            tracker.menu_item_shown();
            tracker.menu_item_shown();
            tracker.proactive_nudge_disabled_for_site();
            assert!(recorder.entries.borrow().is_empty());
        }
        ukm_recorder::set_delegating_recorder(None);
        let entries = recorder.entries.borrow();
        assert_eq!(1, entries.len());
        let entry = &entries[0];
        assert_eq!(42, entry.source_id);
        assert_eq!(hash_metric_name("Compose.PageEvents"), entry.event_hash);
        assert_eq!(
            Some(get_exponential_bucket_min_for_counts_1000(2)),
            metric(entry, "MenuItemShown")
        );
        assert_eq!(Some(0), metric(entry, "MenuItemClicked"));
        assert_eq!(Some(0), metric(entry, "ProactiveNudgeDisabledGlobally"));
        assert_eq!(Some(1), metric(entry, "ProactiveNudgeDisabledForSite"));
        assert_eq!(Some(0), metric(entry, "MissingFormData"));
    }

    #[test]
    fn page_tracker_without_events_logs_nothing() {
        let recorder = install_recorder();
        drop(PageUkmTracker::new(42));
        ukm_recorder::set_delegating_recorder(None);
        assert!(recorder.entries.borrow().is_empty());
    }

    #[test]
    fn session_progress_is_logged_with_raw_shorten_count() {
        let recorder = install_recorder();
        let events = ComposeSessionEvents {
            shorten_count: 3,
            inserted_results: true,
            close_clicked: true,
            ..Default::default()
        };
        log_compose_session_close_ukm_metrics(7, &events);
        ukm_recorder::set_delegating_recorder(None);
        let entries = recorder.entries.borrow();
        assert_eq!(1, entries.len());
        let entry = &entries[0];
        assert_eq!(7, entry.source_id);
        assert_eq!(
            hash_metric_name("Compose.SessionProgress"),
            entry.event_hash
        );
        assert_eq!(Some(3), metric(entry, "ShortenCount"));
        assert_eq!(Some(1), metric(entry, "InsertedResults"));
        assert_eq!(Some(1), metric(entry, "Canceled"));
        assert_eq!(Some(0), metric(entry, "StartedWithProactiveNudge"));
    }
}
