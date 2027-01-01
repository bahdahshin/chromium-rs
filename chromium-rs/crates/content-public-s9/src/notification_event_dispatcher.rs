// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/notification_event_dispatcher.h`.
//!
//! The dispatcher is an interface. Its singleton is set up by the embedder, so
//! there is no `GetInstance` here. Every callback runs once, when the event has
//! been dispatched.

use content_public_s7::stand_ins::BrowserContextRef;
use url_s2::gurl::GURL;

use crate::persistent_notification_status::PersistentNotificationStatus;

/// `content::NotificationEventDispatcher`.
pub trait NotificationEventDispatcher {
    fn dispatch_notification_click_event(
        &mut self,
        browser_context: &dyn BrowserContextRef,
        notification_id: &str,
        origin: &GURL,
        action_index: Option<i32>,
        reply: Option<&[u16]>,
        dispatch_complete_callback: Box<dyn FnOnce(PersistentNotificationStatus)>,
    );

    fn dispatch_notification_close_event(
        &mut self,
        browser_context: &dyn BrowserContextRef,
        notification_id: &str,
        origin: &GURL,
        by_user: bool,
        dispatch_complete_callback: Box<dyn FnOnce(PersistentNotificationStatus)>,
    );

    fn dispatch_non_persistent_show_event(&mut self, notification_id: &str);

    /// `callback` receives whether the click was handled.
    fn dispatch_non_persistent_click_event(
        &mut self,
        notification_id: &str,
        callback: Box<dyn FnOnce(bool)>,
    );

    fn dispatch_non_persistent_close_event(
        &mut self,
        notification_id: &str,
        completed_closure: Box<dyn FnOnce()>,
    );
}
