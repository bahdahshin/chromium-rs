// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/compose/core/browser/config.{h,cc}`.
//!
//! The configuration is read from the feature parameters (field trial
//! parameters) of a [`FeatureList`], which is passed in, instead of the global
//! feature list of C++. The singleton of `GetComposeConfig()` is a thread-local
//! that starts from an empty feature list, and is set again by
//! [`reset_config_for_testing`].

use std::cell::RefCell;
use std::collections::BTreeSet;

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::time::TimeDelta;
use components_segmentation_platform_s2::public::features::SEGMENTATION_PLATFORM_COMPOSE_PROMOTION;

use crate::compose_features::{
    COMPOSE_AUTO_SUBMIT, COMPOSE_INNER_TEXT, COMPOSE_INPUT_PARAMS, COMPOSE_REQUEST_LATENCY_TIMEOUT,
    COMPOSE_UI_PARAMS, ENABLE_COMPOSE_PROACTIVE_NUDGE, ENABLE_COMPOSE_SAVED_STATE_NUDGE,
};

/// `compose::DialogFallbackPositioningStrategy`. The C++ enum has the `int`
/// underlying type, and a parameter can hold any `int`, so the value is kept as
/// an `int`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogFallbackPositioningStrategy(pub i32);

impl DialogFallbackPositioningStrategy {
    /// `kShiftUpUntilMaxSizeIsOnscreen`: the top border never moves to keep the
    /// bottom border onscreen.
    pub const SHIFT_UP_UNTIL_MAX_SIZE_IS_ONSCREEN: Self = Self(0);
    /// `kCenterOnAnchorRect`: the dialog is centred over its form element.
    pub const CENTER_ON_ANCHOR_RECT: Self = Self(1);
    /// `kShiftUpUntilOnscreen`: the dialog is moved only as far as it needs.
    pub const SHIFT_UP_UNTIL_ONSCREEN: Self = Self(2);
}

/// `compose::Config`.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// The minimum number of words needed for a valid user input.
    pub input_min_words: u32,
    /// The maximum number of words allowed for a valid user input.
    pub input_max_words: u32,
    /// The maximum number of characters allowed for a valid user input.
    pub input_max_chars: u32,
    /// The maximum number of bytes allowed in the inner text.
    pub inner_text_max_bytes: u32,
    /// The maximum number of characters allowed in the trimmed inner text.
    pub trimmed_inner_text_max_chars: u32,
    /// The length of the header of the trimmed inner text.
    pub trimmed_inner_text_header_length: u32,
    /// The maximum number of AX nodes to gather for page context.
    pub max_ax_node_count_for_page_context: u32,
    /// Whether to send a compose when the dialog is first opened,
    /// if there is an acceptable input text selected.
    pub auto_submit_with_selection: bool,
    /// Whether to enable the nudge on focus when there is saved state.
    pub saved_state_nudge_enabled: bool,
    /// Whether to enable the proactive nudge with no saved state.
    pub proactive_nudge_enabled: bool,
    /// Use the compact UI for proactive nudge.
    pub proactive_nudge_compact_ui: bool,
    /// The probability of showing the proactive nudge at random.
    pub proactive_nudge_show_probability: f64,
    /// The probability of showing the proactive nudge regardless of the
    /// segmentation platform's response.
    pub proactive_nudge_force_show_probability: f64,
    /// Whether to collect training data for the segmentation platform any time
    /// the nudge is shown.
    pub proactive_nudge_always_collect_training_data: bool,
    /// Ignores OptGuide decision to disable the nudge.
    pub proactive_nudge_bypass_optimization_guide: bool,
    /// Uses segmentation platform to predict nudge utility.
    pub proactive_nudge_segmentation: bool,
    /// How long to wait to show the proactive nudge after focus. A non-positive
    /// value disables the focus nudge.
    pub proactive_nudge_focus_delay: TimeDelta,
    /// How long to wait to show the proactive nudge after valid text input. A
    /// non-positive value disables the after input nudge.
    pub proactive_nudge_text_settled_delay: TimeDelta,
    /// How many text change events to wait for before showing the after text
    /// input nudge.
    pub proactive_nudge_text_change_count: i32,
    /// List of countries where the proactive nudge is enabled.
    pub proactive_nudge_countries: BTreeSet<String>,
    /// If true, nudge at most once per field per navigation. If false, at most
    /// once per field per focus.
    pub proactive_nudge_field_per_navigation: bool,
    /// How many text change events to wait for before dismissing the nudge.
    pub nudge_field_change_event_max: u32,
    /// The duration that the saved state notification is shown before
    /// auto-dismissal.
    pub saved_state_timeout: TimeDelta,
    /// The delay to wait to show the saved state notification after the compose
    /// dialog loses focus.
    pub focus_lost_delay: TimeDelta,
    /// Whether the dialog should prioritize staying within bounds of the browser
    /// window above visibility of the anchor rect.
    pub stay_in_window_bounds: bool,
    /// The dialog positioning strategy to use if there isn't enough space above
    /// or below the anchor element.
    pub positioning_strategy: DialogFallbackPositioningStrategy,
    /// The threshold for Compose request latency before showing a client-side
    /// error message.
    pub request_latency_timeout: TimeDelta,
    /// List of countries where Compose should be enabled.
    pub enabled_countries: BTreeSet<String>,
    /// The threshold for the lifetime of a Compose session.
    pub session_max_allowed_lifetime: TimeDelta,
}

