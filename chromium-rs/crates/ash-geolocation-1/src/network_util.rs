// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Scan data types from `chromeos/ash/components/network/network_util.h`.
//!
//! That header is outside this slice. These are plain data types with the
//! fields that the geolocation code reads and sends. The rest of the C++
//! fields are not here.

use chromium_base::time::Time;

/// One observed Wi-Fi access point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiAccessPoint {
    /// Network name. It is not used for matching.
    pub ssid: String,
    /// Hardware address. It is the key for matching access points.
    pub mac_address: String,
    /// When the access point was seen. A null time means no age is sent.
    pub timestamp: Time,
    /// Signal strength reported by the scan.
    pub signal_strength: i32,
    /// Signal-to-noise ratio reported by the scan.
    pub signal_to_noise: i32,
    /// Radio channel.
    pub channel: i32,
}

/// One observed cell tower.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellTower {
    /// Mobile country code.
    pub mcc: String,
    /// Mobile network code.
    pub mnc: String,
    /// Location area code.
    pub lac: String,
    /// Cell identifier. It is the key for matching cell towers.
    pub ci: String,
    /// When the cell tower was seen. A null time means no age is sent.
    pub timestamp: Time,
}

/// A list of Wi-Fi access points, as `WifiAccessPointVector`.
pub type WifiAccessPointVector = Vec<WifiAccessPoint>;

/// A list of cell towers, as `CellTowerVector`.
pub type CellTowerVector = Vec<CellTower>;
