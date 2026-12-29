// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/timestamp_constants.h`.

use chromium_base::time::TimeDelta;

/// `media::kNoTimestamp`: `base::TimeDelta::Min()`.
pub const NO_TIMESTAMP: TimeDelta = TimeDelta::MIN;

/// `media::kInfiniteDuration`: `base::TimeDelta::Max()`.
pub const INFINITE_DURATION: TimeDelta = TimeDelta::MAX;
