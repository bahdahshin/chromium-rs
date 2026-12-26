// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/fwupd/dbus_constants.h`.

pub const FWUPD_SERVICE_NAME: &str = "org.freedesktop.fwupd";
pub const FWUPD_SERVICE_PATH: &str = "/";
pub const FWUPD_SERVICE_INTERFACE: &str = "org.freedesktop.fwupd";
pub const FWUPD_DEVICE_ADDED_SIGNAL_NAME: &str = "DeviceAdded";
pub const FWUPD_DEVICE_REQUEST_RECEIVED_SIGNAL_NAME: &str = "DeviceRequest";
pub const FWUPD_GET_UPGRADES_METHOD_NAME: &str = "GetUpgrades";
pub const FWUPD_GET_DEVICES_METHOD_NAME: &str = "GetDevices";
pub const FWUPD_INSTALL_METHOD_NAME: &str = "Install";
pub const FWUPD_SET_FEATURE_FLAGS_METHOD_NAME: &str = "SetFeatureFlags";
pub const FWUPD_UPDATE_METADATA_METHOD_NAME: &str = "UpdateMetadata";

// Names of the keys returned by the "DeviceRequest" signal. The request id is
// stored in the AppstreamId key in fwupd for legacy reasons.
pub const FWUPD_DEVICE_REQUEST_KEY_APPSTREAM_ID: &str = "AppstreamId";
pub const FWUPD_DEVICE_REQUEST_KEY_CREATED: &str = "Created";
pub const FWUPD_DEVICE_REQUEST_KEY_DEVICE_ID: &str = "DeviceId";
pub const FWUPD_DEVICE_REQUEST_KEY_UPDATE_MESSAGE: &str = "UpdateMessage";
pub const FWUPD_DEVICE_REQUEST_KEY_REQUEST_KIND: &str = "RequestKind";

// Possible values for the "AppstreamId" key (the DeviceRequestId) of a
// DeviceRequest signal.
pub const FWUPD_DEVICE_REQUEST_ID_DO_NOT_POWER_OFF: &str =
    "org.freedesktop.fwupd.request.do-not-power-off";
pub const FWUPD_DEVICE_REQUEST_ID_INSERT_USB_CABLE: &str =
    "org.freedesktop.fwupd.request.insert-usb-cable";
pub const FWUPD_DEVICE_REQUEST_ID_PRESS_UNLOCK: &str = "org.freedesktop.fwupd.request.press-unlock";
pub const FWUPD_DEVICE_REQUEST_ID_REMOVE_REPLUG: &str =
    "org.freedesktop.fwupd.request.remove-replug";
pub const FWUPD_DEVICE_REQUEST_ID_REMOVE_USB_CABLE: &str =
    "org.freedesktop.fwupd.request.remove-usb-cable";
pub const FWUPD_DEVICE_REQUEST_ID_REPLUG_INSTALL: &str = "org.freedesktop.fwupd.replug-install";
pub const FWUPD_DEVICE_REQUEST_ID_REPLUG_POWER: &str = "org.freedesktop.fwupd.replug-power";

pub const FWUPD_ERROR_NAME_INTERNAL: &str = "org.freedesktop.fwupd.Internal";
pub const FWUPD_ERROR_NAME_VERSION_NEWER: &str = "org.freedesktop.fwupd.VersionNewer";
pub const FWUPD_ERROR_NAME_VERSION_SAME: &str = "org.freedesktop.fwupd.VersionSame";
pub const FWUPD_ERROR_NAME_ALREADY_PENDING: &str = "org.freedesktop.fwupd.AlreadyPending";
pub const FWUPD_ERROR_NAME_AUTH_FAILED: &str = "org.freedesktop.fwupd.AuthFailed";
pub const FWUPD_ERROR_NAME_READ: &str = "org.freedesktop.fwupd.Read";
pub const FWUPD_ERROR_NAME_WRITE: &str = "org.freedesktop.fwupd.Write";
pub const FWUPD_ERROR_NAME_INVALID_FILE: &str = "org.freedesktop.fwupd.InvalidFile";
pub const FWUPD_ERROR_NAME_NOT_FOUND: &str = "org.freedesktop.fwupd.NotFound";
pub const FWUPD_ERROR_NAME_NOTHING_TO_DO: &str = "org.freedesktop.fwupd.NothingToDo";
pub const FWUPD_ERROR_NAME_NOT_SUPPORTED: &str = "org.freedesktop.fwupd.NotSupported";
pub const FWUPD_ERROR_NAME_SIGNATURE_INVALID: &str = "org.freedesktop.fwupd.SignatureInvalid";
pub const FWUPD_ERROR_NAME_AC_POWER_REQUIRED: &str = "org.freedesktop.fwupd.AcPowerRequired";
pub const FWUPD_ERROR_NAME_PERMISSION_DENIED: &str = "org.freedesktop.fwupd.PermissionDenied";
pub const FWUPD_ERROR_NAME_BROKEN_SYSTEM: &str = "org.freedesktop.fwupd.BrokenSystem";
pub const FWUPD_ERROR_NAME_BATTERY_LEVEL_TOO_LOW: &str = "org.freedesktop.fwupd.BatteryLevelTooLow";
pub const FWUPD_ERROR_NAME_NEEDS_USER_ACTION: &str = "org.freedesktop.fwupd.NeedsUserAction";
pub const FWUPD_ERROR_NAME_AUTH_EXPIRED: &str = "org.freedesktop.fwupd.AuthExpired";

/// The bit of an internal device in the fwupd device flags.
pub const INTERNAL_DEVICE_FLAG: u64 = 1;

/// The bit of `FWUPD_DEVICE_FLAG_NEEDS_REBOOT` (the 9th bit).
pub const NEEDS_REBOOT_DEVICE_FLAG: u64 = 1 << 8;

/// The bit of the trusted report release flag (the 9th bit).
pub const TRUSTED_REPORTS_RELEASE_FLAG: u64 = 1 << 8;

/// The fwupd feature flag that allows interactive requests (the 5th bit).
pub const REQUESTS_FEATURE_FLAG: u64 = 1 << 4;
