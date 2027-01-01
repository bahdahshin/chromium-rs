// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/web_distiller/core/experiments.h` and `.cc`: which heuristics
//! the web distiller uses to decide whether a page is distillable.

use chromium_base::command_line::CommandLine;
use components_search_provider_logos_s1::web_distiller_switches::{
    distiller_heuristics, DISTILLER_HEURISTICS,
};

/// `web_distiller::DistillerHeuristicsType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DistillerHeuristicsType {
    None,
    OgArticle,
    AdaBoostModel,
    AllArticles,
    AlwaysTrue,
}

/// The part of `base::FieldTrialList` that `GetDistillerHeuristicsType` uses.
pub trait FieldTrialList {
    /// `FieldTrialList::FindFullName(trial_name)`: the group of the trial, or
    /// an empty string. It also makes the trial active, as the C++ does.
    fn find_full_name(&mut self, trial_name: &str) -> String;
}

/// `GetDistillerHeuristicsType()`. `command_line` is the process command line,
/// and `field_trials` is the field trial list of the process.
///
/// # Panics
///
/// Panics if the `--reader-mode-heuristics` value is not one of the known
/// values (`NOTREACHED()` in the C++).
pub fn get_distiller_heuristics_type(
    command_line: &CommandLine,
    field_trials: &mut dyn FieldTrialList,
) -> DistillerHeuristicsType {
    // Get the field trial name first to ensure the experiment is initialized.
    let group_name = field_trials.find_full_name("ReaderModeUI");
    let switch_value = command_line.switch_value(DISTILLER_HEURISTICS);
    if !switch_value.is_empty() {
        return match switch_value {
            distiller_heuristics::ADA_BOOST => DistillerHeuristicsType::AdaBoostModel,
            distiller_heuristics::ALL_ARTICLES => DistillerHeuristicsType::AllArticles,
            distiller_heuristics::OG_ARTICLE => DistillerHeuristicsType::OgArticle,
            distiller_heuristics::ALWAYS_TRUE => DistillerHeuristicsType::AlwaysTrue,
            distiller_heuristics::NONE => DistillerHeuristicsType::None,
            _ => panic!("Invalid value for {DISTILLER_HEURISTICS}: {switch_value}"),
        };
    }
    // `base::StartsWith` with `INSENSITIVE_ASCII`.
    let starts_with = |prefix: &str| {
        group_name.len() >= prefix.len()
            && group_name.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
    };
    if starts_with("AdaBoost") {
        return DistillerHeuristicsType::AdaBoostModel;
    }
    if starts_with("AllArticles") {
        return DistillerHeuristicsType::AllArticles;
    }
    if starts_with("OGArticle") {
        return DistillerHeuristicsType::OgArticle;
    }
    if starts_with("Disabled") {
        return DistillerHeuristicsType::None;
    }
    DistillerHeuristicsType::AdaBoostModel
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A field trial list with named trials. The trials that are looked up
    /// become active.
    #[derive(Default)]
    struct FakeFieldTrials {
        groups: HashMap<String, String>,
        active: Vec<String>,
    }

    impl FakeFieldTrials {
        fn with_group(trial: &str, group: &str) -> Self {
            let mut trials = Self::default();
            trials.groups.insert(trial.to_owned(), group.to_owned());
            trials
        }
    }

    impl FieldTrialList for FakeFieldTrials {
        fn find_full_name(&mut self, trial_name: &str) -> String {
            self.active.push(trial_name.to_owned());
            self.groups.get(trial_name).cloned().unwrap_or_default()
        }
    }

    fn get_type_with_state(
        switch_value: Option<&str>,
        trial_group: Option<&str>,
    ) -> DistillerHeuristicsType {
        let mut command_line = CommandLine::from_argv([]);
        if let Some(value) = switch_value {
            command_line.append_switch(DISTILLER_HEURISTICS, value);
        }
        let mut trials = match trial_group {
            Some(group) => FakeFieldTrials::with_group("ReaderModeUI", group),
            None => FakeFieldTrials::default(),
        };
        get_distiller_heuristics_type(&command_line, &mut trials)
    }

    #[test]
    fn switch_values_map_to_expected_types() {
        assert_eq!(
            get_type_with_state(Some(distiller_heuristics::ADA_BOOST), None),
            DistillerHeuristicsType::AdaBoostModel
        );
        assert_eq!(
            get_type_with_state(Some(distiller_heuristics::ALL_ARTICLES), None),
            DistillerHeuristicsType::AllArticles
        );
        assert_eq!(
            get_type_with_state(Some(distiller_heuristics::OG_ARTICLE), None),
            DistillerHeuristicsType::OgArticle
        );
        assert_eq!(
            get_type_with_state(Some(distiller_heuristics::ALWAYS_TRUE), None),
            DistillerHeuristicsType::AlwaysTrue
        );
        assert_eq!(
            get_type_with_state(Some(distiller_heuristics::NONE), None),
            DistillerHeuristicsType::None
        );
    }

    #[test]
    fn switch_overrides_conflicting_field_trial() {
        assert_eq!(
            get_type_with_state(Some(distiller_heuristics::NONE), Some("AdaBoost_Control")),
            DistillerHeuristicsType::None
        );
        assert_eq!(
            get_type_with_state(Some(distiller_heuristics::ALWAYS_TRUE), Some("Disabled")),
            DistillerHeuristicsType::AlwaysTrue
        );
        assert_eq!(
            get_type_with_state(
                Some(distiller_heuristics::OG_ARTICLE),
                Some("AllArticles_Enabled")
            ),
            DistillerHeuristicsType::OgArticle
        );
    }

    #[test]
    fn switch_still_activates_field_trial() {
        let mut command_line = CommandLine::from_argv([]);
        command_line.append_switch(DISTILLER_HEURISTICS, distiller_heuristics::NONE);
        // The trial exists, with group "AdaBoost_Control", but nothing has
        // looked it up yet.
        let mut trials = FakeFieldTrials::with_group("ReaderModeUI", "AdaBoost_Control");
        assert!(trials.active.is_empty());

        assert_eq!(
            get_distiller_heuristics_type(&command_line, &mut trials),
            DistillerHeuristicsType::None
        );
        assert_eq!(trials.active, ["ReaderModeUI"]);
    }

    #[test]
    fn field_trial_group_prefix_case_insensitive() {
        assert_eq!(
            get_type_with_state(None, Some("AdaBoost_Control")),
            DistillerHeuristicsType::AdaBoostModel
        );
        assert_eq!(
            get_type_with_state(None, Some("ALLARTICLES_x")),
            DistillerHeuristicsType::AllArticles
        );
        assert_eq!(
            get_type_with_state(None, Some("OGArticleFoo")),
            DistillerHeuristicsType::OgArticle
        );
        assert_eq!(
            get_type_with_state(None, Some("ogarticle")),
            DistillerHeuristicsType::OgArticle
        );
        assert_eq!(
            get_type_with_state(None, Some("Disabled")),
            DistillerHeuristicsType::None
        );
        assert_eq!(
            get_type_with_state(None, Some("disabled_2")),
            DistillerHeuristicsType::None
        );
    }

    #[test]
    fn field_trial_matches_prefix_only() {
        assert_eq!(
            get_type_with_state(None, Some("Control_Disabled")),
            DistillerHeuristicsType::AdaBoostModel
        );
        assert_eq!(
            get_type_with_state(None, Some("xDisabled")),
            DistillerHeuristicsType::AdaBoostModel
        );
        assert_eq!(
            get_type_with_state(None, Some("Control_AllArticles")),
            DistillerHeuristicsType::AdaBoostModel
        );
        assert_eq!(
            get_type_with_state(None, Some("Control_OGArticle")),
            DistillerHeuristicsType::AdaBoostModel
        );
    }

    #[test]
    fn defaults_to_ada_boost_when_unset_or_unknown() {
        assert_eq!(
            get_type_with_state(None, None),
            DistillerHeuristicsType::AdaBoostModel
        );
        assert_eq!(
            get_type_with_state(None, Some("UnknownGroup")),
            DistillerHeuristicsType::AdaBoostModel
        );
    }

    #[test]
    fn empty_switch_falls_through_to_field_trial() {
        assert_eq!(
            get_type_with_state(Some(""), Some("Disabled")),
            DistillerHeuristicsType::None
        );
        assert_eq!(
            get_type_with_state(Some(""), Some("AllArticles_Enabled")),
            DistillerHeuristicsType::AllArticles
        );
    }

    #[test]
    #[should_panic(expected = "Invalid value")]
    fn invalid_switch_value_hits_not_reached() {
        get_type_with_state(Some("invalid_heuristic"), None);
    }
}
