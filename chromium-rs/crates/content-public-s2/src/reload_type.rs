// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/reload_type.h`.

/// `content::ReloadType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ReloadType {
    #[default]
    NONE,
    NORMAL,
    BYPASSING_CACHE,
}
