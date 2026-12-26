// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/backoff_delay_provider.h` and `.cc`.

use chromium_base::time::TimeDelta;
use chromium_base::token::{Random, SystemRandom};

use crate::time_util::mul_f64;
use components_sync_s2::engine::sync_protocol_error::SyncProtocolErrorType;
use components_sync_s2::engine::syncer_error::{SyncerError, SyncerErrorType};

use super::cycle::model_neutral_state::ModelNeutralState;
use components_sync_s3::engine::polling_constants::{
    BACKOFF_JITTER_FACTOR, BACKOFF_MULTIPLY_FACTOR, INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME,
    INITIAL_BACKOFF_RETRY_TIME, INITIAL_BACKOFF_SHORT_RETRY_TIME, MAX_BACKOFF_TIME,
    MIN_BACKOFF_TIME,
};

/// Approximately `last_delay * BACKOFF_MULTIPLY_FACTOR +/- last_delay *
/// BACKOFF_JITTER_FACTOR`. `jitter_sign` must be -1 or 1 and determines whether
/// the jitter in the delay will be positive or negative.
fn get_delay_impl(last_delay: TimeDelta, jitter_sign: i32) -> TimeDelta {
    debug_assert!(jitter_sign == -1 || jitter_sign == 1);
    if last_delay >= MAX_BACKOFF_TIME {
        return MAX_BACKOFF_TIME;
    }
    let jitter = mul_f64(last_delay, f64::from(jitter_sign) * BACKOFF_JITTER_FACTOR);
    let backoff = max_delta(
        MIN_BACKOFF_TIME,
        mul_f64(last_delay, BACKOFF_MULTIPLY_FACTOR),
    ) + jitter;
    // Clamp backoff between 1 second and `MAX_BACKOFF_TIME`.
    max_delta(MIN_BACKOFF_TIME, min_delta(backoff, MAX_BACKOFF_TIME))
}

fn max_delta(a: TimeDelta, b: TimeDelta) -> TimeDelta {
    if a >= b {
        a
    } else {
        b
    }
}

fn min_delta(a: TimeDelta, b: TimeDelta) -> TimeDelta {
    if a <= b {
        a
    } else {
        b
    }
}

/// A component used to get time delays associated with exponential backoff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackoffDelayProvider {
    default_initial_backoff: TimeDelta,
    short_initial_backoff: TimeDelta,
}

impl BackoffDelayProvider {
    /// Factory function to create a standard BackoffDelayProvider.
    pub fn from_defaults() -> Self {
        Self::new(INITIAL_BACKOFF_RETRY_TIME, INITIAL_BACKOFF_SHORT_RETRY_TIME)
    }

    /// Like `from_defaults`, but causes sync to retry very quickly when it
    /// encounters an error before exponential backoff.
    ///
    /// Only use this if kSyncShortInitialRetryOverride was passed on the
    /// command line.
    pub fn with_short_initial_retry_override() -> Self {
        Self::new(
            INITIAL_BACKOFF_SHORT_RETRY_TIME,
            INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME,
        )
    }

    fn new(default_initial_backoff: TimeDelta, short_initial_backoff: TimeDelta) -> Self {
        Self {
            default_initial_backoff,
            short_initial_backoff,
        }
    }

    /// DDOS avoidance function. Calculates how long we should wait before
    /// trying again after a failed sync attempt, where the last delay was
    /// `last_delay`.
    pub fn get_delay(&self, last_delay: TimeDelta) -> TimeDelta {
        // Flip a coin to randomize backoff interval by +/- BACKOFF_JITTER_FACTOR.
        let jitter_sign = SystemRandom.int_in(0, 1) * 2 - 1;
        get_delay_impl(last_delay, jitter_sign)
    }

    /// Helper to calculate the initial value for exponential backoff.
    pub fn get_initial_delay(&self, state: &ModelNeutralState) -> TimeDelta {
        // A network error means no HTTP response was received. If the network is
        // unavailable, the next connection type or address change runs a canary
        // job. Otherwise retry in one second.
        if state.commit_result.type_() == SyncerErrorType::NetworkError
            || state.last_download_updates_result.type_() == SyncerErrorType::NetworkError
        {
            // A short delay on a network error should not increase traffic to
            // the server, but recovers from the network errors faster.
            return self.short_initial_backoff;
        }

        if state.last_get_key_failed {
            return self.default_initial_backoff;
        }

        // A MIGRATION_DONE on download updates means commit did not run. A
        // MIGRATION_DONE on commit means download updates succeeded. So only
        // SERVER_RETURN_MIGRATION_DONE needs checking, not the other errors that
        // need the long retry.
        if is_protocol_error(
            &state.last_download_updates_result,
            SyncProtocolErrorType::MigrationDone,
        ) || is_protocol_error(&state.commit_result, SyncProtocolErrorType::MigrationDone)
        {
            return INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME;
        }

        // A conflict means the latest updates should be downloaded so the
        // conflict can be seen and resolved locally. Running another sync cycle
        // does that, so there is no need to back off.
        if is_protocol_error(&state.commit_result, SyncProtocolErrorType::Conflict) {
            return INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME;
        }

        self.default_initial_backoff
    }

    /// Test-only variant that avoids randomness. `jitter_sign` must be -1 or 1.
    pub fn get_delay_for_testing(&self, last_delay: TimeDelta, jitter_sign: i32) -> TimeDelta {
        get_delay_impl(last_delay, jitter_sign)
    }
}

