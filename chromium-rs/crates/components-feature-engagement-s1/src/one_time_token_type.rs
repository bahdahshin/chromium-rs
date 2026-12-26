// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! From `components/one_time_tokens/core/browser/one_time_token_type.h`.

/// `OneTimeTokenType`. The values are not to be changed or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OneTimeTokenType {
    SmsOtp = 0,
    Gmail = 1,
}

impl OneTimeTokenType {
    /// `OneTimeTokenType::kMaxValue`.
    pub const MAX_VALUE: OneTimeTokenType = OneTimeTokenType::Gmail;
}
