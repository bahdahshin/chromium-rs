// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/error_navigation_trigger.h`.

/// `content::ErrorNavigationTrigger`. The values count from 0 in C++ order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorNavigationTrigger {
    /// An unknown trigger caused navigation abort.
    Unknown = 0,
    /// Caused by the cancelation from the navigation throttle.
    NavigationThrottleCancel = 1,
    /// Caused by being blocked by the navigation throtle.
    NavigationThrottleBlock = 2,
    /// Caused by the redirect not allowed due to the security policy.
    RedirectNotAllowed = 3,
    /// Caused by the Credentialed subresource check blocked.
    CredentialedSubresourceBlocked = 4,
    /// Caused by the embedder-initiated navigation of FencedFrame being blocked.
    FencedFrameEmbedderInitiatedNavigation = 5,
    /// Caused by the permission policy of fenced frames being blocked.
    FencedFramesPermissionPolicyBlocked = 6,
    /// Caused by the content decoder data pipe creation failing.
    ContentDecoderDataPipeCreationFailed = 7,
    /// The response should not be rendered (e.g. a download).
    ShouldNotRenderResponse = 8,
    /// The embedder overrides/blocks the URL load.
    ShouldOverrideUrlLoading = 9,
    /// The render initiated cross process navigation is not allowed, and blocked
    /// the navigation.
    RenderInitiatedCrossProcessNavigationNotAllowed = 10,
    /// The render initiated navigation could not request the URL.
    RendererInitiatedCanNotRequestUrl = 11,
    /// The response rendered fallback content, due to e.g. Http errors.
    ShouldRenderFallbackContent = 12,
    /// The navigation client was disconnected.
    NavigationClientDisconnected = 13,
    /// The navigation failed due to silent errors caused by `net::ERR_ABORTED`.
    FailedWithSilentErrorOnNetAborted = 14,
    /// The navigation failed due to silent errors caused by the error page being
    /// suppressed due to custom handling of the error.
    FailedWithSilentErrorOnIgnore = 15,
    /// The navigation failed due to silent errors caused by <webview> guests
    /// suppressing the `net::ERR_BLOCKED_BY_CLIENT` error.
    FailedWithSilentErrorOnBlockedByClient = 16,
    /// The navigation of kObject failed.
    NavigationOfObjectFailed = 17,
    /// The navigation was same-document commit aborted by the renderer.
    SameDocumentCommitAborted = 18,
    /// The navigation was aborted because the `RenderFrameHost` was deleted
    /// before the navigation finished.
    CommittedOnPendingDeletion = 19,
}

/// `ErrorNavigationTrigger::kMaxValue`.
pub const MAX_VALUE: ErrorNavigationTrigger = ErrorNavigationTrigger::CommittedOnPendingDeletion;
