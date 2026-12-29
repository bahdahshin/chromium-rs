// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/installer/setup/last_breaking_installer_version.h` and `.cc`.

/// `installer::kLastBreakingInstallerVersion`. The C++ value is a `wchar_t`
/// array; here it is a `&str` with the same characters.
pub const LAST_BREAKING_INSTALLER_VERSION: &str = "85.0.4169.0";
