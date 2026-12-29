// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/journeys/journey_row.{h,cc}`.

use chromium_base::time::Time;

/// `journeys::JourneyHistoryEntry`: a visit in history, by its time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JourneyHistoryEntry {
    /// Timestamp of the visit in history.
    pub visit_time: Time,
}

impl JourneyHistoryEntry {
    /// `explicit JourneyHistoryEntry(base::Time visit_time)`.
    pub fn new(visit_time: Time) -> Self {
        Self { visit_time }
    }
}

/// `journeys::JourneyContinuationQuery`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JourneyContinuationQuery {
    pub title: String,
    pub prompt: String,
}

impl JourneyContinuationQuery {
    /// `JourneyContinuationQuery(std::string title, std::string prompt)`.
    pub fn new(title: String, prompt: String) -> Self {
        Self { title, prompt }
    }
}

/// `journeys::JourneyHistoryEntryCollection`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JourneyHistoryEntryCollection {
    /// Complete section heading, shown as-is.
    pub title: String,
    /// Items in display order. Each references one of the journey's
    /// `history_entries` by visit timestamp.
    pub items: Vec<JourneyHistoryEntry>,
}

impl JourneyHistoryEntryCollection {
    /// `JourneyHistoryEntryCollection(std::string title, items)`.
    pub fn new(title: String, items: Vec<JourneyHistoryEntry>) -> Self {
        Self { title, items }
    }
}

/// `journeys::JourneyRow`: a journey as it is stored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JourneyRow {
    /// Unique identifier for the journey (GUID).
    pub journey_id: String,
    /// Display title of the journey.
    pub title: String,
    /// Creation timestamp of the journey.
    pub creation_time: Time,
    /// Optional emoji representing the journey.
    pub emoji: Option<String>,
    /// Optional long overview summary.
    pub overview: Option<String>,
    /// Optional short overview summary.
    pub short_overview: Option<String>,
    /// Associated visit entries.
    pub history_entries: Vec<JourneyHistoryEntry>,
    /// Associated continuation query suggestions.
    pub continuation_queries: Vec<JourneyContinuationQuery>,
    /// Collections of similar pages, in display order.
    pub collections: Vec<JourneyHistoryEntryCollection>,
}

impl JourneyRow {
    /// The constructor with every field. The optional and list fields default
    /// to empty values in the C++ default arguments.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        journey_id: String,
        title: String,
        creation_time: Time,
        emoji: Option<String>,
        overview: Option<String>,
        short_overview: Option<String>,
        history_entries: Vec<JourneyHistoryEntry>,
        continuation_queries: Vec<JourneyContinuationQuery>,
        collections: Vec<JourneyHistoryEntryCollection>,
    ) -> Self {
        Self {
            journey_id,
            title,
            creation_time,
            emoji,
            overview,
            short_overview,
            history_entries,
            continuation_queries,
            collections,
        }
    }
}
