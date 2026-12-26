// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/cryptohome/constants.h`.

use chromium_base::time::TimeDelta;

/// By default Authsession is valid for 300 seconds after becoming authenticated.
pub const AUTHSESSION_INITIAL_LIFETIME: TimeDelta = TimeDelta::from_minutes(5);

/// When extending Authsession lifetime, we ask to extend it by 60 seconds.
pub const AUTHSESSION_EXTENSION_PERIOD: TimeDelta = TimeDelta::from_minutes(1);

/// Chrome would request Authsession lifetime extension when there is less than
/// 15 seconds remaining.
pub const AUTHSESSION_EXTEND_THRESHOLD: TimeDelta = TimeDelta::from_secs(15);
