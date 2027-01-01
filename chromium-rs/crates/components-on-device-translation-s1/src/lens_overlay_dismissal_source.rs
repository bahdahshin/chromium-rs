// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/lens/lens_overlay_dismissal_source.h`.
//!
//! The values are persisted to logs, so they must not be renumbered.

/// `LensOverlayDismissalSource`, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LensOverlayDismissalSource {
    OverlayCloseButton = 0,
    OverlayBackgroundClick = 1,
    SidePanelCloseButton = 2,
    Toolbar = 3,
    PageChanged = 4,
    TabContentsDiscarded = 5,
    TabBackgroundedWhileScreenshotting = 6,
    ErrorScreenshotCreationFailed = 7,
    ErrorScreenshotEncodingFailed = 8,
    EscapeKeyPress = 9,
    UnexpectedSidePanelOpen = 10,
    Fullscreened = 11,
    TabDragNewWindow = 12,
    TabClosed = 13,
    RendererClosedObsolete = 14,
    FindInPageInvoked = 15,
    PreselectionToastExitButton = 16,
    SidePanelEntryReplaced = 17,
    SearchBubbleCloseButton = 18,
    OverlayRendererClosedNormally = 19,
    OverlayRendererClosedUnexpectedly = 20,
    PageRendererClosedNormally = 21,
    PageRendererClosedUnexpectedly = 22,
    DefaultSearchEngineChange = 23,
    BottomSheetDismissed = 24,
    AccessibilityEscapeGesture = 25,
    NewLensInvocation = 26,
    LensPermissionsDenied = 27,
    LowMemory = 28,
    NetworkIssue = 29,
    PreselectionToastEscapeKeyPress = 30,
    SearchWithCameraRequested = 31,
    FREPromoNextButton = 32,
    ReaderModeActivated = 33,
    TabBackgroundedWhileInitializing = 34,
    ContextualTasksQuerySubmitted = 35,
    ContextualTasksContextCleared = 36,
    ContextualTasksComposeboxLensButtonClick = 37,
    ContextualTasksImageUploadsDisabled = 38,
    ContextualTasksLensChipRemoved = 39,
    ContextualTasksSrpToAimTransition = 40,
}

impl LensOverlayDismissalSource {
    /// C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ContextualTasksSrpToAimTransition;
}
