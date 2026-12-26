// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Device reauthentication enums, from
//! `components/device_reauth/device_reauth_metrics_util.h`. Their values are
//! persisted to logs, so they must not be renumbered.

/// `DeviceAuthSource`: the place where the reauthentication was requested from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeviceAuthSource {
    PasswordManager = 0,
    Autofill = 1,
    Incognito = 2,
    DeviceLockPage = 3,
    SettingsBatchUpload = 4,
    BookmarkBatchUpload = 5,
    PasswordsCsvDownload = 6,
}

impl DeviceAuthSource {
    /// `DeviceAuthSource::kMaxValue`.
    pub const MAX_VALUE: DeviceAuthSource = DeviceAuthSource::PasswordsCsvDownload;
}

/// `ReauthResult`: the result of a device reauthentication attempt. It must stay
/// in sync with "DeviceReauth.ReauthResult" in enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReauthResult {
    Success = 0,
    Failure = 1,
    Skipped = 2,
}

impl ReauthResult {
    /// `ReauthResult::kMaxValue`.
    pub const MAX_VALUE: ReauthResult = ReauthResult::Skipped;
}
