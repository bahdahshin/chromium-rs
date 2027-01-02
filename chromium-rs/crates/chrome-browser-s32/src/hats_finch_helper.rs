// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/hats/hats_finch_helper.h` and `.cc`.
//!
//! The C++ reads the feature parameters of the global `base::FeatureList`. The
//! Rust reads them from the `FeatureList` that the caller passes in.

use std::time::{SystemTime, UNIX_EPOCH};

use ash_constants_s2::ash_pref_names;
use chrome_browser_s13::hats_config::HatsConfig;
use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};
use components_prefs_s2::pref_service::PrefService;

// These values should match the param key values in the finch config file.
const ENABLED_FOR_GOOGLERS_PARAM: &str = "enabled_for_googlers";
const CUSTOM_CLIENT_DATA_PARAM: &str = "custom_client_data";
const PROBABILITY_PARAM: &str = "prob";
const RESET_ALL_PARAM: &str = "reset_all";
const RESET_SURVEY_CYCLE_PARAM: &str = "reset_survey_cycle";
const SURVEY_CYCLE_LENGTH_PARAM: &str = "survey_cycle_length";
const SURVEY_START_DATE_MS_PARAM: &str = "survey_start_date_ms";
const TRIGGER_ID_PARAM: &str = "trigger_id";
const HISTOGRAM_NAME_PARAM: &str = "histogram_name";

/// `base::Time::Now()`: the system clock.
fn time_now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `Time::InMillisecondsFSinceUnixEpoch()`.
fn in_milliseconds_f_since_unix_epoch(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_micros() as f64 / 1000.0
}

/// `Time().FromMillisecondsSinceUnixEpoch(ms)` for a double. The value is
/// cut to whole microseconds. A NaN gives the null time, as `isnan(dt) ?
/// Time()` does in the C++.
fn time_from_milliseconds_since_unix_epoch(ms: f64) -> Time {
    if ms.is_nan() {
        return Time::default();
    }
    Time::UNIX_EPOCH + TimeDelta::from_micros((ms * 1000.0) as i64)
}

/// `HatsFinchHelper`: the survey cycle state of one HaTS survey.
pub struct HatsFinchHelper<'a> {
    /// The probability that the device is picked for the current survey cycle.
    probability_of_pick: f64,
    /// Days after which the dice is rolled again. `i32::MAX` when unset.
    survey_cycle_length: i32,
    /// The start of the first survey cycle.
    first_survey_start_date: Time,
    /// The survey's trigger id, which the Hats server uses to identify it.
    trigger_id: String,
    /// Whether the survey cycle needs to be reset.
    reset_survey_cycle: bool,
    /// Whether all HaTS state on the device needs to be reset.
    reset_hats: bool,
    /// Whether the device was selected for the current survey cycle.
    device_is_selected_for_cycle: bool,
    /// The survey cycle state is stored here.
    prefs: &'a PrefService,
    hats_config: &'a HatsConfig,
}

impl<'a> HatsFinchHelper<'a> {
    /// `HatsFinchHelper::GetTriggerID`. The feature must be enabled.
    ///
    /// # Panics
    ///
    /// Panics if the feature of `config` is not enabled, as the C++ `CHECK`
    /// does.
    pub fn get_trigger_id(features: &FeatureList, config: &HatsConfig) -> String {
        assert!(
            features.is_enabled(config.feature),
            "the HaTS feature is not enabled"
        );
        FeatureParam {
            feature: config.feature,
            name: TRIGGER_ID_PARAM,
            default: "",
        }
        .get_string(features)
    }

    /// `HatsFinchHelper::GetHistogramName`. Returns the `histogram_name`
    /// parameter if it starts with `ChromeOS.HaTS.`, and an empty string
    /// otherwise.
    ///
    /// # Panics
    ///
    /// Panics if the feature of `config` is not enabled.
    pub fn get_histogram_name(features: &FeatureList, config: &HatsConfig) -> String {
        assert!(
            features.is_enabled(config.feature),
            "the HaTS feature is not enabled"
        );
        let histogram_name = FeatureParam {
            feature: config.feature,
            name: HISTOGRAM_NAME_PARAM,
            default: "",
        }
        .get_string(features);
        if !histogram_name.starts_with("ChromeOS.HaTS.") {
            return String::new();
        }
        histogram_name
    }

