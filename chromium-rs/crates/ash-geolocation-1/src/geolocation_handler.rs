// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The source of the local scan data.
//!
//! `GeolocationHandler` lives in `chromeos/ash/components/network`, outside
//! this slice. Only the scan lookup that the location fetcher needs is here.
//! The caller supplies an implementation, and the tests use a fake.

use crate::network_util::{CellTowerVector, WifiAccessPointVector};

/// Reports the Wi-Fi access points and cell towers seen by the device.
pub trait GeolocationHandler {
    /// Replaces the contents of both lists with the current scan data.
    ///
    /// The C++ method also returns a `bool`. The location fetcher ignores it,
    /// so this port does not return it.
    fn get_network_information(
        &self,
        wifi_access_points: &mut WifiAccessPointVector,
        cell_towers: &mut CellTowerVector,
    );
}
