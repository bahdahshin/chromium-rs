// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/public/glic_api_metrics.{h,cc}`.
//!
//! The C++ code writes to the global UMA histograms. Here they are thread-local:
//! [`histograms`] returns the samples that this thread has recorded. Each sample
//! is the number that C++ records: the enum value, the request id, or the
//! milliseconds of a latency. Bucket limits are not applied.
//!
//! The `mojom::GlicRequestEvent` of `glic.mojom` is not generated in
//! `chromium-mojom`, so its four values are ported here as [`GlicRequestEvent`].

use std::cell::RefCell;
use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histogram samples that this thread has recorded. The clone shares the same
/// samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

// Stands in for the `base::UmaHistogram*` functions.
fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

/// `mojom::GlicRequestEvent` of `glic.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicRequestEvent {
    RequestReceived = 0,
    ResponseSent = 1,
    RequestHandlerException = 2,
    RequestReceivedWhileInactive = 4,
}

/// `glic::GlicHostApiRequestId`. The values are recorded in histograms, and
/// some numbers are not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicHostApiRequestId {
    WebClientCreated = 1,
    WebClientInitialized = 2,
    CreateTab = 3,
    OpenGlicSettingsPage = 4,
    ClosePanel = 5,
    ClosePanelAndShutdown = 6,
    ShowProfilePicker = 7,
    GetModelQualityClientId = 8,
    GetContextFromFocusedTab = 9,
    GetContextFromTab = 10,
    GetContextForActorFromTab = 11,
    SetMaximumNumberOfPinnedTabs = 12,
    StopActorTask = 13,
    PauseActorTask = 14,
    ResumeActorTask = 15,
    ResizeWindow = 17,
    EnableDragResize = 18,
    SetMinimumWidgetSize = 20,
    SetMicrophonePermissionState = 21,
    SetLocationPermissionState = 22,
    SetTabContextPermissionState = 23,
    SetContextAccessIndicator = 24,
    GetUserProfileInfo = 25,
    RefreshSignInCookies = 26,
    AttachPanel = 27,
    DetachPanel = 28,
    SetAudioDucking = 29,
    LogBeginAsyncEvent = 30,
    LogEndAsyncEvent = 31,
    LogInstantEvent = 32,
    JournalClear = 33,
    JournalSnapshot = 34,
    JournalStart = 35,
    JournalStop = 36,
    JournalRecordFeedback = 37,
    OnUserInputSubmitted = 38,
    OnResponseRated = 39,
    OnResponseStarted = 40,
    OnResponseStopped = 41,
    OnSessionTerminated = 42,
    OnTurnCompleted = 43,
    ScrollTo = 45,
    SetSyntheticExperimentState = 46,
    OpenOsPermissionSettingsMenu = 47,
    GetOsMicrophonePermissionStatus = 48,
    PinTabs = 49,
    UnpinTabs = 50,
    UnpinAllTabs = 51,
    SubscribeToPinCandidates = 52,
    GetZeroStateSuggestionsForFocusedTab = 54,
    GetZeroStateSuggestionsAndSubscribe = 55,
    SetClosedCaptioningSetting = 56,
    DropScrollToHighlight = 57,
    MaybeRefreshUserStatus = 58,
    OnClosedCaptionsShown = 59,
    CreateTask = 60,
    PerformActions = 61,
    SubscribeToPageMetadata = 63,
    SwitchConversation = 64,
    RegisterConversation = 65,
    OnReaction = 66,
    OnContextUploadCompleted = 67,
    OnContextUploadStarted = 68,
    SetActuationOnWebSetting = 69,
    OnModeChange = 70,
    SubscribeToCaptureRegion = 71,
    InterruptActorTask = 74,
    UninterruptActorTask = 75,
    ActivateTab = 76,
    CreateActorTab = 77,
    OpenPasswordManagerSettingsPage = 78,
    SetOnboardingCompleted = 80,
    SubscribeToTabData = 81,
    CreateSkill = 82,
    UpdateSkill = 83,
    GetSkill = 84,
    CancelActions = 85,
    ShowManageSkillsUi = 86,
    AutofillSuggestionDialogOnFormPresented = 87,
    AutofillSuggestionDialogOnFormPreviewChanged = 88,
    AutofillSuggestionDialogOnFormConfirmed = 89,
    OnMicrophoneStatusChange = 90,
    RecordSkillsWebClientEvent = 91,
    DeleteCapturedRegion = 92,
    OnActionSubmitted = 93,
    SubscribeToTabFavicon = 94,
    ShowBrowseSkillsUi = 95,
    SubscribeToZoomLevel = 96,
    UnsubscribeFromZoomLevel = 97,
    OnExperimentalTriggeringUpdate = 98,
    OnOptinImpression = 99,
    ProcessCounterAbuseVerdict = 100,
    GetImageBytesFromTab = 101,
    ActivateTabWithUrl = 102,
    UpdateActorTaskStepProgress = 103,
    OpenPinnedTabPicker = 104,
    OpenContactInfoSettingsPage = 105,
    SetClientStorageItem = 106,
    ClearClientStorage = 107,
    GetSendTabToSelfDevices = 108,
    OnInputFocused = 109,
    OnTooltipImpression = 110,
    OnTooltipHidden = 111,
    OnOptinRejected = 112,
    OnUserInputHeldForOnboarding = 113,
    SetGuestUrlQueryParam = 114,
    SwitchAssistant = 115,
    ShowDrivePicker = 116,
    SubscribeToActionFirstSuggestions = 117,
    SendTabToSelf = 118,
    ReportScriptToolRejections = 119,
    UpdateConversationStatus = 120,
}

