// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/selection/metrics_logger.{h,cc}`.
//!
//! Logs the UMA metrics of one Smart Selection UI session. The histograms are
//! recorded through the [`Histograms`] given to [`MetricsLogger::new`].

use chrome_browser_s26::suggestion::Suggestion;
use chromium_base::metrics::Histograms;
use chromium_proto::components::optimization_guide::proto::features::smart_selection_suggestions::SmartSelectionToolId;

/// Number of values of `SmartSelectionToolId`, the C++ `_ARRAYSIZE`.
const SMART_SELECTION_TOOL_ID_ARRAYSIZE: usize = 5;

/// Entry point from which Smart Selection was invoked. The values are
/// persisted to logs: entries are not renumbered and numeric values are never
/// reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryPoint {
    KeyboardShortcut = 0,
    ContextMenuText = 1,
    ContextMenuImage = 2,
    ContextMenuPage = 3,
    InlineCue = 4,
    CursorWiggle = 5,
    ToolbarButton = 6,
}

impl EntryPoint {
    pub const MAX_VALUE: EntryPoint = EntryPoint::ToolbarButton;
}

/// MIME type of the document on which Smart Selection was invoked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentMimeType {
    Unknown = 0,
    Pdf = 1,
    Html = 2,
    PlainText = 3,
    Image = 4,
    Video = 5,
    Audio = 6,
    Json = 7,
}

impl DocumentMimeType {
    pub const MAX_VALUE: DocumentMimeType = DocumentMimeType::Json;
}

/// Outcome of the initial selection stage in a Smart Selection UI session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionOutcome {
    /// Text was preselected.
    PreselectedText = 0,
    /// The user completed a spatial selection.
    SpatialSelectionCompleted = 1,
    /// The user explicitly exited the selection mode (for example with ESC).
    CancelledByUser = 2,
    /// The selection mode was exited for other reasons, for example tab or
    /// browser close.
    AbandonedOrError = 3,
}

impl SelectionOutcome {
    pub const MAX_VALUE: SelectionOutcome = SelectionOutcome::AbandonedOrError;
}

/// Outcome of the submission stage in a Smart Selection UI session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmissionOutcome {
    PromptSubmitted = 0,
    SuggestionAccepted = 1,
    /// Either multiple suggestions were accepted, or a suggestion was accepted
    /// and a prompt submitted.
    Multiple = 2,
    /// Cancelled explicitly by the user (for example with ESC).
    CancelledByUser = 3,
    /// Exited before a submission, for example tab or browser close.
    AbandonedOrError = 4,
}

impl SubmissionOutcome {
    pub const MAX_VALUE: SubmissionOutcome = SubmissionOutcome::AbandonedOrError;
}

/// `mojom::PromptEndpointId` of `chrome/browser/selection/mojom/action.mojom`.
/// That file has no crate of its own, so the two values are defined here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptEndpointId {
    /// The Gemini in Chrome (Glic) side panel.
    Gemini = 0,
    /// The Google Search (`ContextualTasks`) side panel.
    GoogleSearch = 1,
}

fn get_document_mime_type(mime_type: &[u8]) -> DocumentMimeType {
    if mime_type == b"application/pdf" {
        DocumentMimeType::Pdf
    } else if mime_type == b"text/html" {
        DocumentMimeType::Html
    } else if mime_type == b"text/plain" {
        DocumentMimeType::PlainText
    } else if mime_type.starts_with(b"image/") {
        DocumentMimeType::Image
    } else if mime_type.starts_with(b"video/") {
        DocumentMimeType::Video
    } else if mime_type.starts_with(b"audio/") {
        DocumentMimeType::Audio
    } else if mime_type == b"application/json" {
        DocumentMimeType::Json
    } else {
        DocumentMimeType::Unknown
    }
}