/// `DEFAULT_COMPOSE_ENABLED_COUNTRIES`.
const DEFAULT_COMPOSE_ENABLED_COUNTRIES: [&str; 15] = [
    "bd", "ca", "gh", "in", "ke", "my", "ng", "ph", "pk", "sg", "tz", "ug", "us", "zm", "zw",
];

/// `DEFAULT_PROACTIVE_NUDGE_ENABLED_COUNTRIES`.
const DEFAULT_PROACTIVE_NUDGE_ENABLED_COUNTRIES: [&str; 1] = ["us"];

/// The separators of `GetFieldTrialParamAsSplitString`.
const COUNTRY_SEPARATORS: &[char] = &[',', ' ', '\t', '\n', '\'', '"'];

fn default_countries(codes: &[&str]) -> BTreeSet<String> {
    codes.iter().map(|code| (*code).to_string()).collect()
}

/// `GetFieldTrialParamByFeatureAsUnsignedInt`: a negative value gives 0.
fn unsigned_param(
    features: &FeatureList,
    feature: &'static Feature,
    name: &'static str,
    default: u32,
) -> u32 {
    let value = FeatureParam {
        feature,
        name,
        default: default as i32,
    }
    .get(features);
    if value < 0 {
        return 0;
    }
    value as u32
}

/// `GetFieldTrialParamByFeatureAsInt`.
fn int_param(
    features: &FeatureList,
    feature: &'static Feature,
    name: &'static str,
    default: i32,
) -> i32 {
    FeatureParam {
        feature,
        name,
        default,
    }
    .get(features)
}

/// `GetFieldTrialParamByFeatureAsBool`.
fn bool_param(
    features: &FeatureList,
    feature: &'static Feature,
    name: &'static str,
    default: bool,
) -> bool {
    FeatureParam {
        feature,
        name,
        default,
    }
    .get(features)
}

/// `GetFieldTrialParamByFeatureAsDouble`.
fn double_param(
    features: &FeatureList,
    feature: &'static Feature,
    name: &'static str,
    default: f64,
) -> f64 {
    FeatureParam {
        feature,
        name,
        default,
    }
    .get(features)
}

