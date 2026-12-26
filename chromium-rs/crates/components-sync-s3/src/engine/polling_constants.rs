// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/polling_constants.h`.

use chromium_base::time::TimeDelta;

/// `kBackoffMultiplyFactor`.
pub const BACKOFF_MULTIPLY_FACTOR: f64 = 2.0;
/// `kBackoffJitterFactor`.
pub const BACKOFF_JITTER_FACTOR: f64 = 0.5;
/// `kDefaultPollInterval`.
pub const DEFAULT_POLL_INTERVAL: TimeDelta = TimeDelta::from_hours(8);
/// `kMinBackoffTime`.
pub const MIN_BACKOFF_TIME: TimeDelta = TimeDelta::from_secs(1);
/// `kMaxBackoffTime`.
pub const MAX_BACKOFF_TIME: TimeDelta = TimeDelta::from_minutes(10);
/// `kInitialBackoffRetryTime`.
pub const INITIAL_BACKOFF_RETRY_TIME: TimeDelta = TimeDelta::from_secs(30);
/// `kInitialBackoffShortRetryTime`.
pub const INITIAL_BACKOFF_SHORT_RETRY_TIME: TimeDelta = TimeDelta::from_secs(1);
/// `kInitialBackoffImmediateRetryTime`.
pub const INITIAL_BACKOFF_IMMEDIATE_RETRY_TIME: TimeDelta = TimeDelta::ZERO;
