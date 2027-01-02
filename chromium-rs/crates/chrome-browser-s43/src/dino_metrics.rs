// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/dino/dino_metrics.{h,cc}`.
//!
//! The C++ functions record to `base::UmaHistogram*`. Here the functions take
//! a [`Histograms`] and record the same values under the same names.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use ui_base_s1::page_transition_types::{page_transition_core_type_is, PageTransition};

pub const DINO_BOOKMARK_PROMPT_ELIGIBLE_HISTOGRAM: &str = "WebUI.Dino.BookmarkPrompt.Eligible";
pub const DINO_GAME_START_ENTRY_POINT_HISTOGRAM: &str = "WebUI.Dino.GameStart.EntryPoint";
pub const DINO_HAS_BOOKMARK_HISTOGRAM: &str = "WebUI.Dino.HasBookmark";
pub const DINO_IMPRESSION_SOURCE_HISTOGRAM: &str = "WebUI.Dino.ImpressionSource";
pub const DINO_SAVER_BOOKMARK_RETAINED_28D_HISTOGRAM: &str = "WebUI.Dino.Saver.BookmarkRetained28d";
pub const DINO_SAVER_DAYS_SINCE_SAVE_ANY_ROUTE_HISTOGRAM: &str =
    "WebUI.Dino.Saver.DaysSinceSave.AnyRoute";
pub const DINO_SAVER_DAYS_SINCE_SAVE_BOOKMARK_HISTOGRAM: &str =
    "WebUI.Dino.Saver.DaysSinceSave.Bookmark";
pub const DINO_VISIT_IPH_STATE_HISTOGRAM: &str = "WebUI.Dino.Visit.IphState";

/// Impression sources (reasons the user saw the Chrome Dino game page).
/// The values are persisted to logs: do not renumber them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DinoImpressionSource {
    Typed = 0,
    OmniboxGenerated = 1,
    Link = 2,
    Other = 3,
    NetworkErrorPage = 4,
    Bookmark = 5,
    BookmarkSavedViaPromo = 6,
}

impl DinoImpressionSource {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::BookmarkSavedViaPromo;

    /// The numeric value that the histogram records.
    pub const fn value(self) -> i64 {
        self as i64
    }
}

/// IPH exposure state on qualifying `chrome://dino` visits.
/// The values are persisted to logs: do not renumber them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DinoVisitIphState {
    NotShown = 0,
    ShownNoAction = 1,
    Dismissed = 2,
    Saved = 3,
}

impl DinoVisitIphState {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Saved;

    /// The numeric value that the histogram records.
    pub const fn value(self) -> i64 {
        self as i64
    }
}

/// 0-90 whole days plus the 91+ overflow bucket.
const DAYS_SINCE_SAVE_EXCLUSIVE_MAX: i64 = 91;

/// Records that an offline Dino game-over satisfied bookmark IPH eligibility.
pub fn record_dino_bookmark_prompt_eligible(histograms: &Histograms) {
    histograms.record(DINO_BOOKMARK_PROMPT_ELIGIBLE_HISTOGRAM, 1);
}

/// Records whether the profile currently has `chrome://dino` bookmarked.
pub fn record_dino_has_bookmark(histograms: &Histograms, has_bookmark: bool) {
    histograms.record(DINO_HAS_BOOKMARK_HISTOGRAM, i64::from(has_bookmark));
}

/// Records the impression source for a Dino game page load.
pub fn record_dino_impression_source(histograms: &Histograms, source: DinoImpressionSource) {
    histograms.record(DINO_IMPRESSION_SOURCE_HISTOGRAM, source.value());
}

/// Records the entry point for the first Dino game start on a page.
pub fn record_dino_game_start_entry_point(histograms: &Histograms, source: DinoImpressionSource) {
    histograms.record(DINO_GAME_START_ENTRY_POINT_HISTOGRAM, source.value());
}

/// Records the profile's bookmark IPH state on a qualifying `chrome://dino`
/// visit.
pub fn record_dino_visit_iph_state(histograms: &Histograms, state: DinoVisitIphState) {
    histograms.record(DINO_VISIT_IPH_STATE_HISTOGRAM, state.value());
}

/// Records whole days since the first IPH save (0-90, 91+ overflow). Also logs
/// the bookmark histogram when `source` is `BookmarkSavedViaPromo`.
///
/// Like `UmaHistogramExactLinear`, a negative day count is recorded in the
/// first bucket (0), and a count of 91 or more in the overflow bucket (91).
pub fn record_dino_saver_days_since_save(
    histograms: &Histograms,
    since_save: TimeDelta,
    source: DinoImpressionSource,
) {
    let days = since_save.in_days().clamp(0, DAYS_SINCE_SAVE_EXCLUSIVE_MAX);
    histograms.record(DINO_SAVER_DAYS_SINCE_SAVE_ANY_ROUTE_HISTOGRAM, days);
    if source == DinoImpressionSource::BookmarkSavedViaPromo {
        histograms.record(DINO_SAVER_DAYS_SINCE_SAVE_BOOKMARK_HISTOGRAM, days);
    }
}

/// Records whether an IPH saver still has `chrome://dino` bookmarked 28+ days
/// after saving.
pub fn record_dino_saver_bookmark_retained_28d(histograms: &Histograms, retained: bool) {
    histograms.record(
        DINO_SAVER_BOOKMARK_RETAINED_28D_HISTOGRAM,
        i64::from(retained),
    );
}

/// Maps a `chrome://dino` navigation transition to `DinoImpressionSource`.
/// Maps `AUTO_BOOKMARK` to `BookmarkSavedViaPromo` when `is_iph_saver` is true.
pub fn get_dino_impression_source_from_transition(
    transition: PageTransition,
    is_iph_saver: bool,
) -> DinoImpressionSource {
    if page_transition_core_type_is(transition, PageTransition::AUTO_BOOKMARK) {
        return if is_iph_saver {
            DinoImpressionSource::BookmarkSavedViaPromo
        } else {
            DinoImpressionSource::Bookmark
        };
    }
    if page_transition_core_type_is(transition, PageTransition::TYPED) {
        return DinoImpressionSource::Typed;
    }
    if page_transition_core_type_is(transition, PageTransition::GENERATED) {
        return DinoImpressionSource::OmniboxGenerated;
    }
    if page_transition_core_type_is(transition, PageTransition::LINK) {
        return DinoImpressionSource::Link;
    }
    DinoImpressionSource::Other
}
