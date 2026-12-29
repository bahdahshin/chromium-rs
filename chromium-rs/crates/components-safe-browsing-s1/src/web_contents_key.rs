// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Key of a WebContents, used as a map key.
//!
//! Port of `components/safe_browsing/content/browser/web_contents_key.h` and `.cc`.

use content_public_s3::web_contents::WebContents;

/// An address that identifies a WebContents while it lives.
///
/// The C++ type is a `base::StrongAlias` over `std::uintptr_t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WebContentsKey(pub usize);

/// Returns the key of `web_contents`. A missing WebContents gives key 0, as a
/// null pointer does in C++.
pub fn get_web_contents_key<W: WebContents + ?Sized>(web_contents: Option<&W>) -> WebContentsKey {
    match web_contents {
        Some(web_contents) => {
            WebContentsKey(std::ptr::from_ref(web_contents).cast::<()>() as usize)
        }
        None => WebContentsKey(0),
    }
}
