// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/browser_delegate/browser_type.h`.

/// `ash::BrowserType`: the types of browser. See BrowserController and
/// BrowserDelegate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BrowserType {
    App,
    AppPopup,
    DevTools,
    Normal,
    Popup,
    /// Used until it is known what is needed (crbug.com/369689187).
    Other,
}
