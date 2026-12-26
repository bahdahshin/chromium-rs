// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_telemetry_logger`.
//!
//! Differences from the C++:
//! - `base::TimeTicks::Now()` is read from the [`TicksClock`] that the caller
//!   gives in [`Telemetry`]. Histograms go to the [`Histograms`] given there too.
//! - `UmaHistogramMediumTimes` and `UmaHistogramTimes` record milliseconds, as
//!   the [`Histograms`] documentation asks. `UmaHistogramEnumeration` records the
//!   enum value.
//! - `TimeDelta / num_tokens` is integer division of the microseconds, which
//!   gives the C++ result.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::OnDeviceFeature;
use components_optimization_guide_s1::on_device_model_names::{
    convert_base_model_to_uma_model_name, OnDeviceBaseModel,
};
use components_optimization_guide_s2::on_device_features::get_variant_name;

/// Reads `base::TimeTicks::Now()`.
pub trait TicksClock {
    /// `base::TimeTicks::Now()`.
    fn now(&self) -> TimeTicks;
}

/// What the logger needs from the browser: the histogram sink and the clock.
#[derive(Clone)]
pub struct Telemetry {
    pub histograms: Histograms,
    pub clock: Rc<dyn TicksClock>,
}

/// A helper class to log telemetry and result histograms for a single on-device
/// model execution request. This is shared between OnDeviceExecution and custom
/// execution paths like Prompt API. This class should be created per
/// call/request to a session.
pub struct OnDeviceRequestTelemetryLogger {
    telemetry: Telemetry,
    feature: OnDeviceFeature,
    start_time: TimeTicks,
    first_response_time: TimeTicks,
    context_time: TimeTicks,
    completion_time: TimeTicks,
    // Execution result and completion histograms are only logged on destruction
    // when `base_model` is populated.
    base_model: Option<OnDeviceBaseModel>,
    result: Result,
}

/// Possible outcomes of ExecuteModel().
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum Result {
    /// On-device was not used.
    OnDeviceNotUsed = 0,
    /// On-device was used, and it completed successfully.
    UsedOnDevice = 1,
    /// Failed constructing message, and used server.
    FailedConstructingMessage = 2,
    /// Got a response from on-device, but failed constructing the message.
    FailedConstructingResponseMessage = 3,
    /// Timed out and used server.
    TimedOut = 4,
    /// Received a disconnect while waiting for response. This may trigger
    /// fallback to another model, e.g. on the server, if configured.
    DisconnectAndMaybeFallback = 5,
    /// Received a disconnect while waiting for response and cancelled.
    DisconnectAndCancel = 6,
    /// Response was cancelled (e.g. because ExecuteModel() was called while
    /// waiting for response or the client cancelled the request).
    Cancelled = 7,
    /// SessionImpl was destroyed while waiting for a response.
    DestroyedWhileWaitingForResponse = 8,
    /// On-device was used, it completed successfully, but the output is
    /// considered unsafe.
    UsedOnDeviceOutputUnsafe = 9,
    /// On-device was used, but the output was rejected (because contained PII).
    ContainedPii = 10,
    /// On-device was used, but the output was rejected because it had repeats.
    ResponseHadRepeats = 11,
    /// On-device was used and the output was complete but the output was
    /// rejected since it did not have the required safety scores.
    ResponseCompleteButNoRequiredSafetyScores = 12,
    /// On-device was used and completed successfully, but the output was not in
    /// a language that could be reliably evaluated for safety.
    UsedOnDeviceOutputUnsupportedLanguage = 13,
    /// On-device was used and completed successfully, but failed constructing
    /// the text safety remote request.
    FailedConstructingRemoteTextSafetyRequest = 14,
    /// On-device was used and completed successfully, but the text safety remote
    /// request failed for some reason.
    TextSafetyRemoteRequestFailed = 15,
    /// On-device was used, but the request was considered unsafe.
    RequestUnsafe = 16,
}

impl Result {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::RequestUnsafe;
}

/// The histogram name of `OptimizationGuide.ModelExecution.OnDeviceExecuteModelResult`.
const EXECUTE_MODEL_RESULT_HISTOGRAM: &str =
    "OptimizationGuide.ModelExecution.OnDeviceExecuteModelResult.";

impl OnDeviceRequestTelemetryLogger {
    /// Creates a logger that only records timing/token telemetry (e.g. for
    /// context-only Append() operations).
    pub fn new(telemetry: Telemetry, feature: OnDeviceFeature) -> Self {
        Self::build(telemetry, feature, None)
    }

