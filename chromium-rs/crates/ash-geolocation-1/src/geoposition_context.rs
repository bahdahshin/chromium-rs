// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `GeopositionContext`: the scan data used for one geocoding request.
//!
//! Ports `geoposition_context.h` and `geoposition_context.cc`. The C++ copy
//! and move operations are the defaults of a Rust struct, so they need no code.

use crate::network_util::{CellTowerVector, WifiAccessPointVector};

/// The Wi-Fi and cell tower data sent with a geocoding request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeopositionContext {
    /// Observed Wi-Fi access points used for the geocoding request.
    pub wifi_context: WifiAccessPointVector,
    /// Observed cell towers used for the geocoding request.
    pub cell_tower_context: CellTowerVector,
}
