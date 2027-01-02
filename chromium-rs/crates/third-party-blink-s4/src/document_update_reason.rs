// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/metrics/document_update_reason.h`.

/// The reason why a document was updated, for metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentUpdateReason {
    Accessibility,
    BaseColor,
    BaseSelect,
    BeginMainFrame,
    Canvas,
    CanvasDrawElementImage,
    ComputedStyle,
    ContextMenu,
    DisplayLock,
    ViewTransition,
    DragImage,
    Editing,
    FindInPage,
    Focus,
    Focusgroup,
    Form,
    HitTest,
    Input,
    Inspector,
    IntersectionObservation,
    JavaScript,
    Overlay,
    PagePopup,
    Plugin,
    Popover,
    Prerender,
    Printing,
    Scroll,
    Selection,
    SizeChange,
    SpatialNavigation,
    SpellCheck,
    SmilAnimation,
    SvgImage,
    TapHighlight,
    Test,
    WebAnimation,
    Unknown,
}
