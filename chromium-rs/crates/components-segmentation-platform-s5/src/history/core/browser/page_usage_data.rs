// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history/core/browser/page_usage_data.{h,cc}`.

use chromium_base::time::Time;
use url_s2::gurl::GURL;

/// `history::SegmentID`, from `history_types.h`: `int64_t`. That header is
/// not ported in any crate, so the type is defined here.
pub type SegmentId = i64;

/// `PageUsageData`: a per-domain usage data structure, to compute and manage
/// the most visited pages. See `QueryPageUsageSince()`.
///
/// The title is `std::u16string` in C++, which may hold any 16-bit units, so it
/// is kept as `Vec<u16>`.
#[derive(Clone, Debug)]
pub struct PageUsageData {
    id: SegmentId,
    url: GURL,
    title: Vec<u16>,
    visit_count: i32,
    last_visit_timeslot: Time,
    score: f64,
}

impl PageUsageData {
    /// `PageUsageData::PageUsageData`. The score starts at zero, the visit
    /// count at zero, and the last visit at the minimum time.
    pub fn new(id: SegmentId) -> Self {
        PageUsageData {
            id,
            url: GURL::default(),
            title: Vec::new(),
            visit_count: 0,
            last_visit_timeslot: Time::from_origin(chromium_base::time::TimeDelta::MIN),
            score: 0.0,
        }
    }

    /// `PageUsageData::GetID`. Returns the URL ID.
    pub fn get_id(&self) -> SegmentId {
        self.id
    }

    /// `PageUsageData::SetURL`.
    pub fn set_url(&mut self, url: GURL) {
        self.url = url;
    }

    /// `PageUsageData::GetURL`.
    pub fn get_url(&self) -> &GURL {
        &self.url
    }

    /// `PageUsageData::SetTitle`.
    pub fn set_title(&mut self, title: Vec<u16>) {
        self.title = title;
    }

    /// `PageUsageData::GetTitle`.
    pub fn get_title(&self) -> &[u16] {
        &self.title
    }

    /// `PageUsageData::SetVisitCount`. Sets the segment visit count.
    pub fn set_visit_count(&mut self, visit_count: i32) {
        self.visit_count = visit_count;
    }

    /// `PageUsageData::GetVisitCount`.
    pub fn get_visit_count(&self) -> i32 {
        self.visit_count
    }

    /// `PageUsageData::SetLastVisitTimeslot`.
    pub fn set_last_visit_timeslot(&mut self, last_visit_timeslot: Time) {
        self.last_visit_timeslot = last_visit_timeslot;
    }

    /// `PageUsageData::GetLastVisitTimeslot`. Returns the day of the last visit
    /// to the segment.
    pub fn get_last_visit_timeslot(&self) -> Time {
        self.last_visit_timeslot
    }

    /// `PageUsageData::SetScore`.
    pub fn set_score(&mut self, score: f64) {
        self.score = score;
    }

    /// `PageUsageData::GetScore`.
    pub fn get_score(&self) -> f64 {
        self.score
    }
}
