// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/cached_result_writer.{h,cc}`.
//!
//! The C++ class holds raw pointers to the prefs and to the clock. This port
//! borrows them, so a writer lives no longer than the `ClientResultPrefs` and the
//! clock it writes to. The wall-clock calls of the C++ (`base::Time::Now()`) read
//! the system clock; the expiration checks read the injected `Clock`, as in C++.

use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_proto::components::segmentation_platform::internal::proto::client_results::ClientResult;
use chromium_proto::components::segmentation_platform::public::proto::prediction_result::PredictionResult;
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s2::internal::platform_options::PlatformOptions;
use components_segmentation_platform_s3::internal::metadata::metadata_utils::create_client_result_from_pred_result;
use components_segmentation_platform_s4::segmentation_platform::internal::post_processor::PostProcessor;
use components_segmentation_platform_s5::segmentation_platform::internal::database::client_result_prefs::ClientResultPrefs;
use components_segmentation_platform_s6::segmentation_platform::internal::stats::{
    record_classification_result_updated, record_segment_selection_failure,
    SegmentationSelectionFailureReason,
};

/// The current wall-clock time, as `base::Time::Now()`.
fn wall_clock_now() -> Time {
    let since_unix_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_micros() as i64)
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(since_unix_epoch)
}

/// `Time::ToDeltaSinceWindowsEpoch().InMicroseconds()`.
fn to_windows_epoch_micros(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `Time::FromDeltaSinceWindowsEpoch(Microseconds(micros))`.
fn from_windows_epoch_micros(micros: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(micros))
}

/// `CachedResultWriter`: writes the results of the models to the prefs, so that
/// the clients can read them before the segmentation platform is initialized.
pub struct CachedResultWriter<'a, 'p> {
    /// `result_prefs_`: the prefs that hold the results of the clients.
    result_prefs: &'a mut ClientResultPrefs<'p>,
    /// `clock_`: the time provider of the expiration checks.
    clock: &'a dyn Clock,
}

impl<'a, 'p> CachedResultWriter<'a, 'p> {
    /// `CachedResultWriter(prefs, clock)`.
    pub fn new(result_prefs: &'a mut ClientResultPrefs<'p>, clock: &'a dyn Clock) -> Self {
        Self {
            result_prefs,
            clock,
        }
    }

    /// `UpdatePrefsIfExpired(config, client_result, platform_options)`: updates the
    /// prefs only if the previous result in the pref is expired or unavailable, or
    /// `force_refresh_results` is set. Returns `true` if the prefs were updated.
    pub fn update_prefs_if_expired(
        &mut self,
        config: &Config,
        client_result: ClientResult,
        platform_options: &PlatformOptions,
    ) -> bool {
        if !self.is_pref_update_required_for_client(config, &client_result, platform_options) {
            return false;
        }

        self.update_new_client_result_to_prefs(config, client_result);
        true
    }

    /// `MarkResultAsUsed(config)`: records the first use of the result in the
    /// prefs. Does not change the result. Only saves the first use, which is valid
    /// until the result is deleted and a new result is written.
    pub fn mark_result_as_used(&mut self, config: &Config) {
        let Some(old_result) = self
            .result_prefs
            .read_client_result_from_prefs(&config.segmentation_key)
            .cloned()
        else {
            return;
        };
        if old_result.first_used_timestamp.unwrap_or(0) > 0 {
            return;
        }

        let mut new_result = old_result;
        new_result.first_used_timestamp = Some(to_windows_epoch_micros(wall_clock_now()));
        self.result_prefs
            .save_client_result_to_prefs(&config.segmentation_key, Some(new_result));
    }

    /// `CacheModelExecution(config, result)`: writes the result of a model execution
    /// to the prefs, overwriting any stored result without checking its TTL. The
    /// result counts as used when it is written.
    pub fn cache_model_execution(&mut self, config: &Config, result: &PredictionResult) {
        let now = wall_clock_now();
        let mut update = create_client_result_from_pred_result(result.clone(), now);
        update.first_used_timestamp = Some(to_windows_epoch_micros(now));
        self.result_prefs
            .save_client_result_to_prefs(&config.segmentation_key, Some(update));
    }

