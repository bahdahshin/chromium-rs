// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_model_access_controller.{h,cc}`.
//!
//! The C++ class reads global feature flags, the Chrome version, and the global
//! histograms. Here those are passed in: the [`FeatureList`] and the version
//! string when the controller is made, and the [`Histograms`] and the [`Clock`]
//! too.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_optimization_guide_s1::on_device_prefs::localstate::{
    ON_DEVICE_MODEL_CHROME_VERSION, ON_DEVICE_MODEL_CRASH_COUNT, ON_DEVICE_MODEL_VALIDATION_RESULT,
};
use components_optimization_guide_s2::on_device_model_validator::{
    get_on_device_model_validation_attempt_count, is_on_device_model_validation_enabled,
    should_on_device_model_block_on_validation_failure,
    should_on_device_model_clear_validation_on_version_change, OnDeviceModelValidationResult,
};
use components_prefs_s2::pref_service::PrefService;

use crate::on_device_capability::OnDeviceModelEligibilityReason;

const COMPONENT_VERSION_KEY: &str = "component_version";
const RESULT_KEY: &str = "result";
const ATTEMPT_COUNT_KEY: &str = "attempt_count";

const CRASH_COUNT_HISTOGRAM: &str = "OptimizationGuide.ModelExecution.OnDeviceModelCrashCount";
const VALIDATION_STARTED_HISTOGRAM: &str = "OptimizationGuide.ModelExecution.\
     OnDeviceModelValidationResultOnValidationStarted";

/// Returns the number of crashes without a successful response before the
/// on-device model won't be used.
pub const fn get_on_device_model_crash_count_before_disable() -> i32 {
    3
}

/// The maximum backoff after crashes.
pub const fn get_on_device_model_max_crash_backoff_time() -> TimeDelta {
    TimeDelta::from_hours(1)
}

/// The base backoff after crashes.
pub const fn get_on_device_model_crash_backoff_base_time() -> TimeDelta {
    TimeDelta::from_minutes(1)
}

/// `ConvertToOnDeviceModelValidationResult`: a stored number is a result, and a
/// number that is not a result is `Unknown`.
fn convert_to_on_device_model_validation_result(value: i32) -> OnDeviceModelValidationResult {
    use OnDeviceModelValidationResult as V;
    match value {
        0 => V::Unknown,
        1 => V::Pending,
        2 => V::Success,
        3 => V::NonMatchingOutput,
        4 => V::ServiceCrash,
        5 => V::Interrupted,
        _ => V::Unknown,
    }
}

/// `GetNextAttemptAfterBackoff`: the time of the next attempt, which is `now`
/// plus `min_backoff` times two to the power of the excess crash count, but at
/// most `max_backoff`. It is `now` if there is no excess.
///
/// The power and the product saturate, so a large count gives `max_backoff`.
fn get_next_attempt_after_backoff(
    now: Time,
    current_count: i32,
    disable_count: i32,
    min_backoff: TimeDelta,
    max_backoff: TimeDelta,
) -> Time {
    let diff = current_count.saturating_sub(disable_count);
    if diff < 0 {
        return now;
    }
    // `1 << 63` is negative in an i64, so the power saturates from 62 on.
    let scale_factor = if diff < 62 { 1_i64 << diff } else { i64::MAX };
    let backoff_micros = min_backoff
        .in_micros()
        .saturating_mul(scale_factor)
        .min(max_backoff.in_micros());
    now + TimeDelta::from_micros(backoff_micros)
}

/// `OnDeviceModelAccessController::ValidationState`.
#[derive(Clone, Debug, PartialEq)]
struct ValidationState {
    component_version: String,
    result: OnDeviceModelValidationResult,
    attempt_count: i32,
}

impl Default for ValidationState {
    fn default() -> Self {
        Self {
            component_version: String::new(),
            result: OnDeviceModelValidationResult::Unknown,
            attempt_count: 0,
        }
    }
}

/// `OnDeviceModelAccessController` determines when the model may be used.
/// If the model repeatedly crashes, or the GPU is blocked, then it disallows
/// usage of the model. It stores its state in prefs.
pub struct OnDeviceModelAccessController<'a> {
    pref_service: &'a PrefService,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    features: FeatureList,
    is_gpu_blocked: bool,
    next_attempt_time_after_crash: Time,
}

