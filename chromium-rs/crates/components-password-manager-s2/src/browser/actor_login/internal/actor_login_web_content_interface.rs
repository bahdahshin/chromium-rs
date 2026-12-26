// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_web_content_interface.h`.
//!
//! The class is an interface, so this is a trait that the caller implements.

/// `ActorLoginWebContentInterface`: told about the page and the context that an
/// actor login runs in.
pub trait ActorLoginWebContentInterface {
    /// `OnPrimaryPageChanged()`: called when the active page navigates.
    fn on_primary_page_changed(&mut self);

    /// `OnContextDestroyed()`: called when the context or the hosting
    /// environment is being destroyed.
    fn on_context_destroyed(&mut self);
}
