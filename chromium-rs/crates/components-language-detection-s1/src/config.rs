// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history_clusters/core/config.{h,cc}`.
//!
//! The C++ keeps one `Config` in a static that is built on the first call of
//! `GetConfig()` from the global feature list and command line, and that
//! `SetConfigForTesting()` replaces. Here the slot is per thread, as the rules
//! of this crate require for global state: each thread builds its own `Config`
//! from the [`FeatureList`] and [`CommandLine`] that it is given.

use std::cell::RefCell;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList, ParamValue};
use chromium_base::time::TimeDelta;

use crate::history_clusters_features::{
    JOURNEYS_IMAGES, NON_USER_VISIBLE_DEBUG, OMNIBOX_HISTORY_CLUSTER_PROVIDER, USER_VISIBLE_DEBUG,
};

/// `history_clusters::switches`.
pub mod switches {
    /// `kShouldShowAllClustersOnProminentUiSurfaces`: the command line switch.
    pub const SHOULD_SHOW_ALL_CLUSTERS_ON_PROMINENT_UI_SURFACES: &str =
        "history-clusters-should-show-all-clusters-on-prominent-ui-surfaces";
}

/// `base::GetFieldTrialParamByFeatureAsBool` and `...AsInt`: the parameter
/// `name` of `feature`, or `default` when the feature is off, the parameter is
/// not set, or its value does not parse.
fn field_trial_param<T: ParamValue>(
    features: &FeatureList,
    feature: &Feature,
    name: &str,
    default: T,
) -> T {
    features
        .param(feature, name)
        .and_then(T::parse_param)
        .unwrap_or(default)
}

