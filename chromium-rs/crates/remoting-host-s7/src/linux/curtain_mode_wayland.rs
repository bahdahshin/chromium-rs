// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/curtain_mode_wayland.{h,cc}`.

use remoting_host_s5::curtain_mode::CurtainMode;

/// Curtain mode on Wayland. It cannot be activated, so `activate` only
/// succeeds when the host is headless.
#[derive(Debug)]
pub struct CurtainModeWayland {
    is_headless: bool,
}

impl CurtainModeWayland {
    pub fn new(is_headless: bool) -> Self {
        Self { is_headless }
    }
}

impl CurtainMode for CurtainModeWayland {
    /// Returns true if the host is headless.
    fn activate(&mut self) -> bool {
        self.is_headless
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activate_succeeds_only_when_headless() {
        assert!(CurtainModeWayland::new(true).activate());
        assert!(!CurtainModeWayland::new(false).activate());
    }
}
