// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `chrome/browser/ui/webui/context_hub/context_hub.mojom` that the
//! topic feedback conversions use. The generated bindings are not in any crate,
//! so these are plain Rust types with the same fields and enum values.

use chromium_base::time::Time;

/// `browser.context_hub.mojom.TopicDefectCategory`. The values are stored in
/// prefs, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopicDefectCategory {
    IrrelevantInformationIncluded = 0,
    RelatedInformationMissing = 1,
    TitleWrongOrVague = 2,
    EmojiWrong = 3,
    OverviewInaccurate = 4,
    TooBroad = 5,
    CombinesSeparateTopics = 6,
    TooNarrowOrFragmented = 7,
    IncidentalBrowsing = 8,
    DuplicateOfAnotherTopic = 9,
    SensitiveTopic = 10,
    Other = 11,
    Outdated = 12,
}

impl TopicDefectCategory {
    /// The integer value of the category.
    pub const fn value(self) -> i32 {
        self as i32
    }

    /// `mojom::IsKnownEnumValue`: the category for `raw`, or `None` if this
    /// build does not know the value.
    pub const fn from_i32(raw: i32) -> Option<Self> {
        Some(match raw {
            0 => Self::IrrelevantInformationIncluded,
            1 => Self::RelatedInformationMissing,
            2 => Self::TitleWrongOrVague,
            3 => Self::EmojiWrong,
            4 => Self::OverviewInaccurate,
            5 => Self::TooBroad,
            6 => Self::CombinesSeparateTopics,
            7 => Self::TooNarrowOrFragmented,
            8 => Self::IncidentalBrowsing,
            9 => Self::DuplicateOfAnotherTopic,
            10 => Self::SensitiveTopic,
            11 => Self::Other,
            12 => Self::Outdated,
            _ => return None,
        })
    }
}

/// `browser.context_hub.mojom.TopicRating`. The values are stored in prefs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TopicRating {
    #[default]
    Unrated = 0,
    Liked = 1,
    Disliked = 2,
}

impl TopicRating {
    /// The integer value of the rating.
    pub const fn value(self) -> i32 {
        self as i32
    }

    /// The rating for `raw`, or `None` if this build does not know the value.
    pub const fn from_i32(raw: i32) -> Option<Self> {
        Some(match raw {
            0 => Self::Unrated,
            1 => Self::Liked,
            2 => Self::Disliked,
            _ => return None,
        })
    }
}

/// `browser.context_hub.mojom.TopicSnapshot`.
#[derive(Clone, Debug, PartialEq)]
pub struct TopicSnapshot {
    pub title: String,
    /// Empty if the Topic had no emoji when rated.
    pub emoji: String,
    /// Empty if the Topic had no overview when rated.
    pub overview: String,
    pub visit_times: Vec<Time>,
    pub time_rated: Time,
}

/// `browser.context_hub.mojom.TopicQueryFeedback`.
#[derive(Clone, Debug, PartialEq)]
pub struct TopicQueryFeedback {
    pub index: i32,
    pub query_text: String,
    pub liked: bool,
}

/// `browser.context_hub.mojom.DuplicateTopicSnapshot`.
#[derive(Clone, Debug, PartialEq)]
pub struct DuplicateTopicSnapshot {
    pub id: String,
    pub title: String,
    pub visit_times: Vec<Time>,
}

/// `browser.context_hub.mojom.TopicCollectionFeedback`.
#[derive(Clone, Debug, PartialEq)]
pub struct TopicCollectionFeedback {
    pub title: String,
    pub rating: TopicRating,
    pub rejected_item_visits: Vec<Time>,
}

/// `browser.context_hub.mojom.TopicFeedback`. `duplicate_of` is the nullable
/// field of the mojom struct.
#[derive(Clone, Debug, PartialEq)]
pub struct TopicFeedback {
    pub id: String,
    pub snapshot: TopicSnapshot,
    pub rating: TopicRating,
    pub defects: Vec<TopicDefectCategory>,
    pub comment: String,
    pub query_feedbacks: Vec<TopicQueryFeedback>,
    pub rejected_visits: Vec<Time>,
    pub duplicate_of: Option<DuplicateTopicSnapshot>,
    pub collection_feedbacks: Vec<TopicCollectionFeedback>,
}

/// `browser.context_hub.mojom.SkillRecordingActionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkillRecordingActionType {
    /// A left mouse button click on an interactive element on the active page.
    #[default]
    LeftClick,
    /// Switching to an HTTP/HTTPS tab or browser window.
    TabChange,
    /// Committing a primary main-frame HTTP/HTTPS navigation in the active tab.
    Navigation,
}
