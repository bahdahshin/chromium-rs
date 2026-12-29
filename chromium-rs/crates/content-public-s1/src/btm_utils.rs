// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/btm_utils.h`.

/// `content::BtmTriggeringAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtmTriggeringAction {
    None,
    Bounce,
}
