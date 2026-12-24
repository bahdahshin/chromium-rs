// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Plain data types for the Mojo structs that the geolocation code passes
//! around. The mojom bindings are not ported, so these structs stand in for
//! `mojom::Geoposition`, `mojom::GeopositionResult`, `mojom::AccessPointData`
//! and the diagnostics structs. Field names and default values follow the
//! `.mojom` files.

use chromium_base::time::Time;

/// Latitude and longitude that mark a position as unset (`kBadLatitudeLongitude`).
pub const BAD_LATITUDE_LONGITUDE: f64 = 200.0;
/// `kBadAltitude`.
pub const BAD_ALTITUDE: f64 = -10_000.0;
/// `kBadAccuracy`. Accuracy must be non-negative.
pub const BAD_ACCURACY: f64 = -1.0;
/// `kBadHeading`.
pub const BAD_HEADING: f64 = -1.0;
/// `kBadSpeed`.
pub const BAD_SPEED: f64 = -1.0;

/// `kInvalidRadioSignalStrength`, which is `INT32_MIN`.
pub const INVALID_RADIO_SIGNAL_STRENGTH: i32 = i32::MIN;
/// `kInvalidChannel`, which is `INT32_MIN`.
pub const INVALID_CHANNEL: i32 = i32::MIN;
/// `kInvalidSignalToNoise`, which is `INT32_MIN`.
pub const INVALID_SIGNAL_TO_NOISE: i32 = i32::MIN;

/// `mojom::Geoposition`: a position fix.
#[derive(Clone, Debug, PartialEq)]
pub struct Geoposition {
    /// Degrees north, WGS84.
    pub latitude: f64,
    /// Degrees east, WGS84. The mojom comment says "west", but the code
    /// validates the range -180 to 180 and the callers store signed values.
    pub longitude: f64,
    pub altitude: f64,
    /// Horizontal accuracy in metres.
    pub accuracy: f64,
    pub altitude_accuracy: f64,
    pub heading: f64,
    pub speed: f64,
    /// Time of the measurement. The null time means no timestamp.
    pub timestamp: Time,
    pub is_precise: bool,
}

impl Default for Geoposition {
    /// The mojom defaults, so that a new value is not a valid fix.
    fn default() -> Self {
        Self {
            latitude: BAD_LATITUDE_LONGITUDE,
            longitude: BAD_LATITUDE_LONGITUDE,
            altitude: BAD_ALTITUDE,
            accuracy: BAD_ACCURACY,
            altitude_accuracy: BAD_ACCURACY,
            heading: BAD_HEADING,
            speed: BAD_SPEED,
            timestamp: Time::default(),
            is_precise: true,
        }
    }
}

/// `mojom::GeopositionErrorCode`. The values match the mojom enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeopositionErrorCode {
    PermissionDenied = 1,
    PositionUnavailable = 2,
    /// macOS only. Wi-Fi is off, so the manager may fall back to the network.
    WifiDisabled = 3,
}

/// `mojom::GeopositionError`.
#[derive(Clone, Debug, PartialEq)]
pub struct GeopositionError {
    pub error_code: GeopositionErrorCode,
    pub error_message: String,
    pub error_technical: String,
}

/// `mojom::GeopositionResult`: either a position or an error.
#[derive(Clone, Debug, PartialEq)]
pub enum GeopositionResult {
    Position(Geoposition),
    Error(GeopositionError),
}

impl GeopositionResult {
    /// `is_position()`.
    pub fn is_position(&self) -> bool {
        matches!(self, Self::Position(_))
    }

    /// `get_position()`, or `None` for an error.
    pub fn position(&self) -> Option<&Geoposition> {
        match self {
            Self::Position(position) => Some(position),
            Self::Error(_) => None,
        }
    }

    /// Mutable form of [`GeopositionResult::position`].
    pub fn position_mut(&mut self) -> Option<&mut Geoposition> {
        match self {
            Self::Position(position) => Some(position),
            Self::Error(_) => None,
        }
    }

