// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `core/loader/frame_loader_types.h`: enums of the frame loader.

/// `ShouldSendReferrer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShouldSendReferrer {
    MaybeSendReferrer,
    NeverSendReferrer,
}

/// `LoadStartType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadStartType {
    NavigationToDifferentDocument,
    NavigationWithinSameDocument,
}

/// `SavePreviousDocumentResources`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavePreviousDocumentResources {
    Never,
    UntilOnDOMContentLoaded,
    UntilOnLoad,
}

/// `ClientNavigationReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientNavigationReason {
    FormSubmissionGet,
    FormSubmissionPost,
    AnchorClick,
    HttpHeaderRefresh,
    FrameNavigation,
    InitialFrameNavigation,
    MetaTagRefresh,
    PageBlock,
    Reload,
    None,
}

/// `CancelNavigationReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelNavigationReason {
    /// The navigation was dropped, e.g. due to a 204, 205, or
    /// Content-Disposition: attachment.
    Dropped,
    /// Navigate event is fired.
    NavigateEvent,
    /// New navigation is starting (e.g. form submission).
    NewNavigation,
    /// Anything else (including error cases that don't drop the navigation).
    Other,
}

/// `UserNavigationInvolvement`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserNavigationInvolvement {
    /// Triggered by interaction with browser UI, i.e. back/forward buttons.
    BrowserUI,
    /// Triggered by interaction with Renderer with trusted input that triggered
    /// default actions, i.e. link click.
    Activation,
    /// Triggered without direct user involvement, i.e. script.
    None,
}

/// `CommitReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitReason {
    /// Committing initial empty document.
    Initialization,
    /// Committing navigation as a result of javascript URL execution.
    JavascriptUrl,
    /// Committing a replacement document from XSLT.
    XSLT,
    /// Committing a replacement empty document as a result of a discard
    /// operation.
    Discard,
    /// All other navigations.
    Regular,
}
