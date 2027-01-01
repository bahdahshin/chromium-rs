// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/ash/login/login_screen_extension_ui/create_options.h`
//! and `.cc`.

use url_s2::gurl::GURL;

/// `ash::login_screen_extension_ui::CreateOptions`.
pub struct CreateOptions {
    pub extension_name: String,
    pub content_url: GURL,
    pub can_be_closed_by_user: bool,
    /// `close_callback`: a null `OnceClosure` is `None`.
    pub close_callback: Option<Box<dyn FnOnce()>>,
}

impl CreateOptions {
    /// `CreateOptions(extension_name, content_url, can_be_closed_by_user,
    /// close_callback)`.
    pub fn new(
        extension_name: String,
        content_url: GURL,
        can_be_closed_by_user: bool,
        close_callback: Option<Box<dyn FnOnce()>>,
    ) -> Self {
        Self {
            extension_name,
            content_url,
            can_be_closed_by_user,
            close_callback,
        }
    }
}
