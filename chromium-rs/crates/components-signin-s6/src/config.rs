// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/config.{h,cc}`.
//!
//! The C++ keeps one process-wide `Config`, read from the field trial
//! parameters and the command line the first time it is asked for. This port
//! keeps one `Config` per thread, behind an `Rc`. The embedder passes the
//! feature parameters and the command line to [`initialize_feed_config`].

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{FeatureList, ParamValue};
use chromium_base::time::TimeDelta;
use chromium_proto::components::feed::core::proto::v2::wire::capability::Capability;

use crate::stream_type::StreamType;
use components_signin_s3::feed_feature_list::INTEREST_FEED_V2;

/// `feed::Config`.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Maximum number of requests per day for FeedQuery, NextPage, and
    /// ActionUpload.
    pub max_feed_query_requests_per_day: i32,
    pub max_next_page_requests_per_day: i32,
    pub max_action_upload_requests_per_day: i32,
    /// We'll always attempt to refresh content older than this.
    pub stale_content_threshold: TimeDelta,
    /// Content older than this threshold will not be shown to the user.
    pub content_expiration_threshold: TimeDelta,
    /// How long the window is for background refresh tasks. If the task cannot
    /// be scheduled in the window, the background refresh is aborted.
    pub background_refresh_window_length: TimeDelta,
    /// The time between background refresh attempts. Ignored if a server-defined
    /// fetch schedule has been assigned.
    pub default_background_refresh_interval: TimeDelta,
    /// Maximum number of times to attempt to upload a pending action before
    /// deleting it.
    pub max_action_upload_attempts: i32,
    /// Maximum age for a pending action. Actions older than this are deleted.
    pub max_action_age: TimeDelta,
    /// Maximum payload size for one action upload batch.
    pub max_action_upload_bytes: usize,
    /// If no surfaces are attached, the stream model is unloaded after this
    /// timeout.
    pub model_unload_timeout: TimeDelta,
    /// How far ahead in number of items from last visible item to final item
    /// before attempting to load more content.
    pub load_more_trigger_lookahead: i32,
    /// How far does the user have to scroll the feed before the feed begins to
    /// consider loading more data.
    pub load_more_trigger_scroll_distance_dp: i32,
    /// Whether to attempt uploading actions when Chrome is hidden.
    pub upload_actions_on_enter_background: bool,
    /// Whether to send (pseudonymous) logs for signed-out sessions.
    pub send_signed_out_session_logs: bool,
    /// The max age of a signed-out session token.
    pub session_id_max_age: TimeDelta,
    /// Maximum number of images prefetched per refresh.
    pub max_prefetch_image_requests_per_refresh: i32,
    /// Maximum size of most recent viewed content hash list.
    pub max_most_recent_viewed_content_hashes: i32,
    /// Maximum number of docviews to send in a request for signed-out view
    /// demotion.
    pub max_docviews_to_send: usize,
    /// Configuration for `PersistentKeyValueStore`. Maximum total database size
    /// before items are evicted.
    pub persistent_kv_store_maximum_size_before_eviction: i64,
    /// Eviction task is performed after this many bytes are written.
    pub persistent_kv_store_cleanup_interval_in_written_bytes: i32,
    /// Until we get the new list contents API working, keep using FeedQuery.
    /// Set using snippets-internals.
    pub use_feed_query_requests: bool,
    /// Set of optional capabilities included in requests. See
    /// `CreateFeedQueryRequest()` for required capabilities.
    pub experimental_capabilities: BTreeSet<Capability>,
}

