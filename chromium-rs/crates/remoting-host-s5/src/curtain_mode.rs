// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/curtain_mode.h`.
//!
//! `CurtainMode::Create()` is defined by the platform backends, which are not
//! in this slice.

/// `remoting::CurtainMode`: keeps the current session from being used on the
/// local console.
pub trait CurtainMode {
    /// Activates the curtain mode. Returns true if successful.
    fn activate(&mut self) -> bool;
}
