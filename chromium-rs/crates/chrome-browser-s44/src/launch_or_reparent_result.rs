// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/scheduler/launch_or_reparent_result.h`
//! and `.cc`.

use std::fmt;

/// `web_app::LaunchOrReparentResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LaunchOrReparentResult {
    Reparented = 0,
    Launched = 1,
    WebContentsGone = 2,
    AppNotInstalledAsDedicatedWindow = 3,
    Shutdown = 4,
}

impl LaunchOrReparentResult {
    /// `kMaxValue`: the last entry.
    pub const MAX_VALUE: Self = Self::Shutdown;
}

/// `operator<<`: the name of each entry, without the `k` prefix.
impl fmt::Display for LaunchOrReparentResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Reparented => "Reparented",
            Self::Launched => "Launched",
            Self::WebContentsGone => "WebContentsGone",
            Self::AppNotInstalledAsDedicatedWindow => "AppNotInstalledAsDedicatedWindow",
            Self::Shutdown => "Shutdown",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_names() {
        assert_eq!(LaunchOrReparentResult::Reparented as i32, 0);
        assert_eq!(LaunchOrReparentResult::Launched as i32, 1);
        assert_eq!(LaunchOrReparentResult::WebContentsGone as i32, 2);
        assert_eq!(
            LaunchOrReparentResult::AppNotInstalledAsDedicatedWindow as i32,
            3
        );
        assert_eq!(LaunchOrReparentResult::Shutdown as i32, 4);
        assert_eq!(
            LaunchOrReparentResult::MAX_VALUE,
            LaunchOrReparentResult::Shutdown
        );
        assert_eq!(LaunchOrReparentResult::Reparented.to_string(), "Reparented");
        assert_eq!(
            LaunchOrReparentResult::AppNotInstalledAsDedicatedWindow.to_string(),
            "AppNotInstalledAsDedicatedWindow"
        );
        assert_eq!(LaunchOrReparentResult::Shutdown.to_string(), "Shutdown");
    }
}