impl<'a> OnDeviceModelAccessController<'a> {
    /// Makes the controller. If `chrome_version` differs from the version that
    /// is stored, the crash count is reset, and so is the validation state, or
    /// only its attempt count, as the features say.
    pub fn new(
        pref_service: &'a PrefService,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
        features: FeatureList,
        chrome_version: &str,
    ) -> Self {
        let next_attempt_time_after_crash = clock.now();
        let controller = Self {
            pref_service,
            clock,
            histograms,
            features,
            is_gpu_blocked: false,
            next_attempt_time_after_crash,
        };
        if controller
            .pref_service
            .get_string(ON_DEVICE_MODEL_CHROME_VERSION)
            != chrome_version
        {
            // When the version changes, reset the counts so that we try again.
            controller
                .pref_service
                .set_integer(ON_DEVICE_MODEL_CRASH_COUNT, 0);
            controller
                .pref_service
                .set_string(ON_DEVICE_MODEL_CHROME_VERSION, chrome_version);
            if should_on_device_model_clear_validation_on_version_change(&controller.features) {
                controller
                    .pref_service
                    .set_dict(ON_DEVICE_MODEL_VALIDATION_RESULT, Dict::new());
            } else {
                // If the full validation result is not cleared, at least reset the
                // attempt count to allow validation to continue.
                let mut state = controller.get_validation_state();
                if state.attempt_count > 0 {
                    state.attempt_count = 0;
                    controller.set_validation_state(&state);
                }
            }
        }
        controller
    }

    /// `ShouldStartNewSession`: returns `Success` if a new session should be
    /// started.
    pub fn should_start_new_session(&self) -> OnDeviceModelEligibilityReason {
        if self.is_gpu_blocked {
            return OnDeviceModelEligibilityReason::GpuBlocked;
        }
        if self.pref_service.get_integer(ON_DEVICE_MODEL_CRASH_COUNT)
            >= get_on_device_model_crash_count_before_disable()
            && self.clock.now() < self.next_attempt_time_after_crash
        {
            return OnDeviceModelEligibilityReason::TooManyRecentCrashes;
        }
        if is_on_device_model_validation_enabled(&self.features)
            && should_on_device_model_block_on_validation_failure(&self.features)
        {
            let state = self.get_validation_state();
            if state.component_version.is_empty()
                || state.result == OnDeviceModelValidationResult::Pending
            {
                return OnDeviceModelEligibilityReason::ValidationPending;
            } else if state.result != OnDeviceModelValidationResult::Success {
                return OnDeviceModelEligibilityReason::ValidationFailed;
            }
        }
        OnDeviceModelEligibilityReason::Success
    }

    /// Called when the complete response was received.
    pub fn on_response_completed(&mut self) {
        self.pref_service
            .set_integer(ON_DEVICE_MODEL_CRASH_COUNT, 0);
        self.next_attempt_time_after_crash = self.clock.now();
    }

    /// Called when a connection from the remote happens prematurely. Returns the
    /// next time the model can be loaded.
    pub fn on_disconnected_from_remote(&mut self) -> Time {
        let crash_count = self
            .pref_service
            .get_integer(ON_DEVICE_MODEL_CRASH_COUNT)
            .saturating_add(1);
        self.histograms
            .record(CRASH_COUNT_HISTOGRAM, i64::from(crash_count));
        self.pref_service
            .set_integer(ON_DEVICE_MODEL_CRASH_COUNT, crash_count);
        // If the model will be disabled because of crash count, use exponential
        // backoff to re-enable.
        self.next_attempt_time_after_crash = get_next_attempt_after_backoff(
            self.clock.now(),
            crash_count,
            get_on_device_model_crash_count_before_disable(),
            get_on_device_model_crash_backoff_base_time(),
            get_on_device_model_max_crash_backoff_time(),
        );
        self.next_attempt_time_after_crash
    }

    /// Called if using the GPU is blocked.
    pub fn on_gpu_blocked(&mut self) {
        self.is_gpu_blocked = true;
    }

    /// Returns true if a validation attempt can be started. This is false if
    /// validation is disabled, has already succeeded, or the maximum number of
    /// attempts has already been reached.
    pub fn has_remaining_validation_attempts(&self, version: &str) -> bool {
        if !is_on_device_model_validation_enabled(&self.features) {
            return false;
        }
        let mut state = self.get_validation_state();
        if state.component_version != version {
            state = ValidationState::default();
        }
        // Don't need to re-validate on success.
        if state.result == OnDeviceModelValidationResult::Success {
            return false;
        }
        state.attempt_count < get_on_device_model_validation_attempt_count(&self.features)
    }