impl GlicHostApiRequestId {
    /// The request id with this number, or `None` if the number is not one of
    /// the enum's values.
    pub fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            1 => Some(Self::WebClientCreated),
            2 => Some(Self::WebClientInitialized),
            3 => Some(Self::CreateTab),
            4 => Some(Self::OpenGlicSettingsPage),
            5 => Some(Self::ClosePanel),
            6 => Some(Self::ClosePanelAndShutdown),
            7 => Some(Self::ShowProfilePicker),
            8 => Some(Self::GetModelQualityClientId),
            9 => Some(Self::GetContextFromFocusedTab),
            10 => Some(Self::GetContextFromTab),
            11 => Some(Self::GetContextForActorFromTab),
            12 => Some(Self::SetMaximumNumberOfPinnedTabs),
            13 => Some(Self::StopActorTask),
            14 => Some(Self::PauseActorTask),
            15 => Some(Self::ResumeActorTask),
            17 => Some(Self::ResizeWindow),
            18 => Some(Self::EnableDragResize),
            20 => Some(Self::SetMinimumWidgetSize),
            21 => Some(Self::SetMicrophonePermissionState),
            22 => Some(Self::SetLocationPermissionState),
            23 => Some(Self::SetTabContextPermissionState),
            24 => Some(Self::SetContextAccessIndicator),
            25 => Some(Self::GetUserProfileInfo),
            26 => Some(Self::RefreshSignInCookies),
            27 => Some(Self::AttachPanel),
            28 => Some(Self::DetachPanel),
            29 => Some(Self::SetAudioDucking),
            30 => Some(Self::LogBeginAsyncEvent),
            31 => Some(Self::LogEndAsyncEvent),
            32 => Some(Self::LogInstantEvent),
            33 => Some(Self::JournalClear),
            34 => Some(Self::JournalSnapshot),
            35 => Some(Self::JournalStart),
            36 => Some(Self::JournalStop),
            37 => Some(Self::JournalRecordFeedback),
            38 => Some(Self::OnUserInputSubmitted),
            39 => Some(Self::OnResponseRated),
            40 => Some(Self::OnResponseStarted),
            41 => Some(Self::OnResponseStopped),
            42 => Some(Self::OnSessionTerminated),
            43 => Some(Self::OnTurnCompleted),
            45 => Some(Self::ScrollTo),
            46 => Some(Self::SetSyntheticExperimentState),
            47 => Some(Self::OpenOsPermissionSettingsMenu),
            48 => Some(Self::GetOsMicrophonePermissionStatus),
            49 => Some(Self::PinTabs),
            50 => Some(Self::UnpinTabs),
            51 => Some(Self::UnpinAllTabs),
            52 => Some(Self::SubscribeToPinCandidates),
            54 => Some(Self::GetZeroStateSuggestionsForFocusedTab),
            55 => Some(Self::GetZeroStateSuggestionsAndSubscribe),
            56 => Some(Self::SetClosedCaptioningSetting),
            57 => Some(Self::DropScrollToHighlight),
            58 => Some(Self::MaybeRefreshUserStatus),
            59 => Some(Self::OnClosedCaptionsShown),
            60 => Some(Self::CreateTask),
            61 => Some(Self::PerformActions),
            63 => Some(Self::SubscribeToPageMetadata),
            64 => Some(Self::SwitchConversation),
            65 => Some(Self::RegisterConversation),
            66 => Some(Self::OnReaction),
            67 => Some(Self::OnContextUploadCompleted),
            68 => Some(Self::OnContextUploadStarted),
            69 => Some(Self::SetActuationOnWebSetting),
            70 => Some(Self::OnModeChange),
            71 => Some(Self::SubscribeToCaptureRegion),
            74 => Some(Self::InterruptActorTask),
            75 => Some(Self::UninterruptActorTask),
            76 => Some(Self::ActivateTab),
            77 => Some(Self::CreateActorTab),
            78 => Some(Self::OpenPasswordManagerSettingsPage),
            80 => Some(Self::SetOnboardingCompleted),
            81 => Some(Self::SubscribeToTabData),
            82 => Some(Self::CreateSkill),
            83 => Some(Self::UpdateSkill),
            84 => Some(Self::GetSkill),
            85 => Some(Self::CancelActions),
            86 => Some(Self::ShowManageSkillsUi),
            87 => Some(Self::AutofillSuggestionDialogOnFormPresented),
            88 => Some(Self::AutofillSuggestionDialogOnFormPreviewChanged),
            89 => Some(Self::AutofillSuggestionDialogOnFormConfirmed),
            90 => Some(Self::OnMicrophoneStatusChange),
            91 => Some(Self::RecordSkillsWebClientEvent),
            92 => Some(Self::DeleteCapturedRegion),
            93 => Some(Self::OnActionSubmitted),
            94 => Some(Self::SubscribeToTabFavicon),
            95 => Some(Self::ShowBrowseSkillsUi),
            96 => Some(Self::SubscribeToZoomLevel),
            97 => Some(Self::UnsubscribeFromZoomLevel),
            98 => Some(Self::OnExperimentalTriggeringUpdate),
            99 => Some(Self::OnOptinImpression),
            100 => Some(Self::ProcessCounterAbuseVerdict),
            101 => Some(Self::GetImageBytesFromTab),
            102 => Some(Self::ActivateTabWithUrl),
            103 => Some(Self::UpdateActorTaskStepProgress),
            104 => Some(Self::OpenPinnedTabPicker),
            105 => Some(Self::OpenContactInfoSettingsPage),
            106 => Some(Self::SetClientStorageItem),
            107 => Some(Self::ClearClientStorage),
            108 => Some(Self::GetSendTabToSelfDevices),
            109 => Some(Self::OnInputFocused),
            110 => Some(Self::OnTooltipImpression),
            111 => Some(Self::OnTooltipHidden),
            112 => Some(Self::OnOptinRejected),
            113 => Some(Self::OnUserInputHeldForOnboarding),
            114 => Some(Self::SetGuestUrlQueryParam),
            115 => Some(Self::SwitchAssistant),
            116 => Some(Self::ShowDrivePicker),
            117 => Some(Self::SubscribeToActionFirstSuggestions),
            118 => Some(Self::SendTabToSelf),
            119 => Some(Self::ReportScriptToolRejections),
            120 => Some(Self::UpdateConversationStatus),
            _ => None,
        }
    }

    /// `ToString(GlicHostApiRequestId)`: the name of the request, without the
    /// `k` of the C++ name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WebClientCreated => "WebClientCreated",
            Self::WebClientInitialized => "WebClientInitialized",
            Self::CreateTab => "CreateTab",
            Self::OpenGlicSettingsPage => "OpenGlicSettingsPage",
            Self::ClosePanel => "ClosePanel",
            Self::ClosePanelAndShutdown => "ClosePanelAndShutdown",
            Self::ShowProfilePicker => "ShowProfilePicker",
            Self::GetModelQualityClientId => "GetModelQualityClientId",
            Self::GetContextFromFocusedTab => "GetContextFromFocusedTab",
            Self::GetContextFromTab => "GetContextFromTab",
            Self::GetContextForActorFromTab => "GetContextForActorFromTab",
            Self::SetMaximumNumberOfPinnedTabs => "SetMaximumNumberOfPinnedTabs",
            Self::StopActorTask => "StopActorTask",
            Self::PauseActorTask => "PauseActorTask",
            Self::ResumeActorTask => "ResumeActorTask",
            Self::ResizeWindow => "ResizeWindow",
            Self::EnableDragResize => "EnableDragResize",
            Self::SetMinimumWidgetSize => "SetMinimumWidgetSize",
            Self::SetMicrophonePermissionState => "SetMicrophonePermissionState",
            Self::SetLocationPermissionState => "SetLocationPermissionState",
            Self::SetTabContextPermissionState => "SetTabContextPermissionState",
            Self::SetContextAccessIndicator => "SetContextAccessIndicator",
            Self::GetUserProfileInfo => "GetUserProfileInfo",
            Self::RefreshSignInCookies => "RefreshSignInCookies",
            Self::AttachPanel => "AttachPanel",
            Self::DetachPanel => "DetachPanel",
            Self::SetAudioDucking => "SetAudioDucking",
            Self::LogBeginAsyncEvent => "LogBeginAsyncEvent",
            Self::LogEndAsyncEvent => "LogEndAsyncEvent",
            Self::LogInstantEvent => "LogInstantEvent",
            Self::JournalClear => "JournalClear",
            Self::JournalSnapshot => "JournalSnapshot",
            Self::JournalStart => "JournalStart",
            Self::JournalStop => "JournalStop",
            Self::JournalRecordFeedback => "JournalRecordFeedback",
            Self::OnUserInputSubmitted => "OnUserInputSubmitted",
            Self::OnResponseRated => "OnResponseRated",
            Self::OnResponseStarted => "OnResponseStarted",
            Self::OnResponseStopped => "OnResponseStopped",
            Self::OnSessionTerminated => "OnSessionTerminated",
            Self::OnTurnCompleted => "OnTurnCompleted",
            Self::ScrollTo => "ScrollTo",
            Self::SetSyntheticExperimentState => "SetSyntheticExperimentState",
            Self::OpenOsPermissionSettingsMenu => "OpenOsPermissionSettingsMenu",
            Self::GetOsMicrophonePermissionStatus => "GetOsMicrophonePermissionStatus",
            Self::PinTabs => "PinTabs",
            Self::UnpinTabs => "UnpinTabs",
            Self::UnpinAllTabs => "UnpinAllTabs",
            Self::SubscribeToPinCandidates => "SubscribeToPinCandidates",
            Self::GetZeroStateSuggestionsForFocusedTab => "GetZeroStateSuggestionsForFocusedTab",
            Self::GetZeroStateSuggestionsAndSubscribe => "GetZeroStateSuggestionsAndSubscribe",
            Self::SetClosedCaptioningSetting => "SetClosedCaptioningSetting",
            Self::DropScrollToHighlight => "DropScrollToHighlight",
            Self::MaybeRefreshUserStatus => "MaybeRefreshUserStatus",
            Self::OnClosedCaptionsShown => "OnClosedCaptionsShown",
            Self::CreateTask => "CreateTask",
            Self::PerformActions => "PerformActions",
            Self::SubscribeToPageMetadata => "SubscribeToPageMetadata",
            Self::SwitchConversation => "SwitchConversation",
            Self::RegisterConversation => "RegisterConversation",
            Self::OnReaction => "OnReaction",
            Self::OnContextUploadCompleted => "OnContextUploadCompleted",
            Self::OnContextUploadStarted => "OnContextUploadStarted",
            Self::SetActuationOnWebSetting => "SetActuationOnWebSetting",
            Self::OnModeChange => "OnModeChange",
            Self::SubscribeToCaptureRegion => "SubscribeToCaptureRegion",
            Self::InterruptActorTask => "InterruptActorTask",
            Self::UninterruptActorTask => "UninterruptActorTask",
            Self::ActivateTab => "ActivateTab",
            Self::CreateActorTab => "CreateActorTab",
            Self::OpenPasswordManagerSettingsPage => "OpenPasswordManagerSettingsPage",
            Self::SetOnboardingCompleted => "SetOnboardingCompleted",
            Self::SubscribeToTabData => "SubscribeToTabData",
            Self::CreateSkill => "CreateSkill",
            Self::UpdateSkill => "UpdateSkill",
            Self::GetSkill => "GetSkill",
            Self::CancelActions => "CancelActions",
            Self::ShowManageSkillsUi => "ShowManageSkillsUi",
            Self::AutofillSuggestionDialogOnFormPresented => {
                "AutofillSuggestionDialogOnFormPresented"
            }
            Self::AutofillSuggestionDialogOnFormPreviewChanged => {
                "AutofillSuggestionDialogOnFormPreviewChanged"
            }
            Self::AutofillSuggestionDialogOnFormConfirmed => {
                "AutofillSuggestionDialogOnFormConfirmed"
            }
            Self::OnMicrophoneStatusChange => "OnMicrophoneStatusChange",
            Self::RecordSkillsWebClientEvent => "RecordSkillsWebClientEvent",
            Self::DeleteCapturedRegion => "DeleteCapturedRegion",
            Self::OnActionSubmitted => "OnActionSubmitted",
            Self::SubscribeToTabFavicon => "SubscribeToTabFavicon",
            Self::ShowBrowseSkillsUi => "ShowBrowseSkillsUi",
            Self::SubscribeToZoomLevel => "SubscribeToZoomLevel",
            Self::UnsubscribeFromZoomLevel => "UnsubscribeFromZoomLevel",
            Self::OnExperimentalTriggeringUpdate => "OnExperimentalTriggeringUpdate",
            Self::OnOptinImpression => "OnOptinImpression",
            Self::ProcessCounterAbuseVerdict => "ProcessCounterAbuseVerdict",
            Self::GetImageBytesFromTab => "GetImageBytesFromTab",
            Self::ActivateTabWithUrl => "ActivateTabWithUrl",
            Self::UpdateActorTaskStepProgress => "UpdateActorTaskStepProgress",
            Self::OpenPinnedTabPicker => "OpenPinnedTabPicker",
            Self::OpenContactInfoSettingsPage => "OpenContactInfoSettingsPage",
            Self::SetClientStorageItem => "SetClientStorageItem",
            Self::ClearClientStorage => "ClearClientStorage",
            Self::GetSendTabToSelfDevices => "GetSendTabToSelfDevices",
            Self::OnInputFocused => "OnInputFocused",
            Self::OnTooltipImpression => "OnTooltipImpression",
            Self::OnTooltipHidden => "OnTooltipHidden",
            Self::OnOptinRejected => "OnOptinRejected",
            Self::OnUserInputHeldForOnboarding => "OnUserInputHeldForOnboarding",
            Self::SetGuestUrlQueryParam => "SetGuestUrlQueryParam",
            Self::SwitchAssistant => "SwitchAssistant",
            Self::ShowDrivePicker => "ShowDrivePicker",
            Self::SubscribeToActionFirstSuggestions => "SubscribeToActionFirstSuggestions",
            Self::SendTabToSelf => "SendTabToSelf",
            Self::ReportScriptToolRejections => "ReportScriptToolRejections",
            Self::UpdateConversationStatus => "UpdateConversationStatus",
        }
    }
}