    /// `HatsFinchHelper::GetCustomClientDataAsString`. Empty if the config has
    /// no data.
    ///
    /// # Panics
    ///
    /// Panics if the feature of `config` is not enabled.
    pub fn get_custom_client_data_as_string(features: &FeatureList, config: &HatsConfig) -> String {
        assert!(
            features.is_enabled(config.feature),
            "the HaTS feature is not enabled"
        );
        FeatureParam {
            feature: config.feature,
            name: CUSTOM_CLIENT_DATA_PARAM,
            default: "",
        }
        .get_string(features)
    }

    /// `HatsFinchHelper::IsEnabledForGooglers`. True only if the parameter
    /// `enabled_for_googlers` is `true`.
    ///
    /// # Panics
    ///
    /// Panics if the feature of `config` is not enabled.
    pub fn is_enabled_for_googlers(features: &FeatureList, config: &HatsConfig) -> bool {
        assert!(
            features.is_enabled(config.feature),
            "the HaTS feature is not enabled"
        );
        FeatureParam {
            feature: config.feature,
            name: ENABLED_FOR_GOOGLERS_PARAM,
            default: false,
        }
        .get(features)
    }

    /// `HatsFinchHelper::HatsFinchHelper`. `prefs` stores the survey cycle
    /// state. `features` gives the parameters of the feature of `hats_config`.
    pub fn new(
        prefs: &'a PrefService,
        hats_config: &'a HatsConfig,
        features: &FeatureList,
    ) -> Self {
        let mut helper = Self {
            probability_of_pick: 0.0,
            survey_cycle_length: i32::MAX,
            first_survey_start_date: Time::default(),
            trigger_id: String::new(),
            reset_survey_cycle: false,
            reset_hats: false,
            device_is_selected_for_cycle: false,
            prefs,
            hats_config,
        };
        helper.load_finch_param_values(features);

        // Reset prefs related to the survey cycle if the finch seed has the
        // reset param set. Do no further op until a new finch seed with the
        // reset flags unset is received.
        // Warning: `reset_hats` applies to all surveys.
        if helper.reset_survey_cycle || helper.reset_hats {
            prefs.clear_pref(hats_config.cycle_end_timestamp_pref_name);
            prefs.clear_pref(hats_config.is_selected_pref_name);
            if helper.reset_hats {
                prefs.clear_pref(ash_pref_names::HATS_LAST_INTERACTION_TIMESTAMP);
            }
            return helper;
        }

        helper.check_for_device_selection();
        helper
    }

    /// `HatsFinchHelper::IsDeviceSelectedForCurrentCycle`.
    pub fn is_device_selected_for_current_cycle(&self) -> bool {
        self.device_is_selected_for_cycle
    }

    /// `HatsFinchHelper::LoadFinchParamValues`. Does nothing if the feature is
    /// disabled, so the fields keep their defaults.
    fn load_finch_param_values(&mut self, features: &FeatureList) {
        let config = self.hats_config;
        if !features.is_enabled(config.feature) {
            return;
        }

        let mut probability_of_pick = FeatureParam {
            feature: config.feature,
            name: PROBABILITY_PARAM,
            default: -1.0,
        }
        .get(features);
        // A NaN is kept, as the C++ keeps it.
        if !probability_of_pick.is_nan() && !(0.0..=1.0).contains(&probability_of_pick) {
            probability_of_pick = 0.0;
        }
        self.probability_of_pick = probability_of_pick;

        let mut survey_cycle_length = FeatureParam {
            feature: config.feature,
            name: SURVEY_CYCLE_LENGTH_PARAM,
            default: 0,
        }
        .get(features);
        if survey_cycle_length <= 0 {
            survey_cycle_length = i32::MAX;
        }
        self.survey_cycle_length = survey_cycle_length;

        let mut first_survey_start_date_ms = FeatureParam {
            feature: config.feature,
            name: SURVEY_START_DATE_MS_PARAM,
            default: -1.0,
        }
        .get(features);
        if first_survey_start_date_ms < 0.0 {
            // A random date in the distant future, so that the survey never
            // starts until a new finch seed with the correct date is received.
            first_survey_start_date_ms = 2.0 * in_milliseconds_f_since_unix_epoch(time_now());
        }
        self.first_survey_start_date =
            time_from_milliseconds_since_unix_epoch(first_survey_start_date_ms);

        self.trigger_id = Self::get_trigger_id(features, config);

        self.reset_survey_cycle = FeatureParam {
            feature: config.feature,
            name: RESET_SURVEY_CYCLE_PARAM,
            default: false,
        }
        .get(features);
        self.reset_hats = FeatureParam {
            feature: config.feature,
            name: RESET_ALL_PARAM,
            default: false,
        }
        .get(features);

        // Every property is a no-op value if this is a reset finch seed.
        if self.reset_survey_cycle || self.reset_hats {
            self.probability_of_pick = 0.0;
            self.survey_cycle_length = i32::MAX;
            self.first_survey_start_date = time_from_milliseconds_since_unix_epoch(
                2.0 * in_milliseconds_f_since_unix_epoch(time_now()),
            );
        }
    }

