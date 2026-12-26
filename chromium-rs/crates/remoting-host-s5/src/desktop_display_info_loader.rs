// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/desktop_display_info_loader.h`.
//!
//! `DesktopDisplayInfoLoader::Create()` is implemented per platform, outside
//! this slice.

use remoting_host_s1::desktop_display_info::DesktopDisplayInfo;

/// `remoting::DesktopDisplayInfoLoader`: retrieves the current display info from
/// the OS. The methods run on the UI thread.
pub trait DesktopDisplayInfoLoader {
    /// Optional initialization performed on the UI thread.
    fn init(&mut self) {}

    /// Returns the current display info. Implementations may retrieve it from
    /// the OS each time, or from a cache that they update on a change
    /// notification from the OS.
    fn get_current_display_info(&mut self) -> DesktopDisplayInfo;
}