    /// Creates a logger that records both timing/token telemetry and execution
    /// result/completion histograms on destruction.
    pub fn with_base_model(
        telemetry: Telemetry,
        feature: OnDeviceFeature,
        base_model: OnDeviceBaseModel,
    ) -> Self {
        Self::build(telemetry, feature, Some(base_model))
    }

    fn build(
        telemetry: Telemetry,
        feature: OnDeviceFeature,
        base_model: Option<OnDeviceBaseModel>,
    ) -> Self {
        Self {
            telemetry,
            feature,
            start_time: TimeTicks::default(),
            first_response_time: TimeTicks::default(),
            context_time: TimeTicks::default(),
            completion_time: TimeTicks::default(),
            base_model,
            result: Result::OnDeviceNotUsed,
        }
    }

    /// `set_result`.
    pub fn set_result(&mut self, result: Result) {
        self.result = result;
    }

    fn histogram_time(&self, name: String, delta: TimeDelta) {
        self.telemetry.histograms.record(&name, delta.in_millis());
    }

    fn now(&self) -> TimeTicks {
        self.telemetry.clock.now()
    }

    /// Starts the timer for latency telemetry histograms.
    ///
    /// # Panics
    ///
    /// Panics if the timer was already started (`CHECK`).
    pub fn start_telemetry_timer(&mut self) {
        assert!(
            self.start_time.is_null(),
            "the telemetry timer is started once"
        );
        self.start_time = self.now();
    }

    /// Records the time to the first response chunk.
    ///
    /// # Panics
    ///
    /// Panics if the timer was not started (`CHECK`).
    pub fn record_first_response(&mut self) {
        assert!(
            !self.start_time.is_null(),
            "the telemetry timer is not started"
        );
        if !self.first_response_time.is_null() {
            // Already recorded.
            return;
        }
        self.first_response_time = self.now();
        let time_to_first_response = self.first_response_time - self.start_time;
        self.histogram_time(
            format!(
                "OptimizationGuide.ModelExecution.OnDeviceFirstResponseTime.{}",
                get_variant_name(self.feature)
            ),
            time_to_first_response,
        );
    }

    /// Records the context processing time (prefill time).
    ///
    /// # Panics
    ///
    /// Panics if the timer was not started (`CHECK`).
    pub fn record_context_time(&mut self) {
        assert!(
            !self.start_time.is_null(),
            "the telemetry timer is not started"
        );
        if !self.context_time.is_null() {
            return;
        }
        self.context_time = self.now();
    }

    /// Records metrics on completion of response generation.
    ///
    /// # Panics
    ///
    /// Panics if the timer was not started (`CHECK`).
    pub fn record_completion(&mut self, num_tokens: u32) {
        assert!(
            !self.start_time.is_null(),
            "the telemetry timer is not started"
        );
        self.completion_time = self.now();
        let time_to_completion = self.completion_time - self.start_time;
        let variant = get_variant_name(self.feature);

        self.histogram_time(
            format!("OptimizationGuide.ModelExecution.OnDeviceResponseCompleteTime.{variant}"),
            time_to_completion,
        );

        self.telemetry.histograms.record(
            &format!("OptimizationGuide.ModelExecution.OnDeviceResponseCompleteTokens.{variant}"),
            i64::from(num_tokens),
        );

        if num_tokens > 0 && !self.first_response_time.is_null() {
            let per_token = TimeDelta::from_micros(
                (self.completion_time - self.first_response_time).in_micros()
                    / i64::from(num_tokens),
            );
            self.histogram_time(
                format!(
                    "OptimizationGuide.ModelExecution.OnDeviceResponseTokensTimeToNextToken.{variant}"
                ),
                per_token,
            );
        }
    }

    /// Records the time and result when destroyed while waiting for response.
    pub fn record_destroyed_while_waiting(&mut self) {
        self.set_result(Result::DestroyedWhileWaitingForResponse);
        if !self.start_time.is_null() {
            let elapsed = self.now() - self.start_time;
            self.histogram_time(
                format!(
                    "OptimizationGuide.ModelExecution.OnDeviceDestroyedWhileWaitingForResponseTime.{}",
                    get_variant_name(self.feature)
                ),
                elapsed,
            );
        }
    }

    /// `GetTimeToFirstResponse`.
    ///
    /// # Panics
    ///
    /// Panics if no first response was recorded (`CHECK`).
    pub fn get_time_to_first_response(&self) -> TimeDelta {
        assert!(
            !self.first_response_time.is_null(),
            "no first response recorded"
        );
        self.first_response_time - self.start_time
    }

