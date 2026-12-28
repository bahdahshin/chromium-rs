// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/org_gnome_Mutter_DisplayConfig.h`.
//!
//! The C++ header is generated from `org.gnome.Mutter.DisplayConfig.xml`. It
//! only declares the names and types of the interface. The C++ namespace
//! `org_gnome_Mutter_DisplayConfig` is the module
//! `org_gnome_mutter_display_config` here, since Rust module names are in
//! lower case. Each GVariant type string is one string constant, with the
//! lines of the C++ joined. The proxy that calls these methods needs GDBus,
//! see `GnomeDisplayConfigDBusClient`.

use remoting_host_s9::linux::gdbus_connection_ref::SignalSpec;

const INTERFACE: &str = "org.gnome.Mutter.DisplayConfig";

/// Method `GetResources`.
pub struct GetResources;

impl GetResources {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "GetResources";
    pub const IN_TYPE: &'static str = "()";
    pub const OUT_TYPE: &'static str = "(u\
        a(uxiiiiiuaua{sv})\
        a(uxiausauaua{sv})\
        a(uxuudu)\
        i\
        i\
        )";
}

/// Method `ApplyConfiguration`.
pub struct ApplyConfiguration;

impl ApplyConfiguration {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "ApplyConfiguration";
    pub const IN_TYPE: &'static str = "(uba(uiiiuaua{sv})a(ua{sv}))";
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `ChangeBacklight`.
pub struct ChangeBacklight;

impl ChangeBacklight {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "ChangeBacklight";
    pub const IN_TYPE: &'static str = "(uui)";
    pub const OUT_TYPE: &'static str = "(i)";
}

/// Method `SetBacklight`.
pub struct SetBacklight;

impl SetBacklight {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "SetBacklight";
    pub const IN_TYPE: &'static str = "(usi)";
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetLuminance`.
pub struct SetLuminance;

impl SetLuminance {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "SetLuminance";
    pub const IN_TYPE: &'static str = "(sud)";
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `ResetLuminance`.
pub struct ResetLuminance;

impl ResetLuminance {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "ResetLuminance";
    pub const IN_TYPE: &'static str = "(su)";
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `GetCrtcGamma`.
pub struct GetCrtcGamma;

impl GetCrtcGamma {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "GetCrtcGamma";
    pub const IN_TYPE: &'static str = "(uu)";
    pub const OUT_TYPE: &'static str = "(aqaqaq)";
}

/// Method `SetCrtcGamma`.
pub struct SetCrtcGamma;

impl SetCrtcGamma {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "SetCrtcGamma";
    pub const IN_TYPE: &'static str = "(uuaqaqaq)";
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `GetCurrentState`.
pub struct GetCurrentState;

impl GetCurrentState {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "GetCurrentState";
    pub const IN_TYPE: &'static str = "()";
    pub const OUT_TYPE: &'static str = "(ua((ssss)a(siiddada{sv})a{sv})a(iiduba(ssss)a{sv})a{sv})";
}

/// Method `ApplyMonitorsConfig`.
pub struct ApplyMonitorsConfig;

impl ApplyMonitorsConfig {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "ApplyMonitorsConfig";
    pub const IN_TYPE: &'static str = "(uua(iiduba(ssa{sv}))a{sv})";
    pub const OUT_TYPE: &'static str = "()";
}

/// Method `SetOutputCTM`.
pub struct SetOutputCTM;

impl SetOutputCTM {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const METHOD_NAME: &'static str = "SetOutputCTM";
    pub const IN_TYPE: &'static str = "(uu(ttttttttt))";
    pub const OUT_TYPE: &'static str = "()";
}

/// Property `Backlight`.
pub struct Backlight;

impl Backlight {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const PROPERTY_NAME: &'static str = "Backlight";
    pub const TYPE: &'static str = "(uaa{sv})";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `Luminance`.
pub struct Luminance;

impl Luminance {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const PROPERTY_NAME: &'static str = "Luminance";
    pub const TYPE: &'static str = "aa{sv}";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `PowerSaveMode`.
pub struct PowerSaveMode;

impl PowerSaveMode {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const PROPERTY_NAME: &'static str = "PowerSaveMode";
    pub const TYPE: &'static str = "i";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = true;
}

/// Property `PanelOrientationManaged`.
pub struct PanelOrientationManaged;

impl PanelOrientationManaged {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const PROPERTY_NAME: &'static str = "PanelOrientationManaged";
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `ApplyMonitorsConfigAllowed`.
pub struct ApplyMonitorsConfigAllowed;

impl ApplyMonitorsConfigAllowed {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const PROPERTY_NAME: &'static str = "ApplyMonitorsConfigAllowed";
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `NightLightSupported`.
pub struct NightLightSupported;

impl NightLightSupported {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const PROPERTY_NAME: &'static str = "NightLightSupported";
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Property `HasExternalMonitor`.
pub struct HasExternalMonitor;

impl HasExternalMonitor {
    pub const INTERFACE_NAME: &'static str = INTERFACE;
    pub const PROPERTY_NAME: &'static str = "HasExternalMonitor";
    pub const TYPE: &'static str = "b";
    pub const READABLE: bool = true;
    pub const WRITABLE: bool = false;
}

/// Signal `MonitorsChanged`.
pub struct MonitorsChanged;

impl SignalSpec for MonitorsChanged {
    const INTERFACE_NAME: &'static str = INTERFACE;
    const SIGNAL_NAME: &'static str = "MonitorsChanged";
    const TYPE: &'static str = "()";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_types_match_the_header() {
        assert_eq!(GetCurrentState::IN_TYPE, "()");
        assert_eq!(
            GetCurrentState::OUT_TYPE,
            "(ua((ssss)a(siiddada{sv})a{sv})a(iiduba(ssss)a{sv})a{sv})"
        );
        assert_eq!(ApplyMonitorsConfig::METHOD_NAME, "ApplyMonitorsConfig");
        assert_eq!(ApplyMonitorsConfig::OUT_TYPE, "()");
    }

    #[test]
    fn property_types_match_the_header() {
        assert_eq!(PowerSaveMode::TYPE, "i");
        assert_eq!(Backlight::TYPE, "(uaa{sv})");
        assert_eq!(MonitorsChanged::TYPE, "()");
    }
}
