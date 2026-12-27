// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/dbus/constants/dbus_switches.{h,cc}`: the names of the
//! command-line switches of the D-Bus clients.

/// Used in AttestationClient to determine which Google Privacy CA to use for
/// attestation.
pub const ATTESTATION_SERVER: &str = "attestation-server";

/// Enables BIOD fake behavior. If the switch is set, fake biod D-Bus client is
/// initialized and BIOD events do not reach chrome.
pub const BIOD_FAKE: &str = "biod-fake";

/// Enables cros disks fake behavior. If the switch is set, fake cros disk D-Bus
/// client is initialized and USB events do not reach chrome.
pub const CROS_DISKS_FAKE: &str = "cros-disks-fake";

/// Forces the stub implementation of D-Bus clients. Using stub D-Bus clients is
/// the default for non-Chrome OS environment, to use real D-Bus clients in
/// non-Chrome OS environment, set this flag to "never".
pub const DBUS_STUB: &str = "dbus-stub";

/// Path to a OOBE configuration JSON file (used by FakeOobeConfigurationClient).
pub const FAKE_OOBE_CONFIGURATION: &str = "fake-oobe-configuration-file";

/// Overrides Shill stub behavior. By default, ethernet, wifi and vpn are enabled,
/// and transitions occur instantaneously. Multiple options can be comma
/// separated (no spaces). Note: all options are in the format 'foo=x'. Values
/// are case sensitive and based on Shill names in service_constants.h. See
/// FakeShillManagerClient::SetInitialNetworkState for implementation.
/// Examples:
///  'clear=1' - Clears all default configurations
///  'wifi=on' - A wifi network is initially connected ('1' also works)
///  'wifi=off' - Wifi networks are all initially disconnected ('0' also works)
///  'wifi=disabled' - Wifi is initially disabled
///  'wifi=none' - Wifi is unavailable
///  'wifi=portal' - Wifi connection will be in Portal state
///  'cellular=1' - Cellular is initially connected
///  'cellular=LTE' - Cellular is initially connected, technology is LTE
///  'interactive=3' - Interactive mode, connect/scan/etc requests take 3 secs
pub const SHILL_STUB: &str = "shill-stub";

/// Enables Hermes fake behavior. By default, no carrier profiles are setup. If a
/// value of "on" is passed for this switch, then hermes fakes are initialized
/// with a single installed carrier profile. Fake cellular service corresponding
/// to carrier profiles are also setup in Shill.
pub const HERMES_FAKE: &str = "hermes-fake";

/// Sends test messages on first call to RequestUpdate (stub only).
pub const SMS_TEST_MESSAGES: &str = "sms-test-messages";

/// Used by FakeDebugDaemonClient to specify that the system is running in dev
/// mode when running in a Linux environment. The dev mode probing is done by
/// session manager.
pub const SYSTEM_DEV_MODE: &str = "system-developer-mode";

/// Makes Chrome register the maximum dark suspend delay possible on Chrome OS
/// i.e. give the device the maximum amount of time to do its work in dark resume
/// as is allowed by the power manager.
pub const REGISTER_MAX_DARK_SUSPEND_DELAY: &str = "register-max-dark-suspend-delay";