impl Default for Config {
    /// `Config::Config()`: the defaults of the C++ member initializers.
    fn default() -> Self {
        Self {
            max_feed_query_requests_per_day: 20,
            max_next_page_requests_per_day: 20,
            max_action_upload_requests_per_day: 50,
            stale_content_threshold: TimeDelta::from_hours(24),
            content_expiration_threshold: TimeDelta::from_hours(48),
            background_refresh_window_length: TimeDelta::from_hours(24),
            default_background_refresh_interval: TimeDelta::from_hours(24),
            max_action_upload_attempts: 3,
            max_action_age: TimeDelta::from_hours(24),
            max_action_upload_bytes: 20000,
            model_unload_timeout: TimeDelta::from_secs(1),
            load_more_trigger_lookahead: 5,
            load_more_trigger_scroll_distance_dp: 100,
            upload_actions_on_enter_background: true,
            send_signed_out_session_logs: false,
            session_id_max_age: TimeDelta::from_days(30),
            max_prefetch_image_requests_per_refresh: 50,
            max_most_recent_viewed_content_hashes: 100,
            max_docviews_to_send: 500,
            persistent_kv_store_maximum_size_before_eviction: 1_000_000,
            persistent_kv_store_cleanup_interval_in_written_bytes: 1_000_000,
            use_feed_query_requests: false,
            experimental_capabilities: BTreeSet::from([
                Capability::MATERIAL_NEXT_BASELINE,
                Capability::CONTENT_LIFETIME,
            ]),
        }
    }
}

impl Config {
    /// `Config::GetStalenessThreshold`. The stream type does not change the
    /// threshold.
    pub fn get_staleness_threshold(&self, _stream_type: &StreamType) -> TimeDelta {
        self.stale_content_threshold
    }
}

/// `GetFieldTrialParamByFeatureAs*`: the parameter of the feed feature, or the
/// default when the feature is off, the parameter is missing or it does not
/// parse.
fn param<T: ParamValue>(features: &FeatureList, name: &str, default: T) -> T {
    features
        .param(&INTEREST_FEED_V2, name)
        .and_then(T::parse_param)
        .unwrap_or(default)
}

/// `CapabilityDisabled`: true when the parameter `enable_<CAPABILITY>` is false.
fn capability_disabled(features: &FeatureList, capability: Capability) -> bool {
    let name = format!("enable_{}", capability.name());
    !param(features, &name, true)
}

/// `OverrideWithFinch(Config&)`.
pub fn override_with_finch(config: &mut Config, features: &FeatureList) {
    config.max_feed_query_requests_per_day = param(
        features,
        "max_feed_query_requests_per_day",
        config.max_feed_query_requests_per_day,
    );
    config.max_next_page_requests_per_day = param(
        features,
        "max_next_page_requests_per_day",
        config.max_next_page_requests_per_day,
    );
    config.max_action_upload_requests_per_day = param(
        features,
        "max_action_upload_requests_per_day",
        config.max_action_upload_requests_per_day,
    );
    config.stale_content_threshold = seconds_param(
        features,
        "stale_content_threshold_seconds",
        config.stale_content_threshold,
    );
    config.content_expiration_threshold = seconds_param(
        features,
        "content_expiration_threshold_seconds",
        config.content_expiration_threshold,
    );
    config.background_refresh_window_length = seconds_param(
        features,
        "background_refresh_window_length_seconds",
        config.background_refresh_window_length,
    );
    config.default_background_refresh_interval = seconds_param(
        features,
        "default_background_refresh_interval_seconds",
        config.default_background_refresh_interval,
    );
    config.max_action_upload_attempts = param(
        features,
        "max_action_upload_attempts",
        config.max_action_upload_attempts,
    );
    config.max_action_age =
        seconds_param(features, "max_action_age_seconds", config.max_action_age);
    // The C++ reads this parameter as an `int` (`GetFieldTrialParamByFeatureAsInt`)
    // and assigns it to a `size_t`, so the value is parsed as `i32` and
    // converted the same way.
    let max_action_upload_bytes: i32 = param(
        features,
        "max_action_upload_bytes",
        config.max_action_upload_bytes as i32,
    );
    config.max_action_upload_bytes = max_action_upload_bytes as usize;
    config.model_unload_timeout = seconds_param(
        features,
        "model_unload_timeout_seconds",
        config.model_unload_timeout,
    );
    config.load_more_trigger_lookahead = param(
        features,
        "load_more_trigger_lookahead",
        config.load_more_trigger_lookahead,
    );
    config.upload_actions_on_enter_background = param(
        features,
        "upload_actions_on_enter_background",
        config.upload_actions_on_enter_background,
    );
    config.send_signed_out_session_logs = param(
        features,
        "send_signed_out_session_logs",
        config.send_signed_out_session_logs,
    );
    config.session_id_max_age = TimeDelta::from_days(param(
        features,
        "session_id_max_age_days",
        config.session_id_max_age.in_days() as i32,
    ) as i64);
    config.max_prefetch_image_requests_per_refresh = param(
        features,
        "max_prefetch_image_requests_per_refresh",
        config.max_prefetch_image_requests_per_refresh,
    );
    // Erase any capabilities with "enable_CAPABILITY = false" set.
    config
        .experimental_capabilities
        .retain(|capability| !capability_disabled(features, *capability));
}

