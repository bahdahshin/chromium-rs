// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/find_in_page/find_notification_details.h`.

use ui_gfx_s2::geometry::rect::Rect;

/// `find_in_page::FindNotificationDetails`: the result of a find request that
/// is sent to the observers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FindNotificationDetails {
    /// The find-in-page request whose results we're returning.
    request_id: i32,
    /// How many matches were found.
    number_of_matches: i32,
    /// Where selection occurred (screen coordinate).
    selection_rect: Rect,
    /// The ordinal of the currently selected match.
    active_match_ordinal: i32,
    /// Whether this is the last Find Result update.
    final_update: bool,
}

impl FindNotificationDetails {
    /// `FindNotificationDetails(int request_id, int number_of_matches, const
    /// gfx::Rect& selection_rect, int active_match_ordinal, bool final_update)`.
    pub fn new(
        request_id: i32,
        number_of_matches: i32,
        selection_rect: Rect,
        active_match_ordinal: i32,
        final_update: bool,
    ) -> Self {
        Self {
            request_id,
            number_of_matches,
            selection_rect,
            active_match_ordinal,
            final_update,
        }
    }

    /// `request_id()`.
    pub fn request_id(&self) -> i32 {
        self.request_id
    }

    /// `number_of_matches()`.
    pub fn number_of_matches(&self) -> i32 {
        self.number_of_matches
    }

    /// `selection_rect()`.
    pub fn selection_rect(&self) -> Rect {
        self.selection_rect
    }

    /// `active_match_ordinal()`.
    pub fn active_match_ordinal(&self) -> i32 {
        self.active_match_ordinal
    }

    /// `final_update()`.
    pub fn final_update(&self) -> bool {
        self.final_update
    }
}

impl Default for FindNotificationDetails {
    /// `FindNotificationDetails()`: request id 0, no matches, the active match
    /// ordinal -1, and not a final update. The selection rect is empty.
    fn default() -> Self {
        Self {
            request_id: 0,
            number_of_matches: -1,
            selection_rect: Rect::default(),
            active_match_ordinal: -1,
            final_update: false,
        }
    }
}
