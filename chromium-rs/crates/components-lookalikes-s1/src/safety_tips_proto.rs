// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `components/lookalikes/core/safety_tips.proto`, package
//! `reputation`.
//!
//! The generated code is not in `chromium-proto`, so the messages are written
//! here as plain data. Proto2 fields with presence are `Option`s, and the
//! getters return the default, as the generated C++ getters do.

/// `reputation::FlaggedPage::FlagType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlagType(pub i32);

impl FlagType {
    pub const UNKNOWN: FlagType = FlagType(0);
    pub const BAD_REP: FlagType = FlagType(1);
    pub const YOUNG_DOMAIN: FlagType = FlagType(2);
}

/// `reputation::FlaggedPage`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlaggedPage {
    pub pattern: Option<String>,
    pub r#type: Option<FlagType>,
}

/// `reputation::UrlPattern`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlPattern {
    pub pattern: Option<String>,
    /// Indices of cohorts; may hold invalid indices.
    pub cohort_index: Vec<u32>,
}

impl UrlPattern {
    /// `pattern()`: the pattern, or "" when it is not set.
    pub fn pattern(&self) -> &str {
        self.pattern.as_deref().unwrap_or("")
    }
}

/// `reputation::HostPattern`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostPattern {
    pub regex: Option<String>,
}

/// `reputation::HeuristicLaunchConfig::Heuristic`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heuristic(pub i32);

impl Heuristic {
    pub const HEURISTIC_UNKNOWN: Heuristic = Heuristic(0);
    pub const HEURISTIC_CHARACTER_SWAP_ENGAGED_SITES: Heuristic = Heuristic(1);
    pub const HEURISTIC_CHARACTER_SWAP_TOP_SITES: Heuristic = Heuristic(2);
    pub const HEURISTIC_COMBO_SQUATTING_TOP_DOMAINS: Heuristic = Heuristic(3);
    pub const HEURISTIC_COMBO_SQUATTING_ENGAGED_SITES: Heuristic = Heuristic(4);
}

/// `reputation::HeuristicLaunchConfig`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeuristicLaunchConfig {
    pub heuristic: Option<Heuristic>,
    pub launch_percentage: Option<u32>,
}

/// `reputation::Cohort`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cohort {
    /// Indexes in `allowed_pattern`. May hold invalid indices.
    pub allowed_index: Vec<u32>,
    /// Indexes in `canonical_pattern`. May hold invalid indices.
    pub canonical_index: Vec<u32>,
}

/// `reputation::SafetyTipsConfig`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SafetyTipsConfig {
    pub version_id: Option<u32>,
    pub flagged_page: Vec<FlaggedPage>,
    pub allowed_pattern: Vec<UrlPattern>,
    pub allowed_target_pattern: Vec<HostPattern>,
    pub common_word: Vec<String>,
    pub launch_config: Vec<HeuristicLaunchConfig>,
    pub canonical_pattern: Vec<UrlPattern>,
    pub cohort: Vec<Cohort>,
}