fn get_tool_histogram_name(tool_id: SmartSelectionToolId) -> &'static str {
    match tool_id {
        SmartSelectionToolId::SMART_SELECTION_TOOL_GEMINI_IN_CHROME => "GeminiInChrome",
        SmartSelectionToolId::SMART_SELECTION_TOOL_GOOGLE_LENS => "GoogleLens",
        SmartSelectionToolId::SMART_SELECTION_TOOL_GOOGLE_SEARCH => "GoogleSearch",
        SmartSelectionToolId::SMART_SELECTION_TOOL_QUICK_ANSWERS => "QuickAnswers",
        _ => "Unknown",
    }
}

/// `SmartSelectionToolId_IsValid`: the values 0 to 4 are defined.
fn is_valid_tool_id(tool_id: SmartSelectionToolId) -> bool {
    (0..SMART_SELECTION_TOOL_ID_ARRAYSIZE as i32).contains(&tool_id.0)
}

/// Logs UMA metrics for a single Smart Selection UI session.
pub struct MetricsLogger {
    histograms: Histograms,
    has_preselected_region: bool,
    spatial_selection_completed: bool,
    prompt_submitted: bool,
    suggestion_acceptances: i32,
    session_end_recorded: bool,
}

impl MetricsLogger {
    pub fn new(
        entry_point: EntryPoint,
        mime_type: &[u8],
        has_preselected_region: bool,
        histograms: Histograms,
    ) -> Self {
        histograms.record("SmartSelection.Invocation.ByEntryPoint", entry_point as i64);
        histograms.record(
            "SmartSelection.Invocation.ByDocumentMimeType",
            get_document_mime_type(mime_type) as i64,
        );
        if has_preselected_region {
            histograms.record(
                "SmartSelection.Selection.Outcome",
                SelectionOutcome::PreselectedText as i64,
            );
        }
        Self {
            histograms,
            has_preselected_region,
            spatial_selection_completed: false,
            prompt_submitted: false,
            suggestion_acceptances: 0,
            session_end_recorded: false,
        }
    }

    pub fn record_spatial_selection_completed(&mut self) {
        if self.has_preselected_region || self.spatial_selection_completed {
            return;
        }
        self.spatial_selection_completed = true;
        self.histograms.record(
            "SmartSelection.Selection.Outcome",
            SelectionOutcome::SpatialSelectionCompleted as i64,
        );
    }

    /// `suggestions` may hold empty entries, which are not counted.
    pub fn record_suggestions_shown(&mut self, suggestions: &[Option<Box<dyn Suggestion>>]) {
        let mut counts = [0i64; SMART_SELECTION_TOOL_ID_ARRAYSIZE];
        let mut total = 0i64;
        for suggestion in suggestions.iter().flatten() {
            total += 1;
            let tool_id = suggestion.get_tool_id();
            let index = if is_valid_tool_id(tool_id) {
                usize::try_from(tool_id.0).unwrap_or(0)
            } else {
                0
            };
            if let Some(count) = counts.get_mut(index) {
                *count += 1;
            }
        }
        self.histograms
            .record("SmartSelection.Suggestions.TotalShownCount", total);
        for (i, count) in counts.iter().enumerate() {
            let tool_id = SmartSelectionToolId(i32::try_from(i).unwrap_or(0));
            self.histograms.record(
                &format!(
                    "SmartSelection.Suggestions.{}ShownCount",
                    get_tool_histogram_name(tool_id)
                ),
                *count,
            );
        }
    }

    pub fn record_suggestion_accepted(&mut self, suggestion: &dyn Suggestion) {
        self.suggestion_acceptances += 1;
        self.histograms.record(
            "SmartSelection.Suggestions.AcceptedSuggestionType",
            i64::from(suggestion.get_tool_id().0),
        );
    }

    pub fn record_prompt_submitted(&mut self, endpoint_id: PromptEndpointId) {
        self.prompt_submitted = true;
        self.histograms.record(
            "SmartSelection.Submission.PromptEndpoint",
            endpoint_id as i64,
        );
    }