    /// `GetTimeToContextProcessing`.
    ///
    /// # Panics
    ///
    /// Panics if the context time was not recorded (`CHECK`).
    pub fn get_time_to_context_processing(&self) -> TimeDelta {
        assert!(!self.context_time.is_null(), "no context time recorded");
        self.context_time - self.start_time
    }

    /// `GetTimeToCompletion`.
    ///
    /// # Panics
    ///
    /// Panics if the completion was not recorded (`CHECK`).
    pub fn get_time_to_completion(&self) -> TimeDelta {
        assert!(!self.completion_time.is_null(), "no completion recorded");
        self.completion_time - self.start_time
    }

    /// `GetStartTime`.
    pub fn get_start_time(&self) -> TimeTicks {
        self.start_time
    }
}

impl Drop for OnDeviceRequestTelemetryLogger {
    fn drop(&mut self) {
        let Some(base_model) = self.base_model else {
            return;
        };
        let histograms = &self.telemetry.histograms;
        if self.result == Result::UsedOnDevice {
            histograms.record(
                "OptimizationGuide.ModelExecution.OnDeviceModelCompleted",
                base_model as i64,
            );
            histograms.record(
                &format!(
                    "OptimizationGuide.ModelExecution.OnDeviceModelCompleted.{}",
                    get_variant_name(self.feature)
                ),
                base_model as i64,
            );
        }
        let feature_histogram = format!(
            "{EXECUTE_MODEL_RESULT_HISTOGRAM}{}",
            get_variant_name(self.feature)
        );
        histograms.record(&feature_histogram, self.result as i64);
        histograms.record(
            &format!(
                "{feature_histogram}.{}",
                convert_base_model_to_uma_model_name(base_model)
            ),
            self.result as i64,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// A clock that the test moves.
    struct FakeClock(Cell<TimeTicks>);

    impl TicksClock for FakeClock {
        fn now(&self) -> TimeTicks {
            self.0.get()
        }
    }

    fn make_telemetry(clock: &Rc<FakeClock>) -> (Telemetry, Histograms) {
        let histograms = Histograms::default();
        let telemetry = Telemetry {
            histograms: histograms.clone(),
            clock: clock.clone(),
        };
        (telemetry, histograms)
    }

    #[test]
    fn result_max_value_is_the_last_entry() {
        assert_eq!(Result::MAX_VALUE as i64, 16);
        assert_eq!(Result::OnDeviceNotUsed as i64, 0);
    }

    #[test]
    fn timing_samples_are_recorded_in_milliseconds() {
        let clock = Rc::new(FakeClock(Cell::new(
            TimeTicks::default() + TimeDelta::from_days(1),
        )));
        let (telemetry, histograms) = make_telemetry(&clock);
        let mut logger = OnDeviceRequestTelemetryLogger::new(telemetry, OnDeviceFeature::kCompose);
        logger.start_telemetry_timer();
        clock.0.set(clock.0.get() + TimeDelta::from_millis(40));
        logger.record_first_response();
        clock.0.set(clock.0.get() + TimeDelta::from_millis(60));
        logger.record_completion(4);
        let name = format!(
            "OptimizationGuide.ModelExecution.OnDeviceFirstResponseTime.{}",
            get_variant_name(OnDeviceFeature::kCompose)
        );
        assert_eq!(histograms.samples(&name), vec![40]);
        assert_eq!(logger.get_time_to_completion(), TimeDelta::from_millis(100));
        // 60 ms over 4 tokens is 15 ms per token.
        let per_token = format!(
            "OptimizationGuide.ModelExecution.OnDeviceResponseTokensTimeToNextToken.{}",
            get_variant_name(OnDeviceFeature::kCompose)
        );
        assert_eq!(histograms.samples(&per_token), vec![15]);
    }

    #[test]
    fn first_response_is_recorded_once() {
        let clock = Rc::new(FakeClock(Cell::new(
            TimeTicks::default() + TimeDelta::from_days(1),
        )));
        let (telemetry, histograms) = make_telemetry(&clock);
        let mut logger = OnDeviceRequestTelemetryLogger::new(telemetry, OnDeviceFeature::kCompose);
        logger.start_telemetry_timer();
        clock.0.set(clock.0.get() + TimeDelta::from_millis(5));
        logger.record_first_response();
        clock.0.set(clock.0.get() + TimeDelta::from_millis(5));
        logger.record_first_response();
        let name = format!(
            "OptimizationGuide.ModelExecution.OnDeviceFirstResponseTime.{}",
            get_variant_name(OnDeviceFeature::kCompose)
        );
        assert_eq!(histograms.samples(&name), vec![5]);
        assert_eq!(
            logger.get_time_to_first_response(),
            TimeDelta::from_millis(5)
        );
    }
}