/// `GetFieldTrialParamAsSplitString`: the list of the parameter, split at commas,
/// spaces, tabs, new lines, and single and double quotes. Each item is trimmed
/// of whitespace, and empty items are dropped.
fn split_param_string(
    features: &FeatureList,
    feature: &'static Feature,
    name: &'static str,
) -> Vec<String> {
    let string_list = features.param(feature, name).unwrap_or("");
    string_list
        .split(COUNTRY_SEPARATORS)
        .map(trim_ascii_whitespace)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

impl Config {
    /// `Config::Config()`: the defaults, with the values of the feature
    /// parameters in `features`.
    pub fn from_features(features: &FeatureList) -> Self {
        let mut config = Self {
            input_min_words: 3,
            input_max_words: 500,
            input_max_chars: 2500,
            inner_text_max_bytes: 1024 * 1024,
            trimmed_inner_text_max_chars: 12000,
            trimmed_inner_text_header_length: 4000,
            max_ax_node_count_for_page_context: 5000,
            auto_submit_with_selection: false,
            saved_state_nudge_enabled: true,
            proactive_nudge_enabled: true,
            proactive_nudge_compact_ui: true,
            proactive_nudge_show_probability: 0.02,
            proactive_nudge_force_show_probability: 0.004,
            proactive_nudge_always_collect_training_data: false,
            proactive_nudge_bypass_optimization_guide: false,
            proactive_nudge_segmentation: true,
            proactive_nudge_focus_delay: TimeDelta::from_secs(0),
            proactive_nudge_text_settled_delay: TimeDelta::from_secs(1),
            proactive_nudge_text_change_count: 10,
            proactive_nudge_countries: BTreeSet::new(),
            proactive_nudge_field_per_navigation: true,
            nudge_field_change_event_max: 3,
            saved_state_timeout: TimeDelta::from_millis(2000),
            focus_lost_delay: TimeDelta::from_millis(100),
            stay_in_window_bounds: true,
            positioning_strategy:
                DialogFallbackPositioningStrategy::SHIFT_UP_UNTIL_MAX_SIZE_IS_ONSCREEN,
            request_latency_timeout: TimeDelta::from_secs(20),
            enabled_countries: BTreeSet::new(),
            session_max_allowed_lifetime: TimeDelta::from_minutes(30),
        };

        config.input_min_words = unsigned_param(
            features,
            &COMPOSE_INPUT_PARAMS,
            "min_words",
            config.input_min_words,
        );
        config.input_max_words = unsigned_param(
            features,
            &COMPOSE_INPUT_PARAMS,
            "max_words",
            config.input_max_words,
        );
        config.input_max_chars = unsigned_param(
            features,
            &COMPOSE_INPUT_PARAMS,
            "max_chars",
            config.input_max_chars,
        );
        config.inner_text_max_bytes = unsigned_param(
            features,
            &COMPOSE_INNER_TEXT,
            "inner_text_max_bytes",
            config.inner_text_max_bytes,
        );
        config.trimmed_inner_text_max_chars = unsigned_param(
            features,
            &COMPOSE_INNER_TEXT,
            "trimmed_inner_text_max_chars",
            config.trimmed_inner_text_max_chars,
        );
        config.trimmed_inner_text_header_length = unsigned_param(
            features,
            &COMPOSE_INNER_TEXT,
            "trimmed_inner_text_header_length",
            config.trimmed_inner_text_header_length,
        );
        config.auto_submit_with_selection = features.is_enabled(&COMPOSE_AUTO_SUBMIT);
        config.saved_state_nudge_enabled = features.is_enabled(&ENABLE_COMPOSE_SAVED_STATE_NUDGE);
        config.proactive_nudge_enabled = features.is_enabled(&ENABLE_COMPOSE_PROACTIVE_NUDGE);
        config.proactive_nudge_compact_ui = bool_param(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "proactive_nudge_compact_ui",
            config.proactive_nudge_compact_ui,
        );
        config.proactive_nudge_show_probability = double_param(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "proactive_nudge_show_probability",
            config.proactive_nudge_show_probability,
        );
        config.proactive_nudge_force_show_probability = double_param(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "proactive_nudge_force_show_probability",
            config.proactive_nudge_force_show_probability,
        );
        config.proactive_nudge_always_collect_training_data = bool_param(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "proactive_nudge_always_collect_training_data",
            config.proactive_nudge_always_collect_training_data,
        );
        // Note: Pre M129 the feature param was |proactive_nudge_delay_milliseconds|
        // and was used for both the focus delay and after input delay.
        config.proactive_nudge_focus_delay = TimeDelta::from_millis(i64::from(int_param(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "proactive_nudge_focus_delay_milliseconds",
            config.proactive_nudge_focus_delay.in_millis() as i32,
        )));
        config.proactive_nudge_text_settled_delay = TimeDelta::from_millis(i64::from(int_param(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "proactive_nudge_text_settled_delay_milliseconds",
            config.proactive_nudge_text_settled_delay.in_millis() as i32,
        )));
        config.proactive_nudge_text_change_count = int_param(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "proactive_nudge_text_change_count",
            config.proactive_nudge_text_change_count,
        );
        config.nudge_field_change_event_max = unsigned_param(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "nudge_field_change_event_max",
            config.nudge_field_change_event_max,
        );
        config.proactive_nudge_segmentation =
            features.is_enabled(&SEGMENTATION_PLATFORM_COMPOSE_PROMOTION);
        config.proactive_nudge_field_per_navigation = bool_param(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "proactive_nudge_field_per_navigation",
            config.proactive_nudge_field_per_navigation,
        );
        config.stay_in_window_bounds = bool_param(
            features,
            &COMPOSE_UI_PARAMS,
            "stay_in_window_bounds",
            config.stay_in_window_bounds,
        );
        config.positioning_strategy = DialogFallbackPositioningStrategy(int_param(
            features,
            &COMPOSE_UI_PARAMS,
            "positioning_strategy",
            config.positioning_strategy.0,
        ));
        config.request_latency_timeout = TimeDelta::from_secs(i64::from(int_param(
            features,
            &COMPOSE_REQUEST_LATENCY_TIMEOUT,
            "request_latency_timeout_seconds",
            config.request_latency_timeout.in_secs() as i32,
        )));
        config.enabled_countries = default_countries(&DEFAULT_COMPOSE_ENABLED_COUNTRIES);

        // The "proactive_nudge_countries" field trial param must contain a list of
        // lowercase country codes. A resulting empty list is ignored in favor of the
        // default launched countries list. To enable all countries, set it to have a
        // single "*" element.
        let proactive_nudge_countries_from_finch = split_param_string(
            features,
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "proactive_nudge_countries",
        );
        config.proactive_nudge_countries = if proactive_nudge_countries_from_finch.is_empty() {
            default_countries(&DEFAULT_PROACTIVE_NUDGE_ENABLED_COUNTRIES)
        } else {
            proactive_nudge_countries_from_finch.into_iter().collect()
        };
        config
    }
}

impl Default for Config {
    /// `Config()` with no feature parameters set.
    fn default() -> Self {
        Self::from_features(&FeatureList::default())
    }
}

thread_local! {
    /// `s_config` of `GetMutableConfig()`.
    static COMPOSE_CONFIG: RefCell<Option<Config>> = const { RefCell::new(None) };
}

/// Runs `f` on the configuration of this thread, which is made with the
/// defaults on first use.
fn with_mutable_config<R>(f: impl FnOnce(&mut Config) -> R) -> R {
    COMPOSE_CONFIG.with(|cell| {
        let mut slot = cell.borrow_mut();
        let config = slot.get_or_insert_with(Config::default);
        f(config)
    })
}

/// `GetComposeConfig()`. Returns a copy of the configuration, since the C++
/// returns a reference to a singleton.
pub fn get_compose_config() -> Config {
    with_mutable_config(|config| config.clone())
}

/// `GetMutableConfigForTesting()`: runs `f` on the configuration of this thread.
pub fn get_mutable_config_for_testing<R>(f: impl FnOnce(&mut Config) -> R) -> R {
    with_mutable_config(f)
}

/// `ResetConfigForTesting()`: makes the configuration of this thread again, with
/// the parameters of `features`.
pub fn reset_config_for_testing(features: &FeatureList) {
    COMPOSE_CONFIG.with(|cell| {
        *cell.borrow_mut() = Some(Config::from_features(features));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A feature list with `feature` enabled, and the given parameters.
    fn with_params(feature: &Feature, params: &[(&str, &str)]) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(feature, true);
        for (name, value) in params {
            features.set_param(feature, name, value);
        }
        features
    }

    #[test]
    fn config_uses_default_enabled_countries() {
        reset_config_for_testing(&FeatureList::default());
        let config = get_compose_config();
        let expected: BTreeSet<String> = [
            "bd", "ca", "gh", "in", "ke", "my", "ng", "ph", "pk", "sg", "tz", "ug", "us", "zm",
            "zw",
        ]
        .iter()
        .map(|code| code.to_string())
        .collect();
        assert_eq!(config.enabled_countries, expected);
    }

    #[test]
    fn config_uses_default_proactive_nudge_countries() {
        reset_config_for_testing(&FeatureList::default());
        let config = get_compose_config();
        assert_eq!(
            config.proactive_nudge_countries,
            BTreeSet::from(["us".to_string()])
        );
    }

    #[test]
    fn config_uses_proactive_nudge_country_finch_values() {
        let features = with_params(
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            &[("proactive_nudge_countries", " a,b c\td'e\"f\ng ")],
        );
        reset_config_for_testing(&features);
        let config = get_compose_config();
        assert_eq!(
            config.proactive_nudge_countries,
            BTreeSet::from([
                "a".to_string(),
                "b".to_string(),
                "c".to_string(),
                "d".to_string(),
                "e".to_string(),
                "f".to_string(),
                "g".to_string(),
            ])
        );
    }

    #[test]
    fn config_fallback_to_default_proactive_nudge_countries_on_empty_list() {
        let features = with_params(
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            &[("proactive_nudge_countries", ", \t' \n ,\" ,\"\t\n")],
        );
        reset_config_for_testing(&features);
        let config = get_compose_config();
        assert_eq!(
            config.proactive_nudge_countries,
            BTreeSet::from(["us".to_string()])
        );
    }

    #[test]
    fn config_unsigned_int_negative_params() {
        let mut features = FeatureList::default();
        features.set_enabled(&COMPOSE_INPUT_PARAMS, true);
        features.set_param(&COMPOSE_INPUT_PARAMS, "min_words", "-200");
        features.set_param(&COMPOSE_INPUT_PARAMS, "max_words", "-1");
        features.set_param(&COMPOSE_INPUT_PARAMS, "max_chars", "-999999");
        features.set_enabled(&COMPOSE_INNER_TEXT, true);
        features.set_param(&COMPOSE_INNER_TEXT, "inner_text_max_bytes", "-200");
        features.set_param(&COMPOSE_INNER_TEXT, "trimmed_inner_text_max_chars", "-1");
        features.set_param(
            &COMPOSE_INNER_TEXT,
            "trimmed_inner_text_header_length",
            "-999999",
        );
        features.set_enabled(&ENABLE_COMPOSE_PROACTIVE_NUDGE, true);
        features.set_param(
            &ENABLE_COMPOSE_PROACTIVE_NUDGE,
            "nudge_field_change_event_max",
            "-200",
        );
        reset_config_for_testing(&features);
        let config = get_compose_config();
        assert_eq!(config.input_min_words, 0);
        assert_eq!(config.input_max_words, 0);
        assert_eq!(config.input_max_chars, 0);
        assert_eq!(config.inner_text_max_bytes, 0);
        assert_eq!(config.trimmed_inner_text_max_chars, 0);
        assert_eq!(config.trimmed_inner_text_header_length, 0);
        assert_eq!(config.nudge_field_change_event_max, 0);
    }

    #[test]
    fn config_unsigned_int_positive_and_default_params() {
        reset_config_for_testing(&FeatureList::default());
        let default_config = get_compose_config();
        let default_min_words = default_config.input_min_words;
        let default_inner_text_max_bytes = default_config.inner_text_max_bytes;
        let default_nudge_field_change_event_max = default_config.nudge_field_change_event_max;

        // Do not overwrite input_min_words, inner_test_max_bytes, or
        // nudge_field_change_event_max.
        let mut features = FeatureList::default();
        features.set_enabled(&COMPOSE_INPUT_PARAMS, true);
        features.set_param(&COMPOSE_INPUT_PARAMS, "max_words", "123");
        features.set_param(&COMPOSE_INPUT_PARAMS, "max_chars", "321");
        features.set_enabled(&COMPOSE_INNER_TEXT, true);
        features.set_param(&COMPOSE_INNER_TEXT, "trimmed_inner_text_max_chars", "789");
        features.set_param(
            &COMPOSE_INNER_TEXT,
            "trimmed_inner_text_header_length",
            "987",
        );
        reset_config_for_testing(&features);
        let config = get_compose_config();
        assert_eq!(config.input_min_words, default_min_words);
        assert_eq!(config.input_max_words, 123);
        assert_eq!(config.input_max_chars, 321);
        assert_eq!(config.inner_text_max_bytes, default_inner_text_max_bytes);
        assert_eq!(config.trimmed_inner_text_max_chars, 789);
        assert_eq!(config.trimmed_inner_text_header_length, 987);
        assert_eq!(
            config.nudge_field_change_event_max,
            default_nudge_field_change_event_max
        );
    }
}