    /// `HatsFinchHelper::HasPreviousCycleEnded`: whether the most recent
    /// survey cycle has passed its end date.
    fn has_previous_cycle_ended(&self) -> bool {
        let serialized_timestamp = self
            .prefs
            .get_int64(self.hats_config.cycle_end_timestamp_pref_name);
        let recent_survey_cycle_end_time =
            Time::from_origin(TimeDelta::from_micros(serialized_timestamp));
        recent_survey_cycle_end_time < time_now()
    }

    /// `HatsFinchHelper::ComputeNextEndDate`: the first start date plus whole
    /// cycles, that is after now.
    fn compute_next_end_date(&self) -> Time {
        let delta = TimeDelta::from_days(i64::from(self.survey_cycle_length));
        let now = time_now();
        let mut start_date = self.first_survey_start_date;
        loop {
            start_date = start_date + delta;
            if start_date >= now {
                break;
            }
        }
        start_date
    }

    /// `HatsFinchHelper::CheckForDeviceSelection`. The dice is rolled once per
    /// survey cycle, and the result is stored in the prefs.
    fn check_for_device_selection(&mut self) {
        self.device_is_selected_for_cycle = false;

        // The dice is rolled only once per survey cycle. If it has already been
        // done for the current cycle, then keep the stored value of the result.
        if !self.has_previous_cycle_ended() {
            self.device_is_selected_for_cycle = self
                .prefs
                .get_boolean(self.hats_config.is_selected_pref_name);
            return;
        }

        // If the start date for the survey is in the future, do nothing.
        if self.first_survey_start_date > time_now() {
            return;
        }

        // Start a new survey cycle and compute its end date.
        let survey_cycle_end_date = self.compute_next_end_date();
        self.prefs.set_int64(
            self.hats_config.cycle_end_timestamp_pref_name,
            survey_cycle_end_date.since_origin().in_micros(),
        );

        let rand_double = SystemRandom.double();
        let mut is_selected = rand_double < self.probability_of_pick;

        // Trigger IDs are hash strings of around 26 characters.
        is_selected = is_selected && self.trigger_id.len() > 15;

        self.prefs
            .set_boolean(self.hats_config.is_selected_pref_name, is_selected);
        self.device_is_selected_for_cycle = is_selected;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ash_constants_s1::ash_features;
    use ash_constants_s2::ash_pref_names::{
        HATS_DEVICE_IS_SELECTED, HATS_LAST_INTERACTION_TIMESTAMP, HATS_SURVEY_CYCLE_END_TIMESTAMP,
    };
    use chrome_browser_s13::hats_config::hats_general_survey;
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::{
        PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS,
    };
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use components_prefs_s2::value_conv::int64_to_value;
    use std::rc::Rc;

    /// An in-memory user pref store. It is a copy of the test store of
    /// `components-optimization-guide-s7`, because the one of
    /// `components-prefs-s2` is test-only.
    mod test_store {
        use std::cell::RefCell;
        use std::rc::Rc;

        use chromium_base::observers::ObserverList;
        use chromium_base::value::{Dict, Value};
        use components_prefs_s1::dotted_path::{
            find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
        };
        use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
        use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
        use components_prefs_s1::writeable_pref_store::WriteablePrefStore;

        #[derive(Default)]
        pub struct MemoryPrefStore {
            values: RefCell<Dict>,
            observers: ObserverList<dyn PrefStoreObserver>,
        }

        impl PrefStore for MemoryPrefStore {
            fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
                self.observers.add(observer);
            }

            fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
                self.observers.remove(observer);
            }

            fn has_observers(&self) -> bool {
                !self.observers.is_empty()
            }

            fn get_value(&self, key: &str) -> Option<Value> {
                find_by_dotted_path(&self.values.borrow(), key).cloned()
            }

            fn get_values(&self) -> Dict {
                self.values.borrow().clone()
            }
        }

