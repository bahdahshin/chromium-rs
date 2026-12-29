// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/base/account_consistency_method.h`.

/// How account consistency is enforced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AccountConsistencyMethod {
    /// No account consistency.
    Disabled = 0,
    /// Account management UI in the avatar bubble.
    Mirror = 1,
    /// Account management UI on Gaia webpages is enabled.
    Dice = 2,
}