    /// `get_error()`, or `None` for a position.
    pub fn error(&self) -> Option<&GeopositionError> {
        match self {
            Self::Position(_) => None,
            Self::Error(error) => Some(error),
        }
    }
}

/// `mojom::AccessPointData`: one Wi-Fi access point seen during a scan.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessPointData {
    /// MAC address, as the caller formats it.
    pub mac_address: String,
    /// dBm. `INVALID_RADIO_SIGNAL_STRENGTH` when not provided.
    pub radio_signal_strength: i32,
    /// `INVALID_CHANNEL` when not provided.
    pub channel: i32,
    /// `INVALID_SIGNAL_TO_NOISE` when not provided.
    pub signal_to_noise: i32,
    /// The scan time of this access point, if known.
    pub timestamp: Option<Time>,
}

impl Default for AccessPointData {
    fn default() -> Self {
        Self {
            mac_address: String::new(),
            radio_signal_strength: INVALID_RADIO_SIGNAL_STRENGTH,
            channel: INVALID_CHANNEL,
            signal_to_noise: INVALID_SIGNAL_TO_NOISE,
            timestamp: None,
        }
    }
}

/// `mojom::NetworkLocationResponse`: the raw fix from the server.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkLocationResponse {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: Option<f64>,
}

/// `mojom::LocationProviderManagerMode`. The values match the mojom enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocationProviderManagerMode {
    NetworkOnly = 0,
    PlatformOnly = 1,
    CustomOnly = 2,
    HybridPlatform = 3,
    HybridFallbackNetwork = 4,
    HybridPlatform2 = 5,
}

/// `mojom::PositionCacheDiagnostics`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PositionCacheDiagnostics {
    pub cache_size: u32,
    pub last_hit: Option<Time>,
    pub last_miss: Option<Time>,
    /// Hits over all lookups. Set only after at least one lookup.
    pub hit_rate: Option<f64>,
    pub last_network_result: Option<GeopositionResult>,
}

/// `mojom::NetworkLocationDiagnostics`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkLocationDiagnostics {
    pub access_point_data: Vec<AccessPointData>,
    pub wifi_timestamp: Option<Time>,
}

/// `mojom::GeolocationDiagnostics::ProviderState`. The mojom default is `Stopped`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProviderState {
    #[default]
    Stopped,
    HighAccuracy,
    LowAccuracy,
    BlockedBySystemPermission,
}

/// `mojom::GeolocationDiagnostics`, without the WifiPollingPolicy part. That
/// part comes from `WifiPollingPolicy`, which is not in this crate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeolocationDiagnostics {
    pub provider_state: ProviderState,
    pub network_location_diagnostics: Option<NetworkLocationDiagnostics>,
    pub position_cache_diagnostics: Option<PositionCacheDiagnostics>,
    pub location_provider_manager_mode: Option<LocationProviderManagerMode>,
}

/// `ValidateGeoposition` from `services/device/public/cpp/geolocation/geoposition.cc`.
/// That file is outside this crate, so the same check is repeated here. A
/// NaN coordinate or accuracy fails every comparison, so it is invalid.
pub fn validate_geoposition(position: &Geoposition) -> bool {
    position.latitude >= -90.0
        && position.latitude <= 90.0
        && position.longitude >= -180.0
        && position.longitude <= 180.0
        && position.accuracy >= 0.0
        && !position.timestamp.is_null()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_checks_ranges_and_timestamp() {
        let mut position = Geoposition {
            latitude: 10.0,
            longitude: 20.0,
            accuracy: 100.0,
            timestamp: Time::UNIX_EPOCH,
            ..Geoposition::default()
        };
        assert!(validate_geoposition(&position));
        position.latitude = 90.5;
        assert!(!validate_geoposition(&position));
        position.latitude = 10.0;
        position.accuracy = -0.5;
        assert!(!validate_geoposition(&position));
        position.accuracy = 0.0;
        position.timestamp = Time::default();
        assert!(!validate_geoposition(&position));
    }

    #[test]
    fn default_position_is_not_valid() {
        assert!(!validate_geoposition(&Geoposition::default()));
    }
}
