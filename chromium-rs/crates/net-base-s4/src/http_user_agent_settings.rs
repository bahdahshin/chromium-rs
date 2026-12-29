// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/http_user_agent_settings.h`.

/// Supplies the `Accept-Language` and `User-Agent` header values.
///
/// The implementation lives elsewhere, so this is a trait.
pub trait HttpUserAgentSettings {
    /// Gets the value of the `Accept-Language` header field.
    fn get_accept_language(&self) -> String;

    /// Gets the User-Agent string.
    fn get_user_agent(&self) -> String;
}