        impl WriteablePrefStore for MemoryPrefStore {
            fn set_value(&self, key: &str, value: Value, flags: u32) {
                self.set_value_silently(key, value, flags);
                self.report_value_changed(key, flags);
            }

            fn remove_value(&self, key: &str, flags: u32) {
                if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                    self.report_value_changed(key, flags);
                }
            }

            fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
                match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                    Some(value) => {
                        visit(value);
                        true
                    }
                    None => false,
                }
            }

            fn report_value_changed(&self, key: &str, _flags: u32) {
                self.observers
                    .notify(|observer| observer.on_pref_value_changed(key));
            }

            fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
                set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
            }

            fn remove_values_by_prefix_silently(&self, prefix: &str) {
                let dotted = format!("{prefix}.");
                self.values
                    .borrow_mut()
                    .retain(|key, _| key != prefix && !key.starts_with(&dotted));
            }
        }

        impl PersistentPrefStore for MemoryPrefStore {
            fn read_only(&self) -> bool {
                false
            }

            fn get_read_error(&self) -> PrefReadError {
                PrefReadError::None
            }

            fn read_prefs(&self) -> PrefReadError {
                PrefReadError::None
            }

            fn read_prefs_async(
                &self,
                _error_delegate: Option<
                    Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
                >,
            ) {
            }

            fn schedule_pending_lossy_writes(&self) {}

            fn on_store_deletion_from_disk(&self) {}

            fn has_read_error_delegate(&self) -> bool {
                false
            }
        }
    }

    const VALID_TRIGGER_ID: &str = "1gksUIDXA0jBnuK8T6R0NfspWBvA";

    /// The prefs of the profile: the HaTS prefs registered with their defaults.
    fn make_prefs() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            HATS_DEVICE_IS_SELECTED,
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        for name in [
            HATS_SURVEY_CYCLE_END_TIMESTAMP,
            HATS_LAST_INTERACTION_TIMESTAMP,
        ] {
            registry.register_preference(
                name,
                int64_to_value(0),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Int64,
            );
        }
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(test_store::MemoryPrefStore::default())));
        factory.create(registry)
    }

    /// Feature parameters of `HaTS`, as `CreateParamMap` of the C++ test.
    struct ParamMap {
        prob: &'static str,
        cycle_length: &'static str,
        start_date: &'static str,
        reset_survey: &'static str,
        reset: &'static str,
        trigger_id: &'static str,
        custom_client_data: &'static str,
        enabled_for_googlers: &'static str,
    }

    impl ParamMap {
        fn new(
            prob: &'static str,
            cycle_length: &'static str,
            start_date: &'static str,
            reset_survey: &'static str,
            reset: &'static str,
            trigger_id: &'static str,
        ) -> Self {
            Self {
                prob,
                cycle_length,
                start_date,
                reset_survey,
                reset,
                trigger_id,
                custom_client_data: "",
                enabled_for_googlers: "",
            }
        }
    }

    /// `SetFeatureParams`: enables the feature with these parameters.
    fn features_with(params: &ParamMap) -> FeatureList {
        let mut features = FeatureList::default();
        let feature = ash_features::HAPPINESS_TRACKING_SYSTEM;
        features.set_enabled(&feature, true);
        for (name, value) in [
            (PROBABILITY_PARAM, params.prob),
            (SURVEY_CYCLE_LENGTH_PARAM, params.cycle_length),
            (SURVEY_START_DATE_MS_PARAM, params.start_date),
            (RESET_SURVEY_CYCLE_PARAM, params.reset_survey),
            (RESET_ALL_PARAM, params.reset),
            (TRIGGER_ID_PARAM, params.trigger_id),
            (CUSTOM_CLIENT_DATA_PARAM, params.custom_client_data),
            (ENABLED_FOR_GOOGLERS_PARAM, params.enabled_for_googlers),
        ] {
            features.set_param(&feature, name, value);
        }
        features
    }

    fn time_from_ms(ms: i64) -> Time {
        time_from_milliseconds_since_unix_epoch(ms as f64)
    }

    #[test]
    fn init_finch_seed_valid_values() {
        let params = ParamMap::new(
            "1.0",
            "7",
            "1475613895337",
            "false",
            "false",
            VALID_TRIGGER_ID,
        );
        let features = features_with(&params);
        let prefs = make_prefs();
        let config = hats_general_survey();

        let helper = HatsFinchHelper::new(&prefs, &config, &features);

        assert_eq!(helper.probability_of_pick, 1.0);
        assert_eq!(helper.survey_cycle_length, 7);
        assert_eq!(helper.first_survey_start_date, time_from_ms(1475613895337));
        assert_eq!(helper.trigger_id, VALID_TRIGGER_ID);
        assert!(!helper.reset_survey_cycle);
        assert!(!helper.reset_hats);
    }

    #[test]
    fn init_finch_seed_invalid_values() {
        let params = ParamMap::new("-0.1", "-1", "-1000", "false", "false", "1A2B3C4D5");
        let features = features_with(&params);
        let prefs = make_prefs();
        let config = hats_general_survey();

        let current_time = time_now();
        let helper = HatsFinchHelper::new(&prefs, &config, &features);

        assert_eq!(helper.probability_of_pick, 0.0);
        assert_eq!(helper.survey_cycle_length, i32::MAX);
        assert!(
            in_milliseconds_f_since_unix_epoch(helper.first_survey_start_date)
                >= 2.0 * in_milliseconds_f_since_unix_epoch(current_time)
        );
    }

    #[test]
    fn test_compute_next_date() {
        let params = ParamMap::new("0", "7", "0", "false", "false", VALID_TRIGGER_ID);
        let features = features_with(&params);
        let prefs = make_prefs();
        let config = hats_general_survey();

        let current_time = time_now();
        let mut helper = HatsFinchHelper::new(&prefs, &config, &features);

        // Case 1.
        let start_date = current_time - TimeDelta::from_days(10);
        helper.first_survey_start_date = start_date;
        let expected_date =
            start_date + TimeDelta::from_days(2 * i64::from(helper.survey_cycle_length));
        assert_eq!(
            in_milliseconds_f_since_unix_epoch(expected_date),
            in_milliseconds_f_since_unix_epoch(helper.compute_next_end_date())
        );

        // Case 2.
        let future_time = current_time + TimeDelta::from_days(10);
        helper.first_survey_start_date = future_time;
        let expected_date =
            future_time + TimeDelta::from_days(i64::from(helper.survey_cycle_length));
        assert_eq!(
            in_milliseconds_f_since_unix_epoch(expected_date),
            in_milliseconds_f_since_unix_epoch(helper.compute_next_end_date())
        );
    }

    #[test]
    fn reset_survey_cycle() {
        let params = ParamMap::new(
            "0.5",
            "7",
            "1475613895337",
            "true",
            "false",
            VALID_TRIGGER_ID,
        );
        let features = features_with(&params);
        let prefs = make_prefs();
        let config = hats_general_survey();

        let initial_timestamp = time_now().since_origin().in_micros();
        prefs.set_boolean(HATS_DEVICE_IS_SELECTED, true);
        prefs.set_int64(HATS_SURVEY_CYCLE_END_TIMESTAMP, initial_timestamp);

        let current_time = time_now();
        let helper = HatsFinchHelper::new(&prefs, &config, &features);

        assert_eq!(helper.probability_of_pick, 0.0);
        assert_eq!(helper.survey_cycle_length, i32::MAX);
        assert!(
            in_milliseconds_f_since_unix_epoch(helper.first_survey_start_date)
                >= 2.0 * in_milliseconds_f_since_unix_epoch(current_time)
        );

        assert!(!prefs.get_boolean(HATS_DEVICE_IS_SELECTED));
        assert_ne!(
            prefs.get_int64(HATS_SURVEY_CYCLE_END_TIMESTAMP),
            initial_timestamp
        );
    }

    #[test]
    fn reset_hats() {
        let params = ParamMap::new(
            "0.5",
            "7",
            "1475613895337",
            "false",
            "true",
            VALID_TRIGGER_ID,
        );
        let features = features_with(&params);
        let prefs = make_prefs();
        let config = hats_general_survey();

        let initial_timestamp = time_now().since_origin().in_micros();
        prefs.set_boolean(HATS_DEVICE_IS_SELECTED, true);
        prefs.set_int64(HATS_SURVEY_CYCLE_END_TIMESTAMP, initial_timestamp);
        prefs.set_int64(HATS_LAST_INTERACTION_TIMESTAMP, initial_timestamp);

        let current_time = time_now();
        let helper = HatsFinchHelper::new(&prefs, &config, &features);

        assert_eq!(helper.probability_of_pick, 0.0);
        assert_eq!(helper.survey_cycle_length, i32::MAX);
        assert!(
            in_milliseconds_f_since_unix_epoch(helper.first_survey_start_date)
                >= 2.0 * in_milliseconds_f_since_unix_epoch(current_time)
        );

        assert!(!prefs.get_boolean(HATS_DEVICE_IS_SELECTED));
        assert_ne!(
            prefs.get_int64(HATS_SURVEY_CYCLE_END_TIMESTAMP),
            initial_timestamp
        );
        assert_ne!(
            prefs.get_int64(HATS_LAST_INTERACTION_TIMESTAMP),
            initial_timestamp
        );
    }

    #[test]
    fn start_date_nan_is_the_null_time() {
        // `base::Time().FromMillisecondsSinceUnixEpoch(NaN)` is the null time.
        assert!(time_from_milliseconds_since_unix_epoch(f64::NAN).is_null());
        assert_eq!(
            time_from_milliseconds_since_unix_epoch(0.0),
            Time::UNIX_EPOCH
        );
    }

    #[test]
    fn no_custom_client_data() {
        let params = ParamMap::new(
            "1.0",
            "7",
            "1475613895337",
            "false",
            "false",
            VALID_TRIGGER_ID,
        );
        let features = features_with(&params);
        let config = hats_general_survey();

        assert_eq!(
            HatsFinchHelper::get_custom_client_data_as_string(&features, &config),
            ""
        );
    }

    #[test]
    fn custom_client_data() {
        let mut params = ParamMap::new(
            "1.0",
            "7",
            "1475613895337",
            "false",
            "false",
            VALID_TRIGGER_ID,
        );
        params.custom_client_data = "12345";
        let features = features_with(&params);
        let config = hats_general_survey();

        assert_eq!(
            HatsFinchHelper::get_custom_client_data_as_string(&features, &config),
            "12345"
        );
    }

    #[test]
    fn no_enabled_for_googlers_config() {
        let params = ParamMap::new(
            "1.0",
            "7",
            "1475613895337",
            "false",
            "false",
            VALID_TRIGGER_ID,
        );
        let features = features_with(&params);
        let config = hats_general_survey();

        assert!(!HatsFinchHelper::is_enabled_for_googlers(
            &features, &config
        ));
    }

    #[test]
    fn enabled_for_googlers() {
        let mut params = ParamMap::new(
            "1.0",
            "7",
            "1475613895337",
            "false",
            "false",
            VALID_TRIGGER_ID,
        );
        params.enabled_for_googlers = "true";
        let features = features_with(&params);
        let config = hats_general_survey();

        assert!(HatsFinchHelper::is_enabled_for_googlers(&features, &config));
    }
}