/// `base::Seconds(GetFieldTrialParamByFeatureAsDouble(...))`.
fn seconds_param(features: &FeatureList, name: &str, default: TimeDelta) -> TimeDelta {
    let seconds: f64 = param(features, name, default.in_secs_f64());
    TimeDelta::from_secs_f64(seconds)
}

/// `OverrideWithSwitches(Config&)`.
pub fn override_with_switches(config: &mut Config, command_line: &CommandLine) {
    config.use_feed_query_requests = command_line.has_switch("use-legacy-feedquery");
}

thread_local! {
    static FEED_CONFIG: RefCell<Option<Rc<Config>>> = const { RefCell::new(None) };
}

/// Builds the config from the feature parameters and the command line, and
/// makes it the config of this thread, the first time it is called. Later
/// calls do nothing, as `GetFeedConfig()` reads the config only once.
pub fn initialize_feed_config(features: &FeatureList, command_line: &CommandLine) {
    FEED_CONFIG.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let mut config = Config::default();
            override_with_finch(&mut config, features);
            override_with_switches(&mut config, command_line);
            *slot = Some(Rc::new(config));
        }
    });
}

/// `GetFeedConfig()`. The config is read from an empty feature list and an
/// empty command line when [`initialize_feed_config`] has not been called.
pub fn get_feed_config() -> Rc<Config> {
    initialize_feed_config(
        &FeatureList::default(),
        &CommandLine::from_argv(std::iter::empty()),
    );
    FEED_CONFIG.with(|slot| {
        slot.borrow()
            .clone()
            .unwrap_or_else(|| Rc::new(Config::default()))
    })
}

/// Replaces the config of this thread. The C++ changes the one global object,
/// so any reference to it sees the change; here, the `Rc`s that were already
/// returned keep the old value.
fn replace_feed_config(config: Config) {
    FEED_CONFIG.with(|slot| *slot.borrow_mut() = Some(Rc::new(config)));
}

/// `SetUseFeedQueryRequests(bool)`.
pub fn set_use_feed_query_requests(use_legacy: bool) {
    let mut config = (*get_feed_config()).clone();
    config.use_feed_query_requests = use_legacy;
    replace_feed_config(config);
}

/// `SetFeedConfigForTesting(const Config&)`.
pub fn set_feed_config_for_testing(config: Config) {
    replace_feed_config(config);
}

