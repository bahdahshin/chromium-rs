// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::IMECandidateWindowHandlerInterface`: the calls that the input method
//! makes to the candidate window (the lookup table and the preedit text).
//! Port of `ui/base/ime/ash/ime_candidate_window_handler_interface.h`.
//!
//! The C++ `ui::CandidateWindow` is not in a crate yet, so it is an associated
//! type here.

use ui_gfx_s2::geometry::rect::Rect;

/// `ash::IMECandidateWindowHandlerInterface`.
pub trait IMECandidateWindowHandlerInterface {
    /// `ui::CandidateWindow`: the lookup table that the input method sends.
    type CandidateWindow;

    /// Hides the lookup table.
    fn hide_lookup_table(&mut self);

    /// Called when the input method updates the lookup table. It also shows
    /// the lookup table if it is not showing.
    fn update_lookup_table(&mut self, candidate_window: &Self::CandidateWindow);

    /// Called when the input method updates the preedit text. `text` is UTF-16.
    fn update_preedit_text(&mut self, text: &[u16], cursor_pos: u32, visible: bool);

    /// Called when the application changes its caret or composition bounds.
    fn set_cursor_and_composition_bounds(&mut self, cursor_bounds: Rect, composition_bounds: Rect);

    /// The cursor bounds that `set_cursor_and_composition_bounds` set.
    fn get_cursor_bounds(&self) -> Rect;

    /// Called when the focus state of the text field changes. `is_focused` is
    /// true when the text field gains the focus.
    fn focus_state_changed(&mut self, _is_focused: bool) {}
}