/// `ToString(GlicHostApiRequestId)` of the C++ code.
pub fn to_string(request_id: GlicHostApiRequestId) -> &'static str {
    request_id.as_str()
}

// Records the count of a request, given its number and its name. An unknown
// number has no name, and then only the status counts are recorded.
fn log_request_count(raw_id: i32, request_type: Option<&str>, event: GlicRequestEvent) {
    if let Some(request_type) = request_type {
        record(
            &format!("Glic.Api.RequestCounts.{request_type}"),
            event as i64,
        );
    }
    if raw_id > 0 {
        let status = match event {
            GlicRequestEvent::RequestReceived => Some("Glic.Api.StatusCounts.Received"),
            GlicRequestEvent::RequestReceivedWhileInactive => {
                Some("Glic.Api.StatusCounts.Inactive")
            }
            GlicRequestEvent::RequestHandlerException => Some("Glic.Api.StatusCounts.Error"),
            GlicRequestEvent::ResponseSent => None,
        };
        if let Some(name) = status {
            record(name, i64::from(raw_id));
        }
    }
}

/// `LogApiRequestCount(GlicHostApiRequestId, mojom::GlicRequestEvent)`.
pub fn log_api_request_count(request_type_id: GlicHostApiRequestId, event: GlicRequestEvent) {
    log_request_count(
        request_type_id as i32,
        Some(request_type_id.as_str()),
        event,
    );
}

