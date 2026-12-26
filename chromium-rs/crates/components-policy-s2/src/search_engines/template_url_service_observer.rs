// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/search_engines/template_url_service_observer.h`.

/// `TemplateURLServiceObserver`.
pub trait TemplateUrlServiceObserver {
    /// Notification that the template URL model has changed in some way.
    fn on_template_url_service_changed(&self);

    /// Notification that the template URL service is shutting down. Observers
    /// that might outlive the service can use this to clear out any raw
    /// pointers to the service.
    fn on_template_url_service_shutting_down(&self) {}
}
