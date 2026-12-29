// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/core/configuration.h`
//! and `.cc`.

use std::cell::RefCell;

use crate::embedder_configuration::Configuration;

thread_local! {
    /// `internal::g_configuration`, one per thread. It starts with the defaults.
    static CONFIGURATION: RefCell<Configuration> = RefCell::new(Configuration::default());
}

/// `GetConfiguration`. Returns a copy of the configuration of this thread. The
/// C++ returns a const reference to the global.
pub fn get_configuration() -> Configuration {
    CONFIGURATION.with(|configuration| *configuration.borrow())
}

/// Replaces the configuration of this thread. The C++ code writes the global.
pub fn set_configuration(configuration: Configuration) {
    CONFIGURATION.with(|current| *current.borrow_mut() = configuration);
}
