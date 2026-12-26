// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/common/omnibox_focus_state.h`.
//!
//! The C++ `OMNIBOX_FOCUS_*` and `OMNIBOX_FOCUS_CHANGE_*` enumerators are the
//! variants below, without their prefixes.

/// `OmniboxFocusState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OmniboxFocusState {
    /// `OMNIBOX_FOCUS_NONE`: not focused.
    #[default]
    NotFocused = 0,
    /// `OMNIBOX_FOCUS_VISIBLE`: visibly focused.
    Visible = 1,
    /// `OMNIBOX_FOCUS_INVISIBLE`: invisibly focused, i.e. focused with a hidden
    /// caret.
    ///
    /// Omnibox will not look focused visibly but any user key strokes will go to
    /// the omnibox. Only used on desktop by search providers supplying a custom
    /// new tab page with a fakebox.
    Invisible = 2,
}

impl OmniboxFocusState {
    /// `OMNIBOX_FOCUS_STATE_LAST`.
    pub const STATE_LAST: Self = Self::Invisible;
}

/// `OmniboxFocusChangeReason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OmniboxFocusChangeReason {
    /// `OMNIBOX_FOCUS_CHANGE_EXPLICIT`: includes any explicit changes to focus.
    /// (e.g. user clicking to change focus, user tabbing to change focus, any
    /// explicit calls to SetFocus, etc.)
    #[default]
    Explicit = 0,
    /// `OMNIBOX_FOCUS_CHANGE_TAB_SWITCH`: focus changed to restore state from a
    /// tab the user switched to.
    TabSwitch = 1,
    /// `OMNIBOX_FOCUS_CHANGE_TYPING`: focus changed because user started typing.
    /// This only happens when focus state is INVISIBLE (and this results in a
    /// change to VISIBLE).
    Typing = 2,
}

impl OmniboxFocusChangeReason {
    /// `OMNIBOX_FOCUS_CHANGE_REASON_LAST`.
    pub const REASON_LAST: Self = Self::Typing;
}
