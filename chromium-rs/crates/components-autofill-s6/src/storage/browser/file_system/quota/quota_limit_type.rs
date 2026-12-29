// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/quota/quota_limit_type.h`.

/// `QuotaLimitType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuotaLimitType {
    #[default]
    Unknown,
    Limited,
    Unlimited,
}