/// `OverrideConfigWithFinchForTesting()`, with the feature parameters passed in.
pub fn override_config_with_finch_for_testing(features: &FeatureList) {
    let mut config = (*get_feed_config()).clone();
    override_with_finch(&mut config, features);
    replace_feed_config(config);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&INTEREST_FEED_V2, true);
        features
    }

    #[test]
    fn defaults_are_the_cpp_member_initializers() {
        let config = Config::default();
        assert_eq!(20, config.max_feed_query_requests_per_day);
        assert_eq!(20, config.max_next_page_requests_per_day);
        assert_eq!(50, config.max_action_upload_requests_per_day);
        assert_eq!(TimeDelta::from_hours(24), config.stale_content_threshold);
        assert_eq!(
            TimeDelta::from_hours(48),
            config.content_expiration_threshold
        );
        assert_eq!(3, config.max_action_upload_attempts);
        assert_eq!(20000, config.max_action_upload_bytes);
        assert_eq!(TimeDelta::from_secs(1), config.model_unload_timeout);
        assert_eq!(5, config.load_more_trigger_lookahead);
        assert_eq!(100, config.load_more_trigger_scroll_distance_dp);
        assert!(config.upload_actions_on_enter_background);
        assert!(!config.send_signed_out_session_logs);
        assert_eq!(TimeDelta::from_days(30), config.session_id_max_age);
        assert_eq!(50, config.max_prefetch_image_requests_per_refresh);
        assert_eq!(100, config.max_most_recent_viewed_content_hashes);
        assert_eq!(500, config.max_docviews_to_send);
        assert_eq!(
            1_000_000,
            config.persistent_kv_store_maximum_size_before_eviction
        );
        assert_eq!(
            1_000_000,
            config.persistent_kv_store_cleanup_interval_in_written_bytes
        );
        assert!(!config.use_feed_query_requests);
        assert_eq!(
            BTreeSet::from([
                Capability::MATERIAL_NEXT_BASELINE,
                Capability::CONTENT_LIFETIME,
            ]),
            config.experimental_capabilities
        );
    }

    #[test]
    fn finch_overrides_integers_seconds_and_days() {
        let mut features = enabled_features();
        features.set_param(&INTEREST_FEED_V2, "max_feed_query_requests_per_day", "7");
        features.set_param(&INTEREST_FEED_V2, "stale_content_threshold_seconds", "90.5");
        features.set_param(&INTEREST_FEED_V2, "session_id_max_age_days", "2");
        features.set_param(&INTEREST_FEED_V2, "max_action_upload_bytes", "512");

        let mut config = Config::default();
        override_with_finch(&mut config, &features);

        assert_eq!(7, config.max_feed_query_requests_per_day);
        assert_eq!(
            TimeDelta::from_secs_f64(90.5),
            config.stale_content_threshold
        );
        assert_eq!(TimeDelta::from_days(2), config.session_id_max_age);
        assert_eq!(512, config.max_action_upload_bytes);
        // Parameters that do not parse keep the default.
        assert_eq!(20, config.max_next_page_requests_per_day);
    }

    #[test]
    fn unparsable_values_keep_the_default() {
        let mut features = enabled_features();
        features.set_param(&INTEREST_FEED_V2, "max_feed_query_requests_per_day", "x");
        features.set_param(
            &INTEREST_FEED_V2,
            "upload_actions_on_enter_background",
            "yes",
        );
        features.set_param(&INTEREST_FEED_V2, "max_action_age_seconds", "");

        let mut config = Config::default();
        override_with_finch(&mut config, &features);

        assert_eq!(20, config.max_feed_query_requests_per_day);
        assert!(config.upload_actions_on_enter_background);
        assert_eq!(TimeDelta::from_hours(24), config.max_action_age);
    }

    #[test]
    fn parameters_are_ignored_when_the_feature_is_off() {
        // The feature is on by default, so it is switched off here.
        let mut features = FeatureList::default();
        features.set_enabled(&INTEREST_FEED_V2, false);
        features.set_param(&INTEREST_FEED_V2, "max_feed_query_requests_per_day", "7");

        let mut config = Config::default();
        override_with_finch(&mut config, &features);

        assert_eq!(Config::default(), config);
    }

    #[test]
    fn disabled_capability_is_erased() {
        let mut features = enabled_features();
        features.set_param(&INTEREST_FEED_V2, "enable_CONTENT_LIFETIME", "false");

        let mut config = Config::default();
        override_with_finch(&mut config, &features);

        assert_eq!(
            BTreeSet::from([Capability::MATERIAL_NEXT_BASELINE]),
            config.experimental_capabilities
        );
    }

    #[test]
    fn switch_enables_legacy_feed_query_requests() {
        let mut config = Config::default();
        override_with_switches(
            &mut config,
            &CommandLine::from_argv(["chrome", "--use-legacy-feedquery"]),
        );
        assert!(config.use_feed_query_requests);
    }

    #[test]
    fn set_use_feed_query_requests_changes_this_threads_config() {
        set_use_feed_query_requests(true);
        assert!(get_feed_config().use_feed_query_requests);
        set_use_feed_query_requests(false);
        assert!(!get_feed_config().use_feed_query_requests);
    }
}