    /// `IsPrefUpdateRequiredForClient(config, new_client_result, platform_options)`.
    /// The update is required when the previous result is missing, when the model
    /// is updated and the output config ignores the TTL of the previous model, when
    /// `force_refresh_results` is set, or when the previous result is expired.
    fn is_pref_update_required_for_client(
        &mut self,
        config: &Config,
        new_client_result: &ClientResult,
        platform_options: &PlatformOptions,
    ) -> bool {
        let Some(old_client_result) = self
            .result_prefs
            .read_client_result_from_prefs(&config.segmentation_key)
            .cloned()
        else {
            return true;
        };

        let old_pred_result = old_client_result.client_result();
        let new_pred_result = new_client_result.client_result();

        // When migrating from legacy, `model_version` would be missing. The model is
        // considered updated if the old model version is missing or if the new model
        // version is greater than the old one. The model version is assumed to
        // increase monotonically.
        let is_model_updated = match new_pred_result.model_version {
            None => false,
            Some(new_version) => match old_pred_result.model_version {
                None => true,
                Some(old_version) => old_version < new_version,
            },
        };
        if is_model_updated && new_pred_result.output_config().ignore_previous_model_ttl() {
            return true;
        }

        let ttl_to_use = PostProcessor::new().get_ttl_for_predicted_result(old_pred_result);
        let expiration_time =
            from_windows_epoch_micros(old_client_result.timestamp_us.unwrap_or(0)) + ttl_to_use;

        let force_refresh_results = platform_options.force_refresh_results;
        let has_expired_results = expiration_time <= self.clock.now();
        if !force_refresh_results && !has_expired_results {
            record_segment_selection_failure(
                config,
                SegmentationSelectionFailureReason::ProtoPrefsUpdateNotRequired,
            );
            return false;
        }

        true
    }

