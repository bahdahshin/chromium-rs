// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/common/isolated_world_ids.h`: the IDs of isolated worlds.

/// `ISOLATED_WORLD_ID_GLOBAL`: the main world.
pub const ISOLATED_WORLD_ID_GLOBAL: i32 = 0;
/// `ISOLATED_WORLD_ID_CONTENT_END`: the first ID that embedders may use.
pub const ISOLATED_WORLD_ID_CONTENT_END: i32 = 1;
/// `ISOLATED_WORLD_ID_MAX`: the largest ID that embedders may use.
pub const ISOLATED_WORLD_ID_MAX: i32 = ISOLATED_WORLD_ID_CONTENT_END + 10;
