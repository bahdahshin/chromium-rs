// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/strike_database/strike_data.proto`: the stored value of one
//! strike entry. Proto2 optional fields without a value read as 0.

/// `strike_database::StrikeData`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StrikeData {
    /// Total number of strikes thus far.
    pub num_strikes: i32,
    /// Microseconds since the Windows epoch, when a strike was last added or
    /// removed for this entry. Can be used to expire strikes later.
    pub last_update_timestamp: i64,
}