    /// `UpdateNewClientResultToPrefs(config, client_result)`: stores `client_result`
    /// as the new result of the client, and records the change of a classification.
    fn update_new_client_result_to_prefs(&mut self, config: &Config, client_result: ClientResult) {
        let prev_client_result = self
            .result_prefs
            .read_client_result_from_prefs(&config.segmentation_key)
            .cloned();
        let prev_prediction_result = prev_client_result
            .as_ref()
            .map(|result| result.client_result());

        if let Some(prev) = prev_prediction_result {
            if PostProcessor::is_classification_result(prev)
                && PostProcessor::is_classification_result(client_result.client_result())
            {
                record_classification_result_updated(
                    config,
                    Some(prev),
                    client_result.client_result(),
                );
            }
        }

        record_segment_selection_failure(
            config,
            SegmentationSelectionFailureReason::ProtoPrefsUpdated,
        );
        self.result_prefs
            .save_client_result_to_prefs(&config.segmentation_key, Some(client_result));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::make_profile_prefs;
    use chromium_base::time::TestClock;
    use chromium_base::value::Value;
    use chromium_proto::components::segmentation_platform::public::proto::output_config::{
        OutputConfig, TimeUnit,
    };
    use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
    use components_prefs_s1::pref_registry::{RegisteredPrefType, NO_REGISTRATION_FLAGS};
    use components_prefs_s2::pref_service::PrefService;
    use components_segmentation_platform_s1::internal::metadata::metadata_writer::{
        MetadataWriter, MetricNameHasher,
    };
    use components_segmentation_platform_s2::internal::constants::SEGMENTATION_CLIENT_RESULT_PREFS;
    use components_segmentation_platform_s3::internal::metadata::metadata_utils::create_prediction_result;
    use std::rc::Rc;

    const SHOW_SHARE: &str = "Show Share";
    const NOT_SHOW_SHARE: &str = "Not Show Share";
    const SHOW_SHARE_TTL: i64 = 3;
    const DEFAULT_TTL: i64 = 5;

    /// Hashes names for the tests. The value does not matter there.
    struct TestHasher;

    impl MetricNameHasher for TestHasher {
        fn hash_metric_name(&self, name: &str) -> u64 {
            name.len() as u64
        }
    }

    /// `test_utils::CreateTestConfig()`.
    fn create_test_config() -> Config {
        let mut config = Config {
            segmentation_key: "client_key".to_string(),
            segmentation_uma_name: "test_key".to_string(),
            segment_selection_ttl: TimeDelta::from_days(28),
            unknown_selection_ttl: TimeDelta::from_days(14),
            auto_execute_and_cache: true,
            ..Config::default()
        };
        config.add_segment_id(SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE);
        config
    }

    /// `GetTestOutputConfigForBinaryClassifier(ignore_previous_model_ttl)`.
    fn test_output_config(ignore_previous_model_ttl: bool) -> OutputConfig {
        let mut metadata = Default::default();
        {
            let mut writer = MetadataWriter::new(&mut metadata, &TestHasher);
            writer.add_output_config_for_binary_classifier(0.5, SHOW_SHARE, NOT_SHOW_SHARE);
            if ignore_previous_model_ttl {
                writer.set_ignore_previous_model_ttl_in_output_config();
            }
            writer.add_predicted_result_ttl_in_output_config(
                vec![(SHOW_SHARE.to_string(), SHOW_SHARE_TTL)],
                DEFAULT_TTL,
                TimeUnit::DAY,
            );
        }
        metadata.output_config.unwrap_or_default()
    }

    /// `CreateClientResult(model_scores, result_timestamp, model_version,
    /// ignore_previous_model_ttl)`.
    fn create_client_result(
        model_scores: &[f32],
        result_timestamp: Time,
        model_version: i64,
        ignore_previous_model_ttl: bool,
    ) -> ClientResult {
        let pred_result = create_prediction_result(
            model_scores,
            &test_output_config(ignore_previous_model_ttl),
            wall_clock_now(),
            model_version,
        );
        create_client_result_from_pred_result(pred_result, result_timestamp)
    }

    /// The fixture: prefs with the client result pref, and a test clock that is
    /// set to the current time.
    fn fixture() -> (Rc<PrefService>, TestClock) {
        let prefs = make_profile_prefs(|registry| {
            registry.register_preference(
                SEGMENTATION_CLIENT_RESULT_PREFS,
                Value::String(String::new()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        });
        let clock = TestClock::default();
        clock.set_now(wall_clock_now());
        (prefs, clock)
    }

    /// The result of the client in the prefs.
    fn read(prefs: &Rc<PrefService>, config: &Config) -> Option<ClientResult> {
        let mut result_prefs = ClientResultPrefs::new(prefs);
        result_prefs
            .read_client_result_from_prefs(&config.segmentation_key)
            .cloned()
    }

    /// Saves `result` as the result of the client in the prefs.
    fn save(prefs: &Rc<PrefService>, config: &Config, result: ClientResult) {
        let mut result_prefs = ClientResultPrefs::new(prefs);
        result_prefs.save_client_result_to_prefs(&config.segmentation_key, Some(result));
    }

    /// `UpdatePrefsIfExpired` with a writer that lives for the call.
    fn update_if_expired(
        prefs: &Rc<PrefService>,
        clock: &TestClock,
        config: &Config,
        client_result: ClientResult,
        force_refresh_results: bool,
    ) -> bool {
        let mut result_prefs = ClientResultPrefs::new(prefs);
        let mut writer = CachedResultWriter::new(&mut result_prefs, clock);
        writer.update_prefs_if_expired(
            config,
            client_result,
            &PlatformOptions {
                force_refresh_results,
                disable_model_execution_delay: false,
            },
        )
    }

    #[test]
    fn update_prefs_if_result_unavailable() {
        let (prefs, clock) = fixture();
        let config = create_test_config();

        // Prefs doesn't have result for this client config.
        assert!(read(&prefs, &config).is_none());

        let new_client_result = create_client_result(&[0.8], wall_clock_now(), 1, false);

        // Pref will be updated with new client result.
        assert!(update_if_expired(
            &prefs,
            &clock,
            &config,
            new_client_result.clone(),
            false
        ));
        update_if_expired(&prefs, &clock, &config, new_client_result.clone(), false);

        let result_from_pref = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(new_client_result, result_from_pref);
    }

    #[test]
    fn update_prefs_if_force_refresh_result() {
        let (prefs, clock) = fixture();
        let config = create_test_config();

        // Saving unexpired result for client in prefs.
        let unexpired_client_result = create_client_result(&[0.8], wall_clock_now(), 1, false);
        save(&prefs, &config, unexpired_client_result.clone());

        let new_client_result = create_client_result(&[0.4], wall_clock_now(), 1, false);

        // Pref result not updated as unexpired result.
        assert!(!update_if_expired(
            &prefs,
            &clock,
            &config,
            new_client_result.clone(),
            false
        ));
        update_if_expired(&prefs, &clock, &config, new_client_result.clone(), false);

        let client_result = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(unexpired_client_result, client_result);

        // Unexpired pref updates with new client result as force refresh result is
        // true.
        assert!(update_if_expired(
            &prefs,
            &clock,
            &config,
            new_client_result.clone(),
            true
        ));

        let client_result = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(new_client_result, client_result);
    }

    #[test]
    fn update_prefs_if_model_is_updated() {
        let (prefs, clock) = fixture();
        let config = create_test_config();

        // Saving unexpired result for client in prefs.
        let unexpired_client_result = create_client_result(&[0.8], wall_clock_now(), 1, false);
        save(&prefs, &config, unexpired_client_result);

        let new_client_result = create_client_result(&[0.4], wall_clock_now(), 2, true);

        // Pref result updated as model is updated.
        assert!(update_if_expired(
            &prefs,
            &clock,
            &config,
            new_client_result.clone(),
            false
        ));
        update_if_expired(&prefs, &clock, &config, new_client_result.clone(), false);

        let client_result = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(new_client_result, client_result);
    }

    #[test]
    fn update_prefs_if_expired_result() {
        let (prefs, clock) = fixture();
        let config = create_test_config();

        // Saving expired result for client in prefs.
        save(
            &prefs,
            &config,
            create_client_result(&[0.4], wall_clock_now() - TimeDelta::from_days(8), 1, false),
        );

        let new_client_result = create_client_result(&[0.8], wall_clock_now(), 1, false);

        // Expired pref updates with new client result.
        assert!(update_if_expired(
            &prefs,
            &clock,
            &config,
            new_client_result.clone(),
            false
        ));
        update_if_expired(&prefs, &clock, &config, new_client_result.clone(), false);

        let result_from_pref = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(new_client_result, result_from_pref);
    }

    #[test]
    fn mark_result_as_used() {
        let (prefs, clock) = fixture();
        let config = create_test_config();

        let client_result = create_client_result(&[0.8], wall_clock_now(), 1, false);
        let is_prefs_updated = update_if_expired(&prefs, &clock, &config, client_result, false);

        // Writing results to prefs the first time should not update used timestamp.
        assert!(is_prefs_updated);
        let client_result_from_pref = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(client_result_from_pref.first_used_timestamp.unwrap_or(0), 0);

        // Marking result as used should update the used timestamp.
        {
            let mut result_prefs = ClientResultPrefs::new(&prefs);
            CachedResultWriter::new(&mut result_prefs, &clock).mark_result_as_used(&config);
        }
        let client_result_first_use = read(&prefs, &config).expect("the result is in prefs");
        assert!(client_result_first_use.first_used_timestamp.unwrap_or(0) > 0);

        // Marking result as used in the future should not reset first used timestamp.
        clock.advance(TimeDelta::from_secs(10));
        {
            let mut result_prefs = ClientResultPrefs::new(&prefs);
            CachedResultWriter::new(&mut result_prefs, &clock).mark_result_as_used(&config);
        }
        let client_result_second_use = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(
            client_result_first_use.first_used_timestamp,
            client_result_second_use.first_used_timestamp
        );
    }

    /// `CacheModelExecution` with a writer that lives for the call.
    fn cache_model_execution(
        prefs: &Rc<PrefService>,
        clock: &TestClock,
        config: &Config,
        result: &PredictionResult,
    ) {
        let mut result_prefs = ClientResultPrefs::new(prefs);
        CachedResultWriter::new(&mut result_prefs, clock).cache_model_execution(config, result);
    }

    #[test]
    fn cache_model_execution_test() {
        let (prefs, clock) = fixture();
        let config = create_test_config();

        let save_result1 = create_client_result(&[0.8], wall_clock_now(), 1, false);

        // Caching should save the result to prefs and mark as used.
        cache_model_execution(&prefs, &clock, &config, save_result1.client_result());

        let client_result_first_exec = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(
            save_result1.client_result(),
            client_result_first_exec.client_result()
        );
        assert!(client_result_first_exec.first_used_timestamp.unwrap_or(0) > 0);
        assert_eq!(
            client_result_first_exec.timestamp_us,
            client_result_first_exec.first_used_timestamp
        );

        clock.advance(TimeDelta::from_secs(10));

        // Caching another result (before expiry) should still overwrite the existing
        // result.
        let save_result2 = create_client_result(&[0.5], wall_clock_now(), 1, false);
        cache_model_execution(&prefs, &clock, &config, save_result2.client_result());

        let client_result_second_exec = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(
            save_result2.client_result(),
            client_result_second_exec.client_result()
        );
        assert!(client_result_second_exec.first_used_timestamp.unwrap_or(0) > 0);
        assert_eq!(
            client_result_second_exec.timestamp_us,
            client_result_second_exec.first_used_timestamp
        );
    }

    #[test]
    fn cache_model_execution_overwrites_any_prefs() {
        let (prefs, clock) = fixture();
        let config = create_test_config();

        // Saving unexpired result for client in prefs.
        let saved_client_result = create_client_result(&[0.8], wall_clock_now(), 1, false);
        update_if_expired(&prefs, &clock, &config, saved_client_result, false);
        assert!(read(&prefs, &config).is_some());

        // Cache execution should overwrite the existing result.
        let save_result2 = create_client_result(&[0.5], wall_clock_now(), 1, false);
        cache_model_execution(&prefs, &clock, &config, save_result2.client_result());

        let client_result_after_exec = read(&prefs, &config).expect("the result is in prefs");
        assert_eq!(
            save_result2.client_result(),
            client_result_after_exec.client_result()
        );
        assert!(client_result_after_exec.first_used_timestamp.unwrap_or(0) > 0);
        assert_eq!(
            client_result_after_exec.timestamp_us,
            client_result_after_exec.first_used_timestamp
        );
    }
}
