// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_insert/quick_insert_web_paste_target.{h,cc}`.

use url_s2::gurl::GURL;

/// `ash::QuickInsertWebPasteTarget`: a web page that can receive a paste.
pub struct QuickInsertWebPasteTarget {
    /// The last committed URL of the `content::WebContents`.
    pub url: GURL,
    /// Call this to paste the current clipboard contents into the
    /// `content::WebContents` associated with this struct.
    pub do_paste: Box<dyn FnOnce()>,
}

impl QuickInsertWebPasteTarget {
    /// Creates a target for `url` that pastes with `do_paste`.
    pub fn new(url: GURL, do_paste: Box<dyn FnOnce()>) -> Self {
        Self { url, do_paste }
    }
}