fn is_protocol_error(result: &SyncerError, error_type: SyncProtocolErrorType) -> bool {
    result.type_() == SyncerErrorType::ProtocolError
        && result.get_protocol_error_or_die() == error_type
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;
    use components_sync_s2::engine::sync_protocol_error::SyncProtocolErrorType;
    use components_sync_s2::engine::syncer_error::SyncerError;
    use components_sync_s3::engine::polling_constants::{
        INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME, INITIAL_BACKOFF_RETRY_TIME,
        INITIAL_BACKOFF_SHORT_RETRY_TIME, MAX_BACKOFF_TIME,
    };

    use super::*;

    const ERR_FAILED: i32 = -2;

    #[test]
    fn get_recommended_delay() {
        let delay = BackoffDelayProvider::from_defaults();
        assert_eq!(TimeDelta::from_secs(1), delay.get_delay(TimeDelta::ZERO));
        assert!(TimeDelta::from_secs(1) <= delay.get_delay(TimeDelta::from_secs(1)));
        assert!(TimeDelta::from_secs(50) <= delay.get_delay(TimeDelta::from_secs(50)));
        assert!(TimeDelta::from_secs(10) <= delay.get_delay(TimeDelta::from_secs(10)));
        assert_eq!(MAX_BACKOFF_TIME, delay.get_delay(MAX_BACKOFF_TIME));
        assert_eq!(
            MAX_BACKOFF_TIME,
            delay.get_delay(MAX_BACKOFF_TIME + TimeDelta::from_secs(1))
        );
    }

    #[test]
    fn get_initial_delay() {
        let delay = BackoffDelayProvider::from_defaults();
        let mut state = ModelNeutralState {
            last_get_key_failed: true,
            ..Default::default()
        };
        assert_eq!(INITIAL_BACKOFF_RETRY_TIME, delay.get_initial_delay(&state));
        state.last_get_key_failed = false;
        state.last_download_updates_result =
            SyncerError::protocol_error(SyncProtocolErrorType::MigrationDone);
        assert_eq!(
            INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
        state.last_download_updates_result = SyncerError::network_error(ERR_FAILED);
        assert_eq!(
            INITIAL_BACKOFF_SHORT_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
        state.last_download_updates_result =
            SyncerError::protocol_error(SyncProtocolErrorType::TransientError);
        assert_eq!(INITIAL_BACKOFF_RETRY_TIME, delay.get_initial_delay(&state));
        state.last_download_updates_result = SyncerError::protocol_violation_error();
        assert_eq!(INITIAL_BACKOFF_RETRY_TIME, delay.get_initial_delay(&state));
        state.last_download_updates_result = SyncerError::success();
        state.commit_result = SyncerError::protocol_error(SyncProtocolErrorType::MigrationDone);
        assert_eq!(
            INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
        state.commit_result = SyncerError::network_error(ERR_FAILED);
        assert_eq!(
            INITIAL_BACKOFF_SHORT_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
        state.commit_result = SyncerError::protocol_error(SyncProtocolErrorType::Conflict);
        assert_eq!(
            INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
    }

    #[test]
    fn get_initial_delay_with_override() {
        let delay = BackoffDelayProvider::with_short_initial_retry_override();
        let mut state = ModelNeutralState {
            last_get_key_failed: true,
            ..Default::default()
        };
        assert_eq!(
            INITIAL_BACKOFF_SHORT_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
        state.last_get_key_failed = false;
        state.last_download_updates_result =
            SyncerError::protocol_error(SyncProtocolErrorType::MigrationDone);
        assert_eq!(
            INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
        state.last_download_updates_result =
            SyncerError::protocol_error(SyncProtocolErrorType::TransientError);
        assert_eq!(
            INITIAL_BACKOFF_SHORT_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
        state.last_download_updates_result = SyncerError::protocol_violation_error();
        assert_eq!(
            INITIAL_BACKOFF_SHORT_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
        state.last_download_updates_result = SyncerError::success();
        state.commit_result = SyncerError::protocol_error(SyncProtocolErrorType::MigrationDone);
        assert_eq!(
            INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
        state.commit_result = SyncerError::protocol_error(SyncProtocolErrorType::Conflict);
        assert_eq!(
            INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME,
            delay.get_initial_delay(&state)
        );
    }

    /// This rules out accidents with the constants.
    #[test]
    fn get_exponentially_increasing_delay() {
        let delay_provider = BackoffDelayProvider::from_defaults();
        const { assert!(BACKOFF_MULTIPLY_FACTOR > 1.0) };
        // Even when the jitter is negative, the delay should grow.
        const { assert!(BACKOFF_JITTER_FACTOR < BACKOFF_MULTIPLY_FACTOR - 1.0) };

        let delay0 = TimeDelta::from_secs(1);
        let delay1_min = delay_provider.get_delay_for_testing(delay0, -1);
        let delay2_min = delay_provider.get_delay_for_testing(delay1_min, -1);
        let delay1_max = delay_provider.get_delay_for_testing(delay0, 1);
        let delay2_max = delay_provider.get_delay_for_testing(delay1_max, 1);
        assert!(delay1_min < delay1_max);
        assert!(delay2_min < delay2_max);
        // The minimum value should increase faster than linearly.
        assert!(delay1_min > delay0);
        assert!(delay2_min > delay1_min);
        assert!(delay2_min - delay1_min > delay1_min - delay0);
        // The maximum value should increase faster than linearly.
        assert!(delay1_max > delay0);
        assert!(delay2_max > delay1_max);
        assert!(delay2_max - delay1_max > delay1_max - delay0);
    }
}
