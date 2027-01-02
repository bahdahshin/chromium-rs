// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/use_after_free_checker.h`.
//!
//! A value that records whether it is alive. Safe Rust cannot reach a dropped
//! value, so the check can only fail when the state is damaged. The C++ crash
//! key is not set here: no crate has crash keys. Its name goes into the panic
//! message instead.

/// Marker values of the state, as the C++ enum.
const CONSTRUCTED: u64 = 0x80C0_FFEE;
const DESTRUCTED: u64 = 0xDEAD_C0DE;

/// The name of the crash key of the C++ code.
pub fn crash_key_string() -> &'static str {
    "use_after_free_checker"
}

/// Detects use of an object after its destruction. See the module documentation.
#[derive(Debug)]
pub struct UseAfterFreeChecker {
    state: u64,
}

impl Default for UseAfterFreeChecker {
    fn default() -> Self {
        Self { state: CONSTRUCTED }
    }
}

impl UseAfterFreeChecker {
    /// Creates a checker in the constructed state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Stops the program if the state is not the constructed state.
    ///
    /// # Panics
    ///
    /// Panics if the object was destructed or its state is corrupt, as the
    /// NOTREACHED of the C++ code does.
    pub fn check(&self) {
        if self.state != CONSTRUCTED {
            let kind = if self.state == DESTRUCTED {
                "destructed"
            } else {
                "corrupt"
            };
            panic!("{}: {kind}", crash_key_string());
        }
    }
}

impl Drop for UseAfterFreeChecker {
    fn drop(&mut self) {
        self.check();
        self.state = DESTRUCTED;
    }
}
