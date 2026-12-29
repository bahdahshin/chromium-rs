// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/prefs/fresnel_pref_names.{h,cc}`.

/// `kDeviceActiveLastKnown1DayActivePingTimestamp`.
pub const DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP: &str =
    "device_active.last_known_daily_ping_timestamp";
/// `kDeviceActiveLastKnown28DayActivePingTimestamp`.
pub const DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP: &str =
    "device_active.last_known_28day_active_ping_timestamp";
/// `kDeviceActiveChurnCohortMonthlyPingTimestamp`.
pub const DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP: &str =
    "device_active.last_known_churn_cohort_monthly_ping_timestamp";
/// `kDeviceActiveChurnObservationMonthlyPingTimestamp`.
pub const DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP: &str =
    "device_active.last_known_churn_observation_monthly_ping_timestamp";
/// `kDeviceActiveLastKnownChurnActiveStatus`.
pub const DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS: &str =
    "device_active.last_known_churn_active_status";
/// `kDeviceActiveLastKnownIsActiveCurrentPeriodMinus0`.
pub const DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0: &str =
    "device_active.last_known_is_active_current_period_minus_0";
/// `kDeviceActiveLastKnownIsActiveCurrentPeriodMinus1`.
pub const DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1: &str =
    "device_active.last_known_is_active_current_period_minus_1";
/// `kDeviceActiveLastKnownIsActiveCurrentPeriodMinus2`.
pub const DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2: &str =
    "device_active.last_known_is_active_current_period_minus_2";
/// `kDeviceActive28DayActivePingCache`.
pub const DEVICE_ACTIVE_28DAY_ACTIVE_PING_CACHE: &str = "device_active.28day_active_ping_cache";
