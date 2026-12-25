// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/navigation_throttle_registry.h`: the object that
//! holds the throttles of one navigation.

use crate::navigation_handle::NavigationHandle;
use crate::navigation_throttle::{NavigationThrottle, ThrottleCheckResult};

/// `content::NavigationThrottleRegistry`. The implementation is in the
/// browser, which is not in this slice.
///
/// The two `_navigation_throttle` methods are the part of C++ that reaches the
/// `NavigationRequest` through the handle. They are called by
/// [`crate::navigation_throttle::resume`] and
/// [`crate::navigation_throttle::cancel_deferred_navigation`] when the throttle
/// has no test callback.
pub trait NavigationThrottleRegistry {
    /// `GetNavigationHandle()`.
    fn get_navigation_handle(&self) -> &dyn NavigationHandle;

    /// `AddThrottle()`: adds a throttle to the navigation.
    fn add_throttle(&mut self, navigation_throttle: Box<dyn NavigationThrottle>);

    /// `HasThrottle()`: whether a throttle with the name `name` is added.
    fn has_throttle(&self, name: &str) -> bool;

    /// `EraseThrottleForTesting()`: removes the throttle with the name `name`,
    /// and returns whether one was removed.
    fn erase_throttle_for_testing(&mut self, name: &str) -> bool;

    /// `NavigationRequest::From(...)->Resume(throttle)`.
    fn resume_navigation_throttle(&self, throttle: &dyn NavigationThrottle);

    /// `NavigationRequest::From(...)->CancelDeferredNavigation(throttle, result)`.
    fn cancel_deferred_navigation_throttle(
        &self,
        throttle: &dyn NavigationThrottle,
        result: ThrottleCheckResult,
    );
}