/// `history_clusters::Config`: the default configuration, with the values of
/// the Journeys features and the command line applied by [`Config::new`].
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    // Journeys params.
    /// True if Journeys is enabled. Journeys is only enabled on desktop
    /// platforms. This port builds for Linux, where it is on.
    pub is_journeys_enabled_no_locale_check: bool,
    /// The max number of visits to use for each clustering iteration. This
    /// limits the number of visits sent to the clustering backend per batch.
    pub max_visits_to_cluster: i32,
    /// A soft cap on the number of keyword phrases to cache.
    pub max_keyword_phrases: usize,
    /// If enabled, this is the min score that a visit needs to have to always
    /// be shown above the fold regardless of the number of visits already
    /// shown.
    pub min_score_to_always_show_above_the_fold: f64,
    /// If enabled, this is the number of non-zero scored visits to always show
    /// above the fold regardless of score. Note, this value includes the "top
    /// visit".
    pub num_visits_to_always_show_above_the_fold: usize,
    /// If enabled, when there is a Journeys search query, the backend re-scores
    /// visits within a cluster to account for whether or not that visit
    /// matches.
    pub rescore_visits_within_clusters_for_query: bool,
    /// If enabled, sorts clusters WITHIN a single batch from most search
    /// matches to least search matches.
    pub sort_clusters_within_batch_for_query: bool,

    // The `kJourneysImages` feature and child params.
    /// Whether to attempt to provide images for eligible Journeys.
    pub images: bool,
    /// Whether the image covers the whole icon container.
    pub images_cover: bool,

    /// Determines the minimum period to update clusters in minutes.
    pub persist_clusters_in_history_db_period_minutes: i32,
    /// Hard cap on max clusters to fetch after exhausting unclustered visits and
    /// fetching persisted clusters for the get most recent flow.
    pub max_persisted_clusters_to_fetch: usize,
    /// Like `max_persisted_clusters_to_fetch`, but an additional soft cap on max
    /// visits in case there are a few very large clusters in the same batch.
    pub max_persisted_cluster_visits_to_fetch_soft_cap: usize,

    // The `kOmniboxHistoryClusterProvider` feature and child params.
    /// Enables `HistoryClusterProvider` to surface Journeys as a suggestion row.
    pub omnibox_history_cluster_provider: bool,
    /// If `omnibox_history_cluster_provider` is enabled, hides its suggestions
    /// but counterfactual logs when it has suggestions.
    pub omnibox_history_cluster_provider_counterfactual: bool,
    /// The score the `HistoryClusterProvider` will assign to journey
    /// suggestions. 900 seems to work well in local tests.
    pub omnibox_history_cluster_provider_score: i32,
    /// If enabled, will inherit the score from the matched search suggestion
    /// minus 1.
    pub omnibox_history_cluster_provider_inherit_search_match_score: bool,
    /// If `omnibox_history_cluster_provider_on_navigation_intents` is false,
    /// this threshold helps determine when the user is intending to perform a
    /// navigation.
    pub omnibox_history_cluster_provider_navigation_intent_score_threshold: i32,
    /// If enabled, allows the suggestion row to appear when it's likely the user
    /// is intending to perform a navigation.
    pub omnibox_history_cluster_provider_on_navigation_intents: bool,

    // On-device clustering params.
    /// Returns the maximum duration between navigations that a visit can be
    /// considered for the same cluster.
    pub cluster_navigation_time_cutoff: TimeDelta,
    /// Returns the threshold for which we should mark a cluster as being able
    /// to show on prominent UI surfaces.
    pub content_visibility_threshold: f32,
    /// Returns the threshold used to determine if a cluster, and its visits,
    /// has too high site engagement to be likely useful.
    pub noisy_cluster_visits_engagement_threshold: f32,
    /// Returns the number of visits considered interesting, or not noisy,
    /// required to prevent the cluster from being filtered out.
    pub number_interesting_visits_filter_threshold: usize,

    // Visit ranking weights.
    /// Returns the weight to use for the visit duration when ranking visits
    /// within a cluster. Will always be greater than or equal to 0.
    pub visit_duration_ranking_weight: f32,
    /// Returns the weight to use for the foreground duration when ranking
    /// visits within a cluster.
    pub foreground_duration_ranking_weight: f32,
    /// Returns the weight to use for bookmarked visits when ranking visits
    /// within a cluster.
    pub bookmark_ranking_weight: f32,
    /// Returns the weight to use for visits that are search results pages when
    /// ranking visits within a cluster.
    pub search_results_page_ranking_weight: f32,
    /// Returns the weight to use for visits with URL-keyed images when ranking
    /// visits within a cluster.
    pub has_url_keyed_image_ranking_weight: f32,

    // Navigation context clustering params.
    /// The duration between context clustering clean up passes.
    pub context_clustering_clean_up_duration: TimeDelta,
    /// The duration since the most recent visit for which a context cluster is
    /// considered to be fully frozen and triggerability can be finalized.
    pub cluster_triggerability_cutoff_duration: TimeDelta,

    // WebUI features and params.
    /// Enables debug info in non-user-visible surfaces, like Chrome Inspector.
    /// Does nothing if Journeys is disabled.
    pub non_user_visible_debug: bool,
    /// Enables debug info in user-visible surfaces, like the actual WebUI page.
    /// Does nothing if Journeys is disabled.
    pub user_visible_debug: bool,
    /// Whether to show all clusters on prominent UI surfaces unconditionally.
    /// This should only be set to true via command line.
    pub should_show_all_clusters_unconditionally_on_prominent_ui_surfaces: bool,
}

