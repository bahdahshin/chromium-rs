// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/invalidate_type.h`: which parts of a tab changed.

/// `content::InvalidateTypes`: bits for the parts of a tab that changed.
pub type InvalidateTypes = u32;

/// `INVALIDATE_TYPE_URL`: the URL has changed.
pub const INVALIDATE_TYPE_URL: InvalidateTypes = 1 << 0;
/// `INVALIDATE_TYPE_TAB`: the favicon, app icon, or crashed state changed.
pub const INVALIDATE_TYPE_TAB: InvalidateTypes = 1 << 1;
/// `INVALIDATE_TYPE_LOAD`: the loading state has changed.
pub const INVALIDATE_TYPE_LOAD: InvalidateTypes = 1 << 2;
/// `INVALIDATE_TYPE_TITLE`: the title changed.
pub const INVALIDATE_TYPE_TITLE: InvalidateTypes = 1 << 3;
/// `INVALIDATE_TYPE_AUDIO`: the tab became audible or silent.
pub const INVALIDATE_TYPE_AUDIO: InvalidateTypes = 1 << 4;
/// `INVALIDATE_TYPE_ICON`: the favicon became available after a load.
pub const INVALIDATE_TYPE_ICON: InvalidateTypes = 1 << 5;
/// `INVALIDATE_TYPE_ALL`: all of the bits above.
pub const INVALIDATE_TYPE_ALL: InvalidateTypes = (1 << 6) - 1;
