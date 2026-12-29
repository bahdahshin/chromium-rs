// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/allow_service_worker_result.{h,cc}`.

/// `content::AllowServiceWorkerResult`: whether a service worker may run, and
/// which policy blocked it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AllowServiceWorkerResult {
    allowed: bool,
    javascript_blocked_by_policy: bool,
    cookies_blocked_by_policy: bool,
}

impl AllowServiceWorkerResult {
    /// `AllowServiceWorkerResult::Yes`.
    pub const fn yes() -> Self {
        Self::new(true, false, false)
    }

    /// `AllowServiceWorkerResult::No`.
    pub const fn no() -> Self {
        Self::new(false, false, false)
    }

    /// `AllowServiceWorkerResult::FromPolicy`: allowed only when neither
    /// policy blocks.
    pub const fn from_policy(
        javascript_blocked_by_policy: bool,
        cookies_blocked_by_policy: bool,
    ) -> Self {
        Self::new(
            !javascript_blocked_by_policy && !cookies_blocked_by_policy,
            javascript_blocked_by_policy,
            cookies_blocked_by_policy,
        )
    }

    const fn new(
        allowed: bool,
        javascript_blocked_by_policy: bool,
        cookies_blocked_by_policy: bool,
    ) -> Self {
        AllowServiceWorkerResult {
            allowed,
            javascript_blocked_by_policy,
            cookies_blocked_by_policy,
        }
    }

    /// `operator bool`: whether the service worker may run.
    pub const fn allowed(&self) -> bool {
        self.allowed
    }

    /// `javascript_blocked_by_policy`.
    pub const fn javascript_blocked_by_policy(&self) -> bool {
        self.javascript_blocked_by_policy
    }

    /// `cookies_blocked_by_policy`.
    pub const fn cookies_blocked_by_policy(&self) -> bool {
        self.cookies_blocked_by_policy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yes_and_no() {
        assert!(AllowServiceWorkerResult::yes().allowed());
        assert!(!AllowServiceWorkerResult::no().allowed());
        assert!(!AllowServiceWorkerResult::yes().javascript_blocked_by_policy());
        assert!(!AllowServiceWorkerResult::no().cookies_blocked_by_policy());
    }

    #[test]
    fn from_policy_blocks_when_either_is_blocked() {
        let none = AllowServiceWorkerResult::from_policy(false, false);
        assert_eq!(none, AllowServiceWorkerResult::yes());

        let js = AllowServiceWorkerResult::from_policy(true, false);
        assert!(!js.allowed());
        assert!(js.javascript_blocked_by_policy());
        assert!(!js.cookies_blocked_by_policy());

        let cookies = AllowServiceWorkerResult::from_policy(false, true);
        assert!(!cookies.allowed());
        assert!(cookies.cookies_blocked_by_policy());

        let both = AllowServiceWorkerResult::from_policy(true, true);
        assert!(!both.allowed());
        assert!(both.javascript_blocked_by_policy() && both.cookies_blocked_by_policy());
    }
}