impl Default for Config {
    /// The default member values of the C++ `Config`, before any feature or
    /// switch is read.
    fn default() -> Self {
        Self {
            is_journeys_enabled_no_locale_check: true,
            max_visits_to_cluster: 1000,
            max_keyword_phrases: 5000,
            min_score_to_always_show_above_the_fold: 0.5,
            num_visits_to_always_show_above_the_fold: 4,
            rescore_visits_within_clusters_for_query: true,
            sort_clusters_within_batch_for_query: false,
            images: true,
            images_cover: true,
            persist_clusters_in_history_db_period_minutes: 1,
            max_persisted_clusters_to_fetch: 100,
            max_persisted_cluster_visits_to_fetch_soft_cap: 1000,
            omnibox_history_cluster_provider: false,
            omnibox_history_cluster_provider_counterfactual: false,
            omnibox_history_cluster_provider_score: 900,
            omnibox_history_cluster_provider_inherit_search_match_score: false,
            omnibox_history_cluster_provider_navigation_intent_score_threshold: 1300,
            omnibox_history_cluster_provider_on_navigation_intents: false,
            cluster_navigation_time_cutoff: TimeDelta::from_minutes(60),
            content_visibility_threshold: 0.5,
            noisy_cluster_visits_engagement_threshold: 15.0,
            number_interesting_visits_filter_threshold: 1,
            visit_duration_ranking_weight: 1.0,
            foreground_duration_ranking_weight: 1.5,
            bookmark_ranking_weight: 1.0,
            search_results_page_ranking_weight: 2.0,
            has_url_keyed_image_ranking_weight: 1.5,
            context_clustering_clean_up_duration: TimeDelta::from_minutes(10),
            cluster_triggerability_cutoff_duration: TimeDelta::from_minutes(120),
            non_user_visible_debug: false,
            user_visible_debug: false,
            should_show_all_clusters_unconditionally_on_prominent_ui_surfaces: false,
        }
    }
}

impl Config {
    /// `Config::Config()`: the default values, with the Finch parameters of the
    /// features and the switch of `command_line` applied.
    pub fn new(features: &FeatureList, command_line: &CommandLine) -> Self {
        let mut config = Self::default();

        // Override any parameters that may be provided by Finch.

        // The `kJourneysImages` feature.
        {
            config.images = features.is_enabled(&JOURNEYS_IMAGES);
            config.images_cover = field_trial_param(
                features,
                &JOURNEYS_IMAGES,
                "JourneysImagesCover",
                config.images_cover,
            );
        }

        // The `kOmniboxHistoryClusterProvider` feature and child params.
        {
            let feature = &OMNIBOX_HISTORY_CLUSTER_PROVIDER;
            config.omnibox_history_cluster_provider = features.is_enabled(feature);
            config.omnibox_history_cluster_provider_counterfactual = field_trial_param(
                features,
                feature,
                "omnibox_history_cluster_provider_counterfactual",
                config.omnibox_history_cluster_provider_counterfactual,
            );
            config.omnibox_history_cluster_provider_score = field_trial_param(
                features,
                feature,
                "omnibox_history_cluster_provider_score",
                config.omnibox_history_cluster_provider_score,
            );
            config.omnibox_history_cluster_provider_inherit_search_match_score = field_trial_param(
                features,
                feature,
                "omnibox_history_cluster_provider_inherit_search_match_score",
                config.omnibox_history_cluster_provider_inherit_search_match_score,
            );
            config.omnibox_history_cluster_provider_navigation_intent_score_threshold =
                field_trial_param(
                    features,
                    feature,
                    "omnibox_history_cluster_provider_navigation_intent_score_threshold",
                    config.omnibox_history_cluster_provider_navigation_intent_score_threshold,
                );
            config.omnibox_history_cluster_provider_on_navigation_intents = field_trial_param(
                features,
                feature,
                "omnibox_history_cluster_provider_on_navigation_intents",
                config.omnibox_history_cluster_provider_on_navigation_intents,
            );
        }

        // Lonely features without child params.
        {
            config.non_user_visible_debug = features.is_enabled(&NON_USER_VISIBLE_DEBUG);
            config.user_visible_debug = features.is_enabled(&USER_VISIBLE_DEBUG);
            config.should_show_all_clusters_unconditionally_on_prominent_ui_surfaces = command_line
                .has_switch(switches::SHOULD_SHOW_ALL_CLUSTERS_ON_PROMINENT_UI_SURFACES);
        }

        config
    }
}

