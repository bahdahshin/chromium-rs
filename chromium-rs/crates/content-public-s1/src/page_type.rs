// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/page_type.h`.

/// `content::PageType`. The C++ names are `PAGE_TYPE_NORMAL` and
/// `PAGE_TYPE_ERROR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageType {
    PageTypeNormal = 0,
    PageTypeError = 1,
}
