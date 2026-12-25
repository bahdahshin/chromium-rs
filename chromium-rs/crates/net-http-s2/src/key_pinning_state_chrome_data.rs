// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/key_pinning_state_chrome_data.h` and `.cc`: the static
//! pins that are compiled into the binary.
//!
//! The C++ file includes generated data, `transport_security_state_static_pins.h`,
//! which is not in the tree. Its two values are the trait [`CompiledPinsData`].

use std::sync::Arc;

use chromium_base::time::Time;

use crate::transport_security_state_pins_source::TransportSecurityStatePinsSource;

/// The compiled-in static pins: `GetCompiledPinsSource()` and
/// `GetCompiledPinsListTimestamp()`.
pub trait CompiledPinsData: Send + Sync {
    /// The compiled-in pins table.
    fn pins_source(&self) -> Arc<dyn TransportSecurityStatePinsSource>;

    /// When the compiled-in pins list was last updated.
    fn pins_list_timestamp(&self) -> Time;
}
