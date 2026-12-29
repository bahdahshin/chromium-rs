// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/policy/platform_policy_manager.h` and `.cc`.
//!
//! The platform policy managers for Windows and macOS are not ported. On
//! other systems, which includes Linux, the C++ returns null, and so does this
//! port.

use std::rc::Rc;

use super::manager::PolicyManagerInterface;

/// `CreatePlatformPolicyManager`, on systems other than Windows and macOS:
/// always null.
pub fn create_platform_policy_manager(
    _override_is_managed_device: Option<bool>,
) -> Option<Rc<dyn PolicyManagerInterface>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_platform_policy_manager_on_linux() {
        assert!(create_platform_policy_manager(None).is_none());
        assert!(create_platform_policy_manager(Some(true)).is_none());
    }
}
