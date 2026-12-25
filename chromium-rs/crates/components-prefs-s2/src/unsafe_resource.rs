// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/security_interstitials/core/unsafe_resource.h` and `.cc`.
//!
//! `UnsafeResource` is generic over the threat metadata `M`, since
//! `safe_browsing::ThreatMetadata` is not in a crate yet. The `WebState` of
//! iOS is an opaque `Weak<dyn Any>`.
//!
//! `DispatchCallback` takes `runs_in_callback_sequence`: whether the caller is
//! running on `callback_sequence`. `TaskQueue` does not expose its identity, so
//! the caller says it. C++ asks `RunsTasksInCurrentSequence()`.

use std::any::Any;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_proto::components::safe_browsing::core::common::proto::realtimeapi::RTLookupResponse;
use url_s2::gurl::GURL;

use crate::threat_enums::{SbThreatType, ThreatSource, ThreatSubtype};
use crate::unsafe_resource_locator::UnsafeResourceLocator;

/// `UnsafeResource::UrlCheckResult`: the answer to a URL check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UrlCheckResult {
    /// Whether it is OK to proceed with loading the URL.
    pub proceed: bool,
    /// Whether the interstitial was shown as a direct result of the navigation
    /// to the URL. Only used to control the error code returned in
    /// `BrowserUrlLoaderThrottle`.
    pub showed_interstitial: bool,
    /// Whether `LoadPostCommitErrorPage` should be called but was skipped,
    /// because the main page load is pending. Only consumed by
    /// `AsyncCheckTracker`.
    pub has_post_commit_interstitial_skipped: bool,
}

impl UrlCheckResult {
    /// `UnsafeResource::UrlCheckResult::UrlCheckResult`.
    ///
    /// # Panics
    ///
    /// Panics if the post commit interstitial was skipped and `proceed` is
    /// set: the C++ `CHECK` says that a skipped interstitial must not proceed.
    pub fn new(
        proceed: bool,
        showed_interstitial: bool,
        has_post_commit_interstitial_skipped: bool,
    ) -> Self {
        assert!(
            !has_post_commit_interstitial_skipped || !proceed,
            "If post commit interstitial is skipped, proceed must be false."
        );
        Self {
            proceed,
            showed_interstitial,
            has_post_commit_interstitial_skipped,
        }
    }
}

/// `UnsafeResource::UrlCheckCallback`.
pub type UrlCheckCallback = Rc<dyn Fn(UrlCheckResult)>;

/// `security_interstitials::UnsafeResource`: the data that passes between the
/// IO and the UI thread for the Safe Browsing blocking page.
#[derive(Clone)]
pub struct UnsafeResource<M> {
    pub url: GURL,
    pub original_url: GURL,
    pub navigation_url: GURL,
    pub referrer_url: GURL,
    pub redirect_urls: Vec<GURL>,
    pub threat_type: SbThreatType,
    pub threat_subtype: ThreatSubtype,
    pub threat_metadata: M,
    pub rt_lookup_response: RTLookupResponse,
    /// Called back on `callback_sequence` with the [`UrlCheckResult`]. Setting
    /// it is optional for the creator.
    pub callback: Option<UrlCheckCallback>,
    pub callback_sequence: Option<TaskQueue>,
    pub rfh_locator: UnsafeResourceLocator,
    pub navigation_id: Option<i64>,
    /// The web state. Only iOS uses it.
    pub weak_web_state: Option<Weak<dyn Any>>,
    pub threat_source: ThreatSource,
    /// Set only when `threat_type` is a password reuse.
    pub token: String,
    /// Whether this resource comes from a check that does not delay the
    /// navigation.
    pub is_async_check: bool,
    /// Set only when `threat_source` is `ClientSideDetection`. Whether the
    /// warning was triggered by a notification permission prompt.
    pub is_from_notification_permission_prompt: Option<bool>,
}

impl<M: Default> Default for UnsafeResource<M> {
    /// `UnsafeResource::UnsafeResource()`.
    fn default() -> Self {
        Self {
            url: GURL::default(),
            original_url: GURL::default(),
            navigation_url: GURL::default(),
            referrer_url: GURL::default(),
            redirect_urls: Vec::new(),
            threat_type: SbThreatType::Safe,
            threat_subtype: ThreatSubtype::Unknown,
            threat_metadata: M::default(),
            rt_lookup_response: RTLookupResponse::default(),
            callback: None,
            callback_sequence: None,
            rfh_locator: UnsafeResourceLocator::default(),
            navigation_id: None,
            weak_web_state: None,
            threat_source: ThreatSource::Unknown,
            token: String::new(),
            is_async_check: false,
            is_from_notification_permission_prompt: None,
        }
    }
}

