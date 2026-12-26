// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/pref_names.h`, the names of the
//! preferences of Instant Tethering (`ash::tether::prefs`).

/// The IDs of the devices that most recently answered a `TetherAvailabilityRequest`
/// with a response code that says tethering is available. The value is a list, with
/// the most recent response first.
///
/// The name keeps the spelling of the C++ constant.
pub const MOST_RECENT_TETHER_AVAILABLILITY_RESPONDER_IDS: &str =
    "tether.most_recent_tether_availability_responder_ids";

/// The IDs of the devices that most recently answered a `ConnectTetheringResponse`
/// with a response code that says tethering is available. The value is a list, with
/// the most recent response first.
pub const MOST_RECENT_CONNECT_TETHERING_RESPONDER_IDS: &str =
    "tether.most_recent_connect_tethering_responder_ids";

/// The status of the active host, as the integer value of an
/// `ActiveHost::ActiveHostStatus`.
pub const ACTIVE_HOST_STATUS: &str = "tether.active_host_status";

/// The device ID of the active host. It is `""` when there is no active host.
pub const ACTIVE_HOST_DEVICE_ID: &str = "tether.active_host_device_id";

/// The tether network GUID of the active host. It is `""` when there is no active
/// host.
pub const TETHER_NETWORK_GUID: &str = "tether.tether_network_id";

/// The Wi-Fi network GUID of the active host. It is `""` when there is no active
/// host.
pub const WIFI_NETWORK_GUID: &str = "tether.wifi_network_id";

/// The Wi-Fi network path that is being disconnected. It is set when a
/// disconnection starts and cleared when it completes. If the user logs out during
/// a disconnection, the path stays in the prefs. When Tether starts again, the
/// network configuration of that path is removed and the path is cleared.
pub const DISCONNECTING_WIFI_NETWORK_PATH: &str = "tether.disconnecting_wifi_network_path";

/// The scanned Tether host results, a list of dictionaries.
pub const HOST_SCAN_CACHE: &str = "tether.host_scan_cache";

/// Whether the user allows Instant Hotspot to show notifications. It is enabled by
/// default.
pub const NOTIFICATIONS_ENABLED: &str = "tether.notifications_enabled";
