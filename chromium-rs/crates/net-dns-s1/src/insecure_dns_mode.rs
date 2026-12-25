// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/public/insecure_dns_mode.h.

/// `net::InsecureDnsMode`: the mode of the insecure part of the built-in
/// DNS resolver.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InsecureDnsMode {
    /// Insecure DNS is disabled.
    #[default]
    Disabled,
    /// Insecure DNS uses the built-in DNS client.
    EnabledBuiltIn,
    /// Insecure DNS uses the platform DNS APIs.
    EnabledPlatform,
    /// Insecure DNS uses the platform DNS APIs, replacing TaskType::SYSTEM,
    /// with TaskType::DNS disabled and no fallback to TaskType::SYSTEM.
    EnabledPlatformNoSystem,
}
