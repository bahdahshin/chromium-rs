// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/suggestions/suggestion_hiding_reason.h`:
//! the reasons for closing the Autofill popup.
//!
//! The values are persisted to logs. They must not be renumbered, and a value
//! must not be reused. Value 5 is not defined in the C++, and value 20 was
//! deprecated (`kOverlappingWithFastCheckoutSurface`).

/// This reason is passed whenever a popup needs to be closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SuggestionHidingReason {
    /// A suggestion was accepted.
    AcceptSuggestion = 0,
    /// An interstitial page displaces the popup.
    AttachInterstitialPage = 1,
    /// The text field is no longer edited, sent directly before a focus
    /// change. Deprecated in favor of `FocusChanged`.
    EndEditing = 2,
    /// Focus removed from field. Follows `EndEditing`.
    FocusChanged = 3,
    /// Scrolling or zooming into the page displaces the popup.
    ContentAreaMoved = 4,
    /// The popup is or would become empty.
    NoSuggestions = 6,
    /// The renderer explicitly requested closing the popup.
    RendererEvent = 7,
    /// The tab with the popup is destroyed, hidden or has become inactive.
    TabGone = 8,
    /// The popup contains stale data.
    StaleData = 9,
    /// The user explicitly dismissed the popup (e.g. ESC key).
    UserAborted = 10,
    /// The popup view (or its controller) goes out of scope.
    ViewDestroyed = 11,
    /// The platform-native UI changed (e.g. window resize).
    WidgetChanged = 12,
    /// Not enough space in content area to display one row of the popup.
    InsufficientSpace = 13,
    /// The popup would overlap with another open prompt.
    OverlappingWithAnotherPrompt = 14,
    /// The anchor element is not visible in the content area.
    ElementOutsideOfContentArea = 15,
    /// The frame holds a pointer lock.
    MouseLocked = 16,
    /// The password generation popup would overlap and hide autofill popup.
    OverlappingWithPasswordGenerationPopup = 17,
    /// The Touch To Fill surface is shown instead of autofill suggestions.
    OverlappingWithTouchToFillSurface = 18,
    /// The context menu is shown instead of the autofill suggestions.
    OverlappingWithAutofillContextMenu = 19,
    /// The picture-in-picture window overlaps with the autofill suggestions.
    OverlappingWithPictureInPictureWindow = 21,
    /// The context menu was opened.
    ContextMenuOpened = 22,
    /// No frame currently has focus.
    NoFrameHasFocus = 23,
    /// Closing a sub-popup, e.g. by moving the mouse out of the suggestion.
    ExpandedSuggestionCollapsedSubPopup = 24,
    /// The field's value changed. Currently only used for Compose popups,
    /// which close in response to user edits of the focused field.
    FieldValueChanged = 25,
    /// When a Compose popup loses focus, another popup is shown for a few
    /// seconds, then closed by a timer. Currently only used for Compose.
    FadeTimerExpired = 26,
    /// The popup search bar loses focus.
    SearchBarFocusLost = 27,
    /// The caller requested to hide the popup.
    HiddenByCaller = 28,
    /// An HTML form popup was already open when trying to show the popup.
    OverlappingWithHtmlFormPopup = 29,
    /// An HTML form popup was opened after the autofill popup.
    HtmlFormPopupOpened = 30,
}

impl SuggestionHidingReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::HtmlFormPopupOpened;
}
