// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `core/view_transition/view_transition_skip_reason.h` and `.cc`.

/// Reasons why a view transition is skipped/aborted. These values are
/// persisted to logs. Entries should not be renumbered and numeric values
/// should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ViewTransitionSkipReason {
    /// Expected skip during normal transition lifecycle or replacement.
    Expected = 0,
    /// Script explicitly called viewTransition.skipTransition().
    UserSkipped = 1,
    /// A new view transition was started while an existing transition was
    /// active.
    NewTransitionStarted = 2,
    /// The document became hidden (e.g. tab switched or window minimized).
    DocumentHidden = 3,
    /// The document is not attached to an active frame view.
    NoView = 4,
    /// The update callback timed out before resolving.
    Timeout = 5,
    /// An element participating in the transition has an unsupported layout or
    /// style (e.g., display: contents).
    UnsupportedCapture = 6,
    /// Failed to capture snapshot resource IDs or browser controls snapshot.
    CaptureFailed = 7,
    /// Failed to start animation or setup renderer animation structures.
    StartFailed = 8,
    /// The snapshot root (viewport) changed size between capture and animate
    /// phases.
    SnapshotRootChangedSize = 9,
    /// The execution context or document was destroyed or navigated away.
    ContextDestroyed = 10,
    /// Premature compositor frame commit occurred before snapshotting completed.
    CompositorCommit = 11,
    /// Cross-document or page navigation was aborted.
    NavigationAborted = 12,
    /// Cross-document @view-transition opt-in feature is disabled or missing.
    OptInDisabled = 13,
    /// The incoming page has already completed its initial reveal before
    /// transition started.
    PageAlreadyRevealed = 14,
    /// Scope element has incompatible style changes during transition
    /// lifecycle.
    IncompatibleStyle = 15,
    /// Post-prepaint layout check failed (unexpected style or layout mutation
    /// during snapshotting).
    PostPrePaintFailed = 16,
    /// Multiple elements shared the same view-transition-name.
    DuplicateTag = 17,
    /// A cross-document navigation transition is already active, blocking
    /// script transitions.
    NavigationTransitionActive = 18,
}

/// `kMaxValue`: the last entry of `ViewTransitionSkipReason`.
pub const MAX_VALUE: ViewTransitionSkipReason =
    ViewTransitionSkipReason::NavigationTransitionActive;

/// `SkipReasonToString`: the text that is logged for a reason. `Expected`
/// gives the empty string.
pub fn skip_reason_to_string(reason: ViewTransitionSkipReason) -> &'static str {
    match reason {
        ViewTransitionSkipReason::Expected => "",
        ViewTransitionSkipReason::UserSkipped => "skipTransition() called",
        ViewTransitionSkipReason::NewTransitionStarted => "New ViewTransition started",
        ViewTransitionSkipReason::DocumentHidden => "Document hidden",
        ViewTransitionSkipReason::NoView => "Document attached view missing",
        ViewTransitionSkipReason::Timeout => "DOM update timed out",
        ViewTransitionSkipReason::UnsupportedCapture => "Unsupported layout or style",
        ViewTransitionSkipReason::CaptureFailed => "Snapshot capture failed",
        ViewTransitionSkipReason::StartFailed => "Animation start failed",
        ViewTransitionSkipReason::SnapshotRootChangedSize => "Viewport size changed",
        ViewTransitionSkipReason::ContextDestroyed => "Document destroyed",
        ViewTransitionSkipReason::CompositorCommit => "Premature compositor commit",
        ViewTransitionSkipReason::NavigationAborted => "Navigation aborted",
        ViewTransitionSkipReason::OptInDisabled => "ViewTransition opt-in disabled",
        ViewTransitionSkipReason::PageAlreadyRevealed => "Page already revealed",
        ViewTransitionSkipReason::IncompatibleStyle => "Incompatible style on scope element",
        ViewTransitionSkipReason::PostPrePaintFailed => "Prepaint layout check failed",
        ViewTransitionSkipReason::DuplicateTag => "Duplicate view-transition-name",
        ViewTransitionSkipReason::NavigationTransitionActive => "Navigation transition active",
    }
}