    /// Begins a validation attempt, if any attempts remain. Returns true if an
    /// attempt was started.
    pub fn maybe_begin_validation(&self, component_version: &str) -> bool {
        if !is_on_device_model_validation_enabled(&self.features) {
            return false;
        }

        let mut state = self.get_validation_state();
        if state.component_version != component_version {
            state = ValidationState::default();
        }
        self.histograms
            .record(VALIDATION_STARTED_HISTOGRAM, state.result.as_sample());
        // Don't need to re-validate on success.
        if state.result == OnDeviceModelValidationResult::Success {
            return false;
        }

        state.attempt_count = state.attempt_count.saturating_add(1);
        state.component_version = component_version.to_owned();
        state.result = OnDeviceModelValidationResult::Pending;
        self.set_validation_state(&state);
        if state.attempt_count > get_on_device_model_validation_attempt_count(&self.features) {
            return false;
        }
        true
    }

    /// Records the result of the validation attempt that is running.
    pub fn on_validation_finished(&self, result: OnDeviceModelValidationResult) {
        let mut state = self.get_validation_state();
        state.result = result;
        self.set_validation_state(&state);
    }

    fn get_validation_state(&self) -> ValidationState {
        let dict = self
            .pref_service
            .get_dict(ON_DEVICE_MODEL_VALIDATION_RESULT);
        let mut state = ValidationState::default();
        if let Some(component_version) = dict.get(COMPONENT_VERSION_KEY).and_then(Value::as_str) {
            state.component_version = component_version.to_owned();
        }
        let stored_result =
            find_int(&dict, RESULT_KEY).unwrap_or(OnDeviceModelValidationResult::Unknown as i32);
        state.result = convert_to_on_device_model_validation_result(stored_result);
        state.attempt_count = find_int(&dict, ATTEMPT_COUNT_KEY).unwrap_or(0);
        state
    }

    fn set_validation_state(&self, state: &ValidationState) {
        let mut dict = Dict::new();
        dict.insert(RESULT_KEY.to_owned(), Value::Int(state.result as i32));
        dict.insert(
            ATTEMPT_COUNT_KEY.to_owned(),
            Value::Int(state.attempt_count),
        );
        dict.insert(
            COMPONENT_VERSION_KEY.to_owned(),
            Value::String(state.component_version.clone()),
        );
        self.pref_service
            .set_dict(ON_DEVICE_MODEL_VALIDATION_RESULT, dict);
    }
}

/// `Dict::FindInt`: the value if the key holds an integer.
fn find_int(dict: &Dict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants() {
        assert_eq!(get_on_device_model_crash_count_before_disable(), 3);
        assert_eq!(
            get_on_device_model_max_crash_backoff_time(),
            TimeDelta::from_hours(1)
        );
        assert_eq!(
            get_on_device_model_crash_backoff_base_time(),
            TimeDelta::from_minutes(1)
        );
    }

    #[test]
    fn backoff_is_zero_without_excess_crashes() {
        let now = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let next = get_next_attempt_after_backoff(
            now,
            2,
            3,
            TimeDelta::from_minutes(1),
            TimeDelta::from_hours(1),
        );
        assert_eq!(next, now);
    }

    #[test]
    fn backoff_doubles_and_is_capped() {
        let now = Time::UNIX_EPOCH + TimeDelta::from_days(1);
        let min = TimeDelta::from_minutes(1);
        let max = TimeDelta::from_hours(1);
        // One excess crash doubles the base backoff.
        assert_eq!(
            get_next_attempt_after_backoff(now, 4, 3, min, max),
            now + TimeDelta::from_minutes(2)
        );
        // Two excess crashes give four times the base backoff.
        assert_eq!(
            get_next_attempt_after_backoff(now, 5, 3, min, max),
            now + TimeDelta::from_minutes(4)
        );
        // A large count is capped at the maximum, without overflow.
        assert_eq!(
            get_next_attempt_after_backoff(now, i32::MAX, 3, min, max),
            now + max
        );
        // Sixty-three excess crashes must not give a negative power of two.
        assert_eq!(
            get_next_attempt_after_backoff(now, 3 + 63, 3, min, max),
            now + max
        );
    }

    #[test]
    fn stored_result_numbers() {
        assert_eq!(
            convert_to_on_device_model_validation_result(2),
            OnDeviceModelValidationResult::Success
        );
        assert_eq!(
            convert_to_on_device_model_validation_result(-1),
            OnDeviceModelValidationResult::Unknown
        );
        assert_eq!(
            convert_to_on_device_model_validation_result(6),
            OnDeviceModelValidationResult::Unknown
        );
    }
}
