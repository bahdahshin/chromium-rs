// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ech_mode_getter.h`, the interface `EchModeGetter`.

use net_base_s4::ech_mode::EchMode;

/// Gives the desired ECH mode for a host name, `EchModeGetter`.
pub trait EchModeGetter {
    /// Returns the desired `EchMode` for `hostname`.
    fn get_ech_mode(&self, hostname: &str) -> EchMode;
}
