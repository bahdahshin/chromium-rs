//! Port of `chrome/browser/ash/input_method/autocorrect_enums.h`.
//!
//! The values are persisted to logs, so they are kept. `kMaxValue` is `MAX_VALUE`.

/// `ash::input_method::AutocorrectActions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutocorrectActions {
    WindowShown = 0,
    Underlined = 1,
    Reverted = 2,
    UserAcceptedAutocorrect = 3,
    UserActionClearedUnderline = 4,
    UserExitedTextFieldWithUnderline = 5,
    InvalidRange = 6,
}

impl AutocorrectActions {
    /// `AutocorrectActions::kMaxValue`.
    pub const MAX_VALUE: AutocorrectActions = AutocorrectActions::InvalidRange;
}

/// `ash::input_method::AutocorrectCompatibilitySummary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutocorrectCompatibilitySummary {
    WindowShown = 0,
    Underlined = 1,
    Reverted = 2,
    UserAcceptedAutocorrect = 3,
    UserActionClearedUnderline = 4,
    UserExitedTextFieldWithUnderline = 5,
    InvalidRange = 6,
    VeryFastAcceptedAutocorrect = 7,
    FastAcceptedAutocorrect = 8,
    VeryFastRejectedAutocorrect = 9,
    FastRejectedAutocorrect = 10,
    VeryFastExitField = 11,
    FastExitField = 12,
}

impl AutocorrectCompatibilitySummary {
    /// `AutocorrectCompatibilitySummary::kMaxValue`.
    pub const MAX_VALUE: AutocorrectCompatibilitySummary =
        AutocorrectCompatibilitySummary::FastExitField;
}

/// `ash::input_method::AutocorrectInternalStates`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutocorrectInternalStates {
    HandleEmptyRange = 0,
    HandleUnclearedRange = 1,
    HandleNoInputContext = 2,
    HandleInvalidArgs = 3,
    HandleSetRange = 4,
    UnderlineShown = 5,
    SuggestionResolved = 6,
    SuggestionAccepted = 7,
    NoInputContext = 8,
    ErrorSetRange = 9,
    ErrorRangeNotValidated = 10,
    ErrorShowUndoWindow = 11,
    ErrorHideUndoWindow = 12,
    ShowUndoWindow = 13,
    HideUndoWindow = 14,
    HighlightUndoWindow = 15,
    OnFocusEvent = 16,
    OnFocusEventWithPendingSuggestion = 17,
    OnBlurEvent = 18,
    OnBlurEventWithPendingSuggestion = 19,
    TextFieldEditsWithAtLeastOneSuggestion = 20,
    CouldTriggerAutocorrect = 21,
    AppIsInDenylist = 22,
    HandleSuggestionInDenylistedApp = 23,
}

impl AutocorrectInternalStates {
    /// `AutocorrectInternalStates::kMaxValue`.
    pub const MAX_VALUE: AutocorrectInternalStates =
        AutocorrectInternalStates::HandleSuggestionInDenylistedApp;
}

/// `ash::input_method::AutocorrectPreference`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutocorrectPreference {
    Default = 0,
    Enabled = 1,
    Disabled = 2,
    EnabledByDefault = 3,
}

impl AutocorrectPreference {
    /// `AutocorrectPreference::kMaxValue`.
    pub const MAX_VALUE: AutocorrectPreference = AutocorrectPreference::EnabledByDefault;
}

/// `ash::input_method::AutocorrectPrefStateTransition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutocorrectPrefStateTransition {
    Unchanged = 0,
    DefaultToDisabled = 1,
    DefaultToEnabled = 2,
    DisabledToEnabled = 3,
    EnabledToDisabled = 4,
    DefaultToForceEnabled = 5,
    ForceEnabledToDisabled = 6,
    ForceEnabledToDefault = 7,
    ForceEnabledToEnabled = 8,
}

impl AutocorrectPrefStateTransition {
    /// `AutocorrectPrefStateTransition::kMaxValue`.
    pub const MAX_VALUE: AutocorrectPrefStateTransition =
        AutocorrectPrefStateTransition::ForceEnabledToEnabled;
}

/// `ash::input_method::AutocorrectQualityBreakdown`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutocorrectQualityBreakdown {
    SuggestionResolved = 0,
    OriginalTextIsAscii = 1,
    SuggestedTextIsAscii = 2,
    SuggestionSplittedWord = 3,
    SuggestionCapitalizedWord = 4,
    SuggestionLowerCasedWord = 5,
    SuggestionChangeLetterCases = 6,
    SuggestionInsertedLetters = 7,
    SuggestionRemovedLetters = 8,
    SuggestionMutatedLetters = 9,
    SuggestionChangedAccent = 10,
}

impl AutocorrectQualityBreakdown {
    /// `AutocorrectQualityBreakdown::kMaxValue`.
    pub const MAX_VALUE: AutocorrectQualityBreakdown =
        AutocorrectQualityBreakdown::SuggestionChangedAccent;
}

/// `ash::input_method::AutocorrectRejectionBreakdown`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AutocorrectRejectionBreakdown {
    SuggestionRejected = 0,
    RejectionOther = 1,
    UndoWithoutKeyboard = 2,
    UndoWithKeyboard = 3,
    UndoCtrlZ = 4,
    RejectedBackspace = 5,
    RejectedCtrlBackspace = 6,
    RejectedTypingFull = 7,
    RejectedTypingPartial = 8,
    RejectedTypingFullWithExternal = 9,
    RejectedTypingPartialWithExternal = 10,
    RemovedLetters = 11,
    RejectedTypingNoSelection = 12,
    RejectedSelectedInvalidRange = 13,
}

impl AutocorrectRejectionBreakdown {
    /// `AutocorrectRejectionBreakdown::kMaxValue`.
    pub const MAX_VALUE: AutocorrectRejectionBreakdown =
        AutocorrectRejectionBreakdown::RejectedSelectedInvalidRange;
}