/// `LogApiRequestCount(int32_t, mojom::GlicRequestEvent)`: the request id as a
/// number, as it comes from the mojom message. A number that is not a known
/// request is counted in the status histograms only.
pub fn log_api_request_count_raw(request_type_id: i32, event: GlicRequestEvent) {
    let request_type =
        GlicHostApiRequestId::from_raw(request_type_id).map(GlicHostApiRequestId::as_str);
    log_request_count(request_type_id, request_type, event);
}

/// `LogApiRequestLatency(GlicHostApiRequestId, base::TimeDelta)`.
pub fn log_api_request_latency(request_type_id: GlicHostApiRequestId, latency: TimeDelta) {
    record(
        &format!("Glic.Api.RequestHostLatency.{}", request_type_id.as_str()),
        latency.in_millis(),
    );
}

// `base::ElapsedTimer::Elapsed()` as a time delta.
fn elapsed_since(start: Instant) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX))
}

/// `WrapCallbackToLogApiRequestLatency`: returns a callback that records the
/// time from this call to the call of the returned callback, then runs
/// `callback`. `Args` is the tuple of the callback's arguments: `()` for none,
/// `(T,)` for one.
pub fn wrap_callback_to_log_api_request_latency<Args: 'static>(
    request_id: GlicHostApiRequestId,
    callback: impl FnOnce(Args) + 'static,
) -> impl FnOnce(Args) + 'static {
    let timer = Instant::now();
    move |args: Args| {
        log_api_request_latency(request_id, elapsed_since(timer));
        callback(args);
    }
}