thread_local! {
    /// `GetConfigInternal()`: the configuration of this thread, built on first
    /// use.
    static CONFIG: RefCell<Option<Config>> = const { RefCell::new(None) };
}

/// `history_clusters::GetConfig()`: a copy of the current configuration of this
/// thread. The first call builds it from `features` and `command_line`, as the
/// C++ builds it from the global state. Later calls return the same values,
/// whatever is passed to them.
pub fn get_config(features: &FeatureList, command_line: &CommandLine) -> Config {
    CONFIG.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(|| Config::new(features, command_line))
            .clone()
    })
}

/// `history_clusters::SetConfigForTesting()`: replaces the configuration that
/// [`get_config`] returns on this thread.
pub fn set_config_for_testing(config: Config) {
    CONFIG.with(|slot| *slot.borrow_mut() = Some(config));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_line(switches: &[&str]) -> CommandLine {
        let mut argv = vec!["chrome"];
        argv.extend_from_slice(switches);
        CommandLine::from_argv(argv)
    }

    #[test]
    fn defaults_without_features_or_switches() {
        let config = Config::new(&FeatureList::default(), &command_line(&[]));
        assert_eq!(Config::default(), config);
        assert!(config.is_journeys_enabled_no_locale_check);
        assert_eq!(1000, config.max_visits_to_cluster);
        assert_eq!(5000, config.max_keyword_phrases);
        assert_eq!(0.5, config.min_score_to_always_show_above_the_fold);
        assert_eq!(4, config.num_visits_to_always_show_above_the_fold);
        assert!(config.rescore_visits_within_clusters_for_query);
        assert!(!config.sort_clusters_within_batch_for_query);
        assert!(config.images);
        assert!(config.images_cover);
        assert_eq!(1, config.persist_clusters_in_history_db_period_minutes);
        assert_eq!(100, config.max_persisted_clusters_to_fetch);
        assert_eq!(1000, config.max_persisted_cluster_visits_to_fetch_soft_cap);
        assert!(!config.omnibox_history_cluster_provider);
        assert!(!config.omnibox_history_cluster_provider_counterfactual);
        assert_eq!(900, config.omnibox_history_cluster_provider_score);
        assert!(!config.omnibox_history_cluster_provider_inherit_search_match_score);
        assert_eq!(
            1300,
            config.omnibox_history_cluster_provider_navigation_intent_score_threshold
        );
        assert!(!config.omnibox_history_cluster_provider_on_navigation_intents);
        assert_eq!(
            TimeDelta::from_minutes(60),
            config.cluster_navigation_time_cutoff
        );
        assert_eq!(0.5, config.content_visibility_threshold);
        assert_eq!(15.0, config.noisy_cluster_visits_engagement_threshold);
        assert_eq!(1, config.number_interesting_visits_filter_threshold);
        assert_eq!(1.0, config.visit_duration_ranking_weight);
        assert_eq!(1.5, config.foreground_duration_ranking_weight);
        assert_eq!(1.0, config.bookmark_ranking_weight);
        assert_eq!(2.0, config.search_results_page_ranking_weight);
        assert_eq!(1.5, config.has_url_keyed_image_ranking_weight);
        assert_eq!(
            TimeDelta::from_minutes(10),
            config.context_clustering_clean_up_duration
        );
        assert_eq!(
            TimeDelta::from_minutes(120),
            config.cluster_triggerability_cutoff_duration
        );
        assert!(!config.non_user_visible_debug);
        assert!(!config.user_visible_debug);
        assert!(!config.should_show_all_clusters_unconditionally_on_prominent_ui_surfaces);
    }

    #[test]
    fn switch_sets_show_all_clusters() {
        let config = Config::new(
            &FeatureList::default(),
            &command_line(&[
                "--history-clusters-should-show-all-clusters-on-prominent-ui-surfaces",
            ]),
        );
        assert!(config.should_show_all_clusters_unconditionally_on_prominent_ui_surfaces);
    }

    #[test]
    fn journeys_images_features_and_params() {
        let mut features = FeatureList::default();
        let config = Config::new(&features, &command_line(&[]));
        assert!(config.images);
        assert!(config.images_cover);

        features.set_param(&JOURNEYS_IMAGES, "JourneysImagesCover", "false");
        let config = Config::new(&features, &command_line(&[]));
        assert!(config.images);
        assert!(!config.images_cover);

        // A value that is not a bool keeps the default.
        features.set_param(&JOURNEYS_IMAGES, "JourneysImagesCover", "maybe");
        assert!(Config::new(&features, &command_line(&[])).images_cover);

        features.set_enabled(&JOURNEYS_IMAGES, false);
        let config = Config::new(&features, &command_line(&[]));
        assert!(!config.images);
        // The parameter is not read while the feature is off.
        assert!(config.images_cover);
    }

    #[test]
    fn omnibox_provider_params_are_read_only_while_it_is_on() {
        let mut features = FeatureList::default();
        features.set_param(
            &OMNIBOX_HISTORY_CLUSTER_PROVIDER,
            "omnibox_history_cluster_provider_score",
            "1200",
        );
        features.set_param(
            &OMNIBOX_HISTORY_CLUSTER_PROVIDER,
            "omnibox_history_cluster_provider_navigation_intent_score_threshold",
            "not a number",
        );
        // The feature is off by default, so its parameters are not read.
        let config = Config::new(&features, &command_line(&[]));
        assert!(!config.omnibox_history_cluster_provider);
        assert_eq!(900, config.omnibox_history_cluster_provider_score);

        features.set_enabled(&OMNIBOX_HISTORY_CLUSTER_PROVIDER, true);
        features.set_param(
            &OMNIBOX_HISTORY_CLUSTER_PROVIDER,
            "omnibox_history_cluster_provider_counterfactual",
            "true",
        );
        features.set_param(
            &OMNIBOX_HISTORY_CLUSTER_PROVIDER,
            "omnibox_history_cluster_provider_inherit_search_match_score",
            "true",
        );
        features.set_param(
            &OMNIBOX_HISTORY_CLUSTER_PROVIDER,
            "omnibox_history_cluster_provider_on_navigation_intents",
            "true",
        );
        let config = Config::new(&features, &command_line(&[]));
        assert!(config.omnibox_history_cluster_provider);
        assert!(config.omnibox_history_cluster_provider_counterfactual);
        assert_eq!(1200, config.omnibox_history_cluster_provider_score);
        assert!(config.omnibox_history_cluster_provider_inherit_search_match_score);
        // Not a number: the default stays.
        assert_eq!(
            1300,
            config.omnibox_history_cluster_provider_navigation_intent_score_threshold
        );
        assert!(config.omnibox_history_cluster_provider_on_navigation_intents);
    }

    #[test]
    fn debug_features() {
        let mut features = FeatureList::default();
        features.set_enabled(&NON_USER_VISIBLE_DEBUG, true);
        features.set_enabled(&USER_VISIBLE_DEBUG, true);
        let config = Config::new(&features, &command_line(&[]));
        assert!(config.non_user_visible_debug);
        assert!(config.user_visible_debug);
    }

    #[test]
    fn get_config_is_built_once_per_thread() {
        let mut features = FeatureList::default();
        features.set_enabled(&USER_VISIBLE_DEBUG, true);
        let first = get_config(&features, &command_line(&[]));
        assert!(first.user_visible_debug);
        // Later calls do not read their arguments again.
        let second = get_config(&FeatureList::default(), &command_line(&[]));
        assert_eq!(first, second);
    }

    #[test]
    fn set_config_for_testing_replaces_the_config() {
        let replacement = Config {
            max_visits_to_cluster: 7,
            ..Config::default()
        };
        set_config_for_testing(replacement.clone());
        let config = get_config(&FeatureList::default(), &command_line(&[]));
        assert_eq!(7, config.max_visits_to_cluster);
        assert_eq!(replacement, config);
    }
}
