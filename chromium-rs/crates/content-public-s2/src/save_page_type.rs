// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/save_page_type.h`.

/// `content::SavePageType`: the format used when saving a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SavePageType {
    /// `SAVE_PAGE_TYPE_UNKNOWN`.
    UNKNOWN = -1,
    /// `SAVE_PAGE_TYPE_AS_ONLY_HTML`.
    AS_ONLY_HTML = 0,
    /// `SAVE_PAGE_TYPE_AS_COMPLETE_HTML`.
    AS_COMPLETE_HTML = 1,
    /// `SAVE_PAGE_TYPE_AS_MHTML`.
    AS_MHTML = 2,
}

/// `SAVE_PAGE_TYPE_MAX`: the number of values, which is not a page type.
pub const SAVE_PAGE_TYPE_MAX: i32 = 3;
