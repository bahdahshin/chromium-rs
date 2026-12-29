// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Developer tools availability as set by policy.
//!
//! Ports `components/policy/core/browser/developer_tools_availability.h`.

/// Developer tools availability as set by policy. The values match the
/// `DeveloperToolsAvailability` policy definition and are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum DeveloperToolsAvailability {
    /// Default: developer tools are allowed, except for policy-installed
    /// extensions and, if this is a managed profile, component extensions.
    DisallowedForForceInstalledExtensions = 0,
    /// Developer tools allowed in all contexts.
    Allowed = 1,
    /// Developer tools disallowed in all contexts.
    Disallowed = 2,
}

impl DeveloperToolsAvailability {
    /// Maximal valid value for range checking (`kMaxValue`).
    pub const MAX_VALUE: Self = Self::Disallowed;
}