/// `WrapCallbackToLogApiRequestWithLatency`: counts the request as received, then
/// wraps the callback as [`wrap_callback_to_log_api_request_latency`] does.
pub fn wrap_callback_to_log_api_request_with_latency<Args: 'static>(
    request_id: GlicHostApiRequestId,
    callback: impl FnOnce(Args) + 'static,
) -> impl FnOnce(Args) + 'static {
    log_api_request_count(request_id, GlicRequestEvent::RequestReceived);
    wrap_callback_to_log_api_request_latency(request_id, callback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn names_of_requests() {
        assert_eq!(
            "WebClientCreated",
            GlicHostApiRequestId::WebClientCreated.as_str()
        );
        assert_eq!(
            "UpdateConversationStatus",
            to_string(GlicHostApiRequestId::UpdateConversationStatus)
        );
        assert_eq!(
            Some(GlicHostApiRequestId::ClosePanel),
            GlicHostApiRequestId::from_raw(5)
        );
        assert_eq!(None, GlicHostApiRequestId::from_raw(16));
        assert_eq!(None, GlicHostApiRequestId::from_raw(0));
    }

    #[test]
    fn count_records_request_and_status() {
        log_api_request_count(
            GlicHostApiRequestId::CreateTab,
            GlicRequestEvent::RequestReceived,
        );
        log_api_request_count(
            GlicHostApiRequestId::CreateTab,
            GlicRequestEvent::ResponseSent,
        );
        let all = histograms();
        assert_eq!(vec![0, 1], all.samples("Glic.Api.RequestCounts.CreateTab"));
        assert_eq!(vec![3], all.samples("Glic.Api.StatusCounts.Received"));
        assert_eq!(0, all.total("Glic.Api.StatusCounts.Error"));
    }

    #[test]
    fn unknown_number_only_counts_status() {
        log_api_request_count_raw(16, GlicRequestEvent::RequestHandlerException);
        let all = histograms();
        assert_eq!(vec![16], all.samples("Glic.Api.StatusCounts.Error"));
        assert_eq!(0, all.total("Glic.Api.RequestCounts.CreateTab"));
    }

    #[test]
    fn latency_is_recorded_in_milliseconds() {
        log_api_request_latency(GlicHostApiRequestId::ClosePanel, TimeDelta::from_millis(42));
        assert!(histograms().count("Glic.Api.RequestHostLatency.ClosePanel", 42) >= 1);
    }

    #[test]
    fn wrapped_callback_runs_once_and_records_latency() {
        let ran = Rc::new(Cell::new(0));
        let seen = Rc::clone(&ran);
        let callback = wrap_callback_to_log_api_request_with_latency(
            GlicHostApiRequestId::ShowDrivePicker,
            move |(value,): (i32,)| seen.set(value),
        );
        callback((7,));
        assert_eq!(7, ran.get());
        assert_eq!(
            1,
            histograms().total("Glic.Api.RequestHostLatency.ShowDrivePicker")
        );
    }
}