impl<M> UnsafeResource<M> {
    /// `UnsafeResource::IsMainPageLoadPendingWithSyncCheck`: whether a main
    /// frame hit for this threat blocks the navigation while it is pending.
    /// Note that a main frame hit may not block, for example when client side
    /// detection runs after the load has committed.
    pub fn is_main_page_load_pending_with_sync_check(
        threat_type: SbThreatType,
        threat_source: ThreatSource,
    ) -> bool {
        // GLIC counter abuse warnings come after the main frame navigation has
        // committed, so the page load is never pending for them.
        if threat_source == ThreatSource::GlicCounterAbuse {
            return false;
        }
        match threat_type {
            // Billing blocklist checks are pending, but CLAMS (CSD) billing
            // checks happen after the page has finished loading.
            SbThreatType::Billing => threat_source != ThreatSource::ClientSideDetection,
            // Client-side detection never blocks the main frame load. Ad
            // sampling happens in the background. Password reuse warnings,
            // and suspicious site warnings, come after the page has loaded.
            SbThreatType::UrlClientSidePhishing
            | SbThreatType::AdSample
            | SbThreatType::SavedPasswordReuse
            | SbThreatType::SignedInSyncPasswordReuse
            | SbThreatType::SignedInNonSyncPasswordReuse
            | SbThreatType::EnterprisePasswordReuse
            | SbThreatType::SuspiciousSite
            | SbThreatType::WarnableSuspiciousSite => false,
            _ => true,
        }
    }

    /// `UnsafeResource::DispatchCallback`: calls `callback` with the result. If
    /// the caller is not on `callback_sequence`, the call is posted to it.
    /// Does nothing if there is no callback.
    ///
    /// `runs_in_callback_sequence` says whether the caller runs on
    /// `callback_sequence`. Then the callback runs now, else it is posted.
    pub fn dispatch_callback(
        &self,
        runs_in_callback_sequence: bool,
        proceed: bool,
        showed_interstitial: bool,
        has_post_commit_interstitial_skipped: bool,
    ) {
        let Some(callback) = self.callback.clone() else {
            return;
        };
        let Some(sequence) = self.callback_sequence.as_ref() else {
            debug_assert!(false, "callback_sequence is required with a callback");
            return;
        };
        let result = UrlCheckResult::new(
            proceed,
            showed_interstitial,
            has_post_commit_interstitial_skipped,
        );
        if runs_in_callback_sequence {
            callback(result);
        } else {
            sequence.post(move || callback(result));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Clone, Default)]
    struct NoMetadata;

    #[test]
    fn default_is_safe_and_not_async() {
        let resource = UnsafeResource::<NoMetadata>::default();
        assert_eq!(SbThreatType::Safe, resource.threat_type);
        assert_eq!(ThreatSubtype::Unknown, resource.threat_subtype);
        assert_eq!(ThreatSource::Unknown, resource.threat_source);
        assert!(!resource.is_async_check);
        assert!(resource.callback.is_none());
        assert!(resource.is_from_notification_permission_prompt.is_none());
    }

    #[test]
    fn url_check_result_allows_a_skipped_interstitial_only_without_proceed() {
        let result = UrlCheckResult::new(false, true, true);
        assert!(result.has_post_commit_interstitial_skipped);
        assert!(!result.proceed);
    }

    #[test]
    #[should_panic(expected = "proceed must be false")]
    fn url_check_result_panics_when_skipped_and_proceed() {
        let _ = UrlCheckResult::new(true, false, true);
    }

    #[test]
    fn main_page_pending_follows_the_threat_type() {
        let pending = UnsafeResource::<NoMetadata>::is_main_page_load_pending_with_sync_check;
        assert!(pending(SbThreatType::UrlPhishing, ThreatSource::LocalPver4));
        assert!(!pending(SbThreatType::AdSample, ThreatSource::LocalPver4));
        assert!(!pending(SbThreatType::Safe, ThreatSource::GlicCounterAbuse));
        assert!(pending(SbThreatType::Billing, ThreatSource::LocalPver4));
        assert!(!pending(
            SbThreatType::Billing,
            ThreatSource::ClientSideDetection
        ));
        assert!(!pending(
            SbThreatType::WarnableSuspiciousSite,
            ThreatSource::LocalPver4
        ));
    }

    #[test]
    fn dispatch_without_callback_does_nothing() {
        let resource = UnsafeResource::<NoMetadata>::default();
        resource.dispatch_callback(true, true, false, false);
    }

    #[test]
    fn dispatch_on_the_same_sequence_runs_the_callback_now() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let resource = UnsafeResource::<NoMetadata> {
            callback: Some(Rc::new(move |result| log.borrow_mut().push(result))),
            callback_sequence: Some(TaskQueue::default()),
            ..Default::default()
        };
        resource.dispatch_callback(true, true, false, false);
        assert_eq!(
            vec![UrlCheckResult::new(true, false, false)],
            *seen.borrow()
        );
    }

    #[test]
    fn dispatch_from_another_sequence_posts_the_callback() {
        let seen = Rc::new(RefCell::new(0));
        let log = seen.clone();
        let queue = TaskQueue::default();
        let resource = UnsafeResource::<NoMetadata> {
            callback: Some(Rc::new(move |_| *log.borrow_mut() += 1)),
            callback_sequence: Some(queue.clone()),
            ..Default::default()
        };
        resource.dispatch_callback(false, false, true, false);
        assert_eq!(0, *seen.borrow());
        queue.run_until_idle();
        assert_eq!(1, *seen.borrow());
    }
}
