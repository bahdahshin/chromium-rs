// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/journeys/journey.{h,cc}`.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

use super::journey_row::JourneyContinuationQuery;

/// `journeys::JourneyVisit`: a visit with its URL and title resolved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JourneyVisit {
    /// Resolved URL of the visit from the history database.
    pub url: GURL,
    /// Resolved page title of the visit, as UTF-16.
    pub title: Vec<u16>,
    /// Time of the visit. It identifies the visit in the history database.
    pub visit_time: Time,
    /// True when the visit came from another device through sync (it has a
    /// non-empty `originator_cache_guid`). Local visits are never foreign.
    pub is_foreign: bool,
}

impl JourneyVisit {
    /// `JourneyVisit(GURL url, std::u16string title, base::Time, bool)`.
    pub fn new(url: GURL, title: Vec<u16>, visit_time: Time, is_foreign: bool) -> Self {
        Self {
            url,
            title,
            visit_time,
            is_foreign,
        }
    }
}

/// `journeys::JourneyVisitCollection`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JourneyVisitCollection {
    /// Complete section heading, shown as-is.
    pub title: String,
    /// Resolved items, in display order.
    pub visits: Vec<JourneyVisit>,
}

impl JourneyVisitCollection {
    /// `JourneyVisitCollection(std::string title, std::vector<JourneyVisit>)`.
    pub fn new(title: String, visits: Vec<JourneyVisit>) -> Self {
        Self { title, visits }
    }
}

/// `journeys::Journey`: a journey with its visits resolved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Journey {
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
    /// Resolved visit entries.
    pub visits: Vec<JourneyVisit>,
    /// Associated continuation query suggestions.
    pub continuation_queries: Vec<JourneyContinuationQuery>,
    /// Resolved collections, in display order. Every collection is non-empty
    /// and its visits are a subset of `visits`.
    pub collections: Vec<JourneyVisitCollection>,
}

impl Journey {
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
        visits: Vec<JourneyVisit>,
        continuation_queries: Vec<JourneyContinuationQuery>,
        collections: Vec<JourneyVisitCollection>,
    ) -> Self {
        Self {
            journey_id,
            title,
            creation_time,
            emoji,
            overview,
            short_overview,
            visits,
            continuation_queries,
            collections,
        }
    }
}
