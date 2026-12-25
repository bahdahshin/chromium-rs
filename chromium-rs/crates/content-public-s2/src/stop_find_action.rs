// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/common/stop_find_action.h`: what to do with the find
//! selection when a find ends.
//!
//! The C++ values are the numbers of `blink::mojom::StopFindAction`, which is
//! defined in `third_party/blink/public/mojom/frame/find_in_page.mojom` in
//! that order from 0. `chromium-mojom` has no Rust version of that enum, so
//! the numbers are written out here. The mojom defines no `kMaxValue`, so the
//! C++ `kMaxValue` is the last value.

/// `StopFindAction`: clear the find selection.
pub const STOP_FIND_ACTION_CLEAR_SELECTION: i32 = 0;
/// `StopFindAction`: keep the find selection.
pub const STOP_FIND_ACTION_KEEP_SELECTION: i32 = 1;
/// `StopFindAction`: activate the find selection.
pub const STOP_FIND_ACTION_ACTIVATE_SELECTION: i32 = 2;
/// `STOP_FIND_ACTION_LAST`: the largest value.
pub const STOP_FIND_ACTION_LAST: i32 = 2;