    pub fn record_session_end(&mut self, cancelled_by_user: bool) {
        if self.session_end_recorded {
            return;
        }
        self.session_end_recorded = true;
        if !self.has_preselected_region && !self.spatial_selection_completed {
            let outcome = if cancelled_by_user {
                SelectionOutcome::CancelledByUser
            } else {
                SelectionOutcome::AbandonedOrError
            };
            self.histograms
                .record("SmartSelection.Selection.Outcome", outcome as i64);
            return;
        }
        let outcome = if self.prompt_submitted {
            if self.suggestion_acceptances > 0 {
                SubmissionOutcome::Multiple
            } else {
                SubmissionOutcome::PromptSubmitted
            }
        } else if self.suggestion_acceptances > 1 {
            SubmissionOutcome::Multiple
        } else if self.suggestion_acceptances == 1 {
            SubmissionOutcome::SuggestionAccepted
        } else if cancelled_by_user {
            SubmissionOutcome::CancelledByUser
        } else {
            SubmissionOutcome::AbandonedOrError
        };
        self.histograms
            .record("SmartSelection.Submission.Outcome", outcome as i64);
    }
}

impl Drop for MetricsLogger {
    fn drop(&mut self) {
        if !self.session_end_recorded {
            self.record_session_end(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s26::suggestion::{Action, Handoff, SuggestionBase};

    struct FakeSuggestion {
        base: SuggestionBase,
        tool_id: SmartSelectionToolId,
    }

    impl FakeSuggestion {
        fn new(tool_id: SmartSelectionToolId) -> Self {
            Self {
                base: SuggestionBase::default(),
                tool_id,
            }
        }
    }

    impl Suggestion for FakeSuggestion {
        fn base(&self) -> &SuggestionBase {
            &self.base
        }
        fn base_mut(&mut self) -> &mut SuggestionBase {
            &mut self.base
        }
        fn get_label(&self) -> &str {
            "label"
        }
        fn get_tool_id(&self) -> SmartSelectionToolId {
            self.tool_id
        }
        fn on_suggestion_presented(&mut self) {}
        fn on_suggestion_executed(&mut self) {}
        fn get_action(&self) -> chrome_browser_s26::suggestion::ActionPtr {
            Some(Action::Handoff(Handoff))
        }
    }

    const GEMINI: SmartSelectionToolId =
        SmartSelectionToolId::SMART_SELECTION_TOOL_GEMINI_IN_CHROME;
    const LENS: SmartSelectionToolId = SmartSelectionToolId::SMART_SELECTION_TOOL_GOOGLE_LENS;
    const SEARCH: SmartSelectionToolId = SmartSelectionToolId::SMART_SELECTION_TOOL_GOOGLE_SEARCH;
    const QUICK_ANSWERS: SmartSelectionToolId =
        SmartSelectionToolId::SMART_SELECTION_TOOL_QUICK_ANSWERS;
    const UNSPECIFIED: SmartSelectionToolId =
        SmartSelectionToolId::SMART_SELECTION_TOOL_UNSPECIFIED;

    fn logger(preselected: bool, histograms: &Histograms) -> MetricsLogger {
        MetricsLogger::new(
            EntryPoint::ContextMenuText,
            b"text/html",
            preselected,
            histograms.clone(),
        )
    }

    #[test]
    fn preselected_region_logs_immediately() {
        let histograms = Histograms::default();
        {
            let mut logger = MetricsLogger::new(
                EntryPoint::ContextMenuText,
                b"application/pdf",
                true,
                histograms.clone(),
            );
            logger.record_session_end(true);
        }
        assert_eq!(
            1,
            histograms.count(
                "SmartSelection.Invocation.ByEntryPoint",
                EntryPoint::ContextMenuText as i64
            )
        );
        assert_eq!(
            1,
            histograms.count(
                "SmartSelection.Invocation.ByDocumentMimeType",
                DocumentMimeType::Pdf as i64
            )
        );
        assert_eq!(
            vec![SelectionOutcome::PreselectedText as i64],
            histograms.samples("SmartSelection.Selection.Outcome")
        );
    }

    #[test]
    fn spatial_selection_completed() {
        let histograms = Histograms::default();
        {
            let mut logger = MetricsLogger::new(
                EntryPoint::KeyboardShortcut,
                b"text/html",
                false,
                histograms.clone(),
            );
            logger.record_spatial_selection_completed();
            logger.record_spatial_selection_completed();
        }
        assert_eq!(
            vec![SelectionOutcome::SpatialSelectionCompleted as i64],
            histograms.samples("SmartSelection.Selection.Outcome")
        );
    }

    #[test]
    fn cancelled_at_selection_stage() {
        let histograms = Histograms::default();
        {
            let mut logger = MetricsLogger::new(
                EntryPoint::KeyboardShortcut,
                b"text/html",
                false,
                histograms.clone(),
            );
            logger.record_session_end(true);
        }
        assert_eq!(
            vec![SelectionOutcome::CancelledByUser as i64],
            histograms.samples("SmartSelection.Selection.Outcome")
        );
        assert_eq!(0, histograms.total("SmartSelection.Submission.Outcome"));
    }

    #[test]
    fn abandoned_at_selection_stage() {
        let histograms = Histograms::default();
        {
            let _logger = MetricsLogger::new(
                EntryPoint::KeyboardShortcut,
                b"text/html",
                false,
                histograms.clone(),
            );
        }
        assert_eq!(
            vec![SelectionOutcome::AbandonedOrError as i64],
            histograms.samples("SmartSelection.Selection.Outcome")
        );
        assert_eq!(0, histograms.total("SmartSelection.Submission.Outcome"));
    }

    #[test]
    fn submission_outcomes() {
        let suggestion = FakeSuggestion::new(SEARCH);

        let histograms = Histograms::default();
        {
            let mut logger = logger(true, &histograms);
            logger.record_prompt_submitted(PromptEndpointId::GoogleSearch);
            logger.record_session_end(false);
        }
        assert_eq!(
            vec![SubmissionOutcome::PromptSubmitted as i64],
            histograms.samples("SmartSelection.Submission.Outcome")
        );
        assert_eq!(
            vec![PromptEndpointId::GoogleSearch as i64],
            histograms.samples("SmartSelection.Submission.PromptEndpoint")
        );

        let histograms = Histograms::default();
        {
            let mut logger = logger(true, &histograms);
            logger.record_suggestion_accepted(&suggestion);
            logger.record_session_end(false);
        }
        assert_eq!(
            vec![SubmissionOutcome::SuggestionAccepted as i64],
            histograms.samples("SmartSelection.Submission.Outcome")
        );

        let histograms = Histograms::default();
        {
            let mut logger = logger(true, &histograms);
            logger.record_suggestion_accepted(&suggestion);
            logger.record_suggestion_accepted(&suggestion);
            logger.record_session_end(false);
        }
        assert_eq!(
            vec![SubmissionOutcome::Multiple as i64],
            histograms.samples("SmartSelection.Submission.Outcome")
        );

        let histograms = Histograms::default();
        {
            let mut logger = logger(true, &histograms);
            logger.record_suggestion_accepted(&suggestion);
            logger.record_prompt_submitted(PromptEndpointId::Gemini);
            logger.record_session_end(false);
        }
        assert_eq!(
            vec![SubmissionOutcome::Multiple as i64],
            histograms.samples("SmartSelection.Submission.Outcome")
        );
        assert_eq!(
            vec![PromptEndpointId::Gemini as i64],
            histograms.samples("SmartSelection.Submission.PromptEndpoint")
        );

        let histograms = Histograms::default();
        {
            let mut logger = logger(true, &histograms);
            logger.record_session_end(true);
        }
        assert_eq!(
            vec![SubmissionOutcome::CancelledByUser as i64],
            histograms.samples("SmartSelection.Submission.Outcome")
        );

        let histograms = Histograms::default();
        {
            let mut logger = logger(true, &histograms);
            logger.record_session_end(false);
        }
        assert_eq!(
            vec![SubmissionOutcome::AbandonedOrError as i64],
            histograms.samples("SmartSelection.Submission.Outcome")
        );
    }

    #[test]
    fn record_suggestion_accepted_logs_tool_type() {
        let histograms = Histograms::default();
        let mut logger = logger(true, &histograms);
        for tool in [GEMINI, LENS, SEARCH, QUICK_ANSWERS, UNSPECIFIED] {
            logger.record_suggestion_accepted(&FakeSuggestion::new(tool));
        }
        let mut samples = histograms.samples("SmartSelection.Suggestions.AcceptedSuggestionType");
        samples.sort_unstable();
        assert_eq!(vec![0, 1, 2, 3, 4], samples);
    }

    #[test]
    fn record_suggestions_shown_counts() {
        let histograms = Histograms::default();
        let mut logger = logger(true, &histograms);
        let suggestions: Vec<Option<Box<dyn Suggestion>>> = vec![
            Some(Box::new(FakeSuggestion::new(GEMINI))),
            Some(Box::new(FakeSuggestion::new(GEMINI))),
            Some(Box::new(FakeSuggestion::new(LENS))),
            None,
            Some(Box::new(FakeSuggestion::new(SEARCH))),
        ];
        logger.record_suggestions_shown(&suggestions);
        assert_eq!(
            vec![4],
            histograms.samples("SmartSelection.Suggestions.TotalShownCount")
        );
        assert_eq!(
            vec![2],
            histograms.samples("SmartSelection.Suggestions.GeminiInChromeShownCount")
        );
        assert_eq!(
            vec![1],
            histograms.samples("SmartSelection.Suggestions.GoogleLensShownCount")
        );
        assert_eq!(
            vec![1],
            histograms.samples("SmartSelection.Suggestions.GoogleSearchShownCount")
        );
        assert_eq!(
            vec![0],
            histograms.samples("SmartSelection.Suggestions.QuickAnswersShownCount")
        );
        assert_eq!(
            vec![0],
            histograms.samples("SmartSelection.Suggestions.UnknownShownCount")
        );
    }

    #[test]
    fn invalid_tool_ids_are_counted_as_unspecified() {
        let histograms = Histograms::default();
        let mut logger = logger(true, &histograms);
        let suggestions: Vec<Option<Box<dyn Suggestion>>> =
            vec![Some(Box::new(FakeSuggestion::new(SmartSelectionToolId(7))))];
        logger.record_suggestions_shown(&suggestions);
        assert_eq!(
            vec![1],
            histograms.samples("SmartSelection.Suggestions.UnknownShownCount")
        );
    }

    #[test]
    fn mime_types_map_to_document_types() {
        assert_eq!(DocumentMimeType::Html, get_document_mime_type(b"text/html"));
        assert_eq!(
            DocumentMimeType::PlainText,
            get_document_mime_type(b"text/plain")
        );
        assert_eq!(
            DocumentMimeType::Image,
            get_document_mime_type(b"image/png")
        );
        assert_eq!(
            DocumentMimeType::Video,
            get_document_mime_type(b"video/mp4")
        );
        assert_eq!(
            DocumentMimeType::Audio,
            get_document_mime_type(b"audio/ogg")
        );
        assert_eq!(
            DocumentMimeType::Json,
            get_document_mime_type(b"application/json")
        );
        assert_eq!(
            DocumentMimeType::Unknown,
            get_document_mime_type(b"text/css")
        );
        assert_eq!(DocumentMimeType::Unknown, get_document_mime_type(b""));
    }
}
