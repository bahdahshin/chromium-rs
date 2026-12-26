// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/frame_type.h`: the kind of a frame.

/// `content::FrameType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FrameType {
    /// A subframe of a page.
    kSubframe,
    /// The main frame of the primary page.
    kPrimaryMainFrame,
    /// The main frame of a prerendered page.
    kPrerenderMainFrame,
    /// The main frame of a guest (browser plugin) page.
    kGuestMainFrame,
    /// The main frame of a persistent widget.
    kPersistentWidgetMainFrame,
}
