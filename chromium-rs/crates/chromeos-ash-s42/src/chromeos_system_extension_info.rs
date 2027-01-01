// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/extensions/common/telemetry/chromeos_system_extension_info.{h,cc}`.
//!
//! The C++ keeps the table in a process-wide pointer, and rebuilds it from
//! `base::CommandLine::ForCurrentProcess()` and the feature state. Here the
//! table is a value, [`SystemExtensionRegistry`], that the caller builds from
//! the command line, the feature list and a base32 decoder. The
//! `ScopedChromeOSSystemExtensionInfo` of the C++ restores the previous table
//! when it is destroyed; here the caller keeps the previous registry and drops
//! the new one.

use std::collections::{BTreeMap, BTreeSet};

use ash_constants_s1::ash_features::is_shimless_rma3p_diagnostics_dev_mode_enabled;
use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use components_autofill_s13::base32::Base32Rs;
use components_sync_s14::web_package::signed_web_bundle_id::SignedWebBundleId;

/// `chromeos::switches::kTelemetryExtensionManufacturerOverrideForTesting`.
pub const K_TELEMETRY_EXTENSION_MANUFACTURER_OVERRIDE_FOR_TESTING: &str =
    "telemetry-extension-manufacturer-override-for-testing";
/// `chromeos::switches::kTelemetryExtensionPwaOriginOverrideForTesting`.
pub const K_TELEMETRY_EXTENSION_PWA_ORIGIN_OVERRIDE_FOR_TESTING: &str =
    "telemetry-extension-pwa-origin-override-for-testing";
/// `chromeos::switches::kTelemetryExtensionIwaIdOverrideForTesting`.
pub const K_TELEMETRY_EXTENSION_IWA_ID_OVERRIDE_FOR_TESTING: &str =
    "telemetry-extension-iwa-id-override-for-testing";

/// `chromeos::kChromeOSSystemExtensionDevExtensionId`: an extension for
/// development. It is only enabled when the dev-mode feature flag is enabled.
pub const K_CHROMEOS_SYSTEM_EXTENSION_DEV_EXTENSION_ID: &str = "jmalcmbicpnakfkncbgbcmlmgpfkhdca";

const GOOGLE_LABS_PWA_ORIGIN: &str =
    "*://googlechromelabs.github.io/cros-sample-telemetry-extension/test-page/*";
const DEV_IWA_ID: &str = "pt2jysa7yu326m2cbu5mce4rrajvguagronrsqwn5dhbaris6eaaaaic";
const LENOVO_IWA_ID: &str = "huhncggoe22ofjan6nylwijltmewmbevapiotudwgbyjbhrlphrqaaic";

/// `chromeos::ChromeOSSystemExtensionInfo`: information related to a ChromeOS
/// system extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromeOSSystemExtensionInfo {
    /// The extension is allowed on devices from these manufacturers.
    pub manufacturers: BTreeSet<String>,
    /// The connected pwa origin. `None` if no connected pwa.
    pub pwa_origin: Option<String>,
    /// The connected iwa id. `None` if no connected iwa.
    pub iwa_id: Option<SignedWebBundleId>,
}

impl ChromeOSSystemExtensionInfo {
    /// `ChromeOSSystemExtensionInfo(manufacturers, pwa_origin, iwa_id)`.
    pub fn new(
        manufacturers: BTreeSet<String>,
        pwa_origin: Option<String>,
        iwa_id: Option<SignedWebBundleId>,
    ) -> Self {
        Self {
            manufacturers,
            pwa_origin,
            iwa_id,
        }
    }
}

/// `IsChromeOSSystemExtensionDevExtensionEnabled()`.
pub fn is_chromeos_system_extension_dev_extension_enabled(features: &FeatureList) -> bool {
    is_shimless_rma3p_diagnostics_dev_mode_enabled(features)
}

/// The table of ChromeOS system extensions, in extension id order.
///
/// This is the C++ `ChromeOSSystemExtensionInfoMap` together with the
/// functions that read it. Build it with [`SystemExtensionRegistry::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemExtensionRegistry {
    map: BTreeMap<String, ChromeOSSystemExtensionInfo>,
}

/// `CommandLine::GetSwitchValueASCII`: a value that is not ASCII reads as
/// the empty string.
fn switch_value_ascii<'a>(command_line: &'a CommandLine, name: &str) -> &'a str {
    let value = command_line.switch_value(name);
    if value.is_ascii() {
        value
    } else {
        ""
    }
}

fn string_set(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// One built-in extension: id, manufacturers, pwa origin and iwa id.
type BuiltInEntry = (
    &'static str,
    &'static [&'static str],
    Option<&'static str>,
    Option<SignedWebBundleId>,
);

/// `ConstructMap()`.
fn construct_map<B: Base32Rs>(
    base32: &B,
    features: &FeatureList,
    command_line: &CommandLine,
) -> BTreeMap<String, ChromeOSSystemExtensionInfo> {
    let lenovo_iwa_id = match SignedWebBundleId::create(base32, LENOVO_IWA_ID) {
        Ok(id) => id,
        // CHECK(lenovo_iwa_id.has_value()): the constant is always valid.
        Err(error) => panic!("invalid built-in IWA id: {error}"),
    };

    let entries: [BuiltInEntry; 6] = [
        (
            "gogonhoemckpdpadfnjnpgbjpbjnodgc",
            &["HP", "ASUS", "Acer", "Lenovo"],
            Some(GOOGLE_LABS_PWA_ORIGIN),
            None,
        ),
        (
            "alnedpmllcfpgldkagbfbjkloonjlfjb",
            &["HP"],
            Some("https://hpcs-appschr.hpcloud.hp.com/*"),
            None,
        ),
        (
            "hdnhcpcfohaeangjpkcjkgmgmjanbmeo",
            &["ASUS"],
            Some("https://dlcdnccls.asus.com/*"),
            None,
        ),
        (
            "aoefhlbfcighemjpchndkhonjfjoehnm",
            &["Acer"],
            Some("https://acerpartners.com/*"),
            None,
        ),
        (
            "mconamggkmbalafmibfjlcmimnlbgmlb",
            &["Lenovo"],
            Some("https://chromebookdiags.lenovo.com/*"),
            Some(lenovo_iwa_id),
        ),
        (
            "hoalheabnfilagemmocodoambpgngdcd",
            &["ASUS"],
            Some("https://cscpwa.asus.com/*"),
            None,
        ),
    ];

    let mut map: BTreeMap<String, ChromeOSSystemExtensionInfo> = entries
        .into_iter()
        .map(|(extension_id, manufacturers, pwa_origin, iwa_id)| {
            (
                extension_id.to_owned(),
                ChromeOSSystemExtensionInfo::new(
                    string_set(manufacturers),
                    pwa_origin.map(str::to_owned),
                    iwa_id,
                ),
            )
        })
        .collect();

    if is_chromeos_system_extension_dev_extension_enabled(features) {
        // try_emplace: an existing entry is kept.
        if let Ok(dev_iwa_id) = SignedWebBundleId::create(base32, DEV_IWA_ID) {
            map.entry(K_CHROMEOS_SYSTEM_EXTENSION_DEV_EXTENSION_ID.to_owned())
                .or_insert_with(|| {
                    ChromeOSSystemExtensionInfo::new(
                        string_set(&["Google", "HP", "ASUS", "Acer", "Lenovo"]),
                        Some(GOOGLE_LABS_PWA_ORIGIN.to_owned()),
                        Some(dev_iwa_id),
                    )
                });
        } else {
            // The constant is always valid, as `.value()` in the C++ assumes.
            panic!("invalid built-in dev IWA id");
        }
    }

    if command_line.has_switch(K_TELEMETRY_EXTENSION_PWA_ORIGIN_OVERRIDE_FOR_TESTING) {
        let pwa_origin = switch_value_ascii(
            command_line,
            K_TELEMETRY_EXTENSION_PWA_ORIGIN_OVERRIDE_FOR_TESTING,
        );
        for info in map.values_mut() {
            info.pwa_origin = Some(pwa_origin.to_owned());
        }
    }

    if command_line.has_switch(K_TELEMETRY_EXTENSION_MANUFACTURER_OVERRIDE_FOR_TESTING) {
        let manufacturer = switch_value_ascii(
            command_line,
            K_TELEMETRY_EXTENSION_MANUFACTURER_OVERRIDE_FOR_TESTING,
        );
        for info in map.values_mut() {
            info.manufacturers = BTreeSet::from([manufacturer.to_owned()]);
        }
    }

    if command_line.has_switch(K_TELEMETRY_EXTENSION_IWA_ID_OVERRIDE_FOR_TESTING) {
        let iwa_id_str = switch_value_ascii(
            command_line,
            K_TELEMETRY_EXTENSION_IWA_ID_OVERRIDE_FOR_TESTING,
        );
        // On a parse error the C++ logs an error and keeps the entries as they are.
        if let Ok(iwa_id) = SignedWebBundleId::create(base32, iwa_id_str) {
            for info in map.values_mut() {
                info.iwa_id = Some(iwa_id.clone());
            }
        }
    }

    map
}

impl SystemExtensionRegistry {
    /// Builds the table as the C++ `ConstructMap()` does, from the feature
    /// state and the command line of the process.
    pub fn new<B: Base32Rs>(
        base32: &B,
        features: &FeatureList,
        command_line: &CommandLine,
    ) -> Self {
        Self {
            map: construct_map(base32, features, command_line),
        }
    }

    /// `ScopedChromeOSSystemExtensionInfo::ApplyCommandLineSwitchesForTesting()`:
    /// rebuilds the table from the current feature state and command line.
    pub fn apply_command_line_switches_for_testing<B: Base32Rs>(
        &mut self,
        base32: &B,
        features: &FeatureList,
        command_line: &CommandLine,
    ) {
        self.map = construct_map(base32, features, command_line);
    }

    /// `IsChromeOSSystemExtension(id)`.
    pub fn is_chromeos_system_extension(&self, id: &str) -> bool {
        self.map.contains_key(id)
    }

    /// `GetChromeOSExtensionInfoById(id)`.
    ///
    /// # Panics
    ///
    /// Panics when `id` is not a ChromeOS system extension, as the C++ CHECK does.
    pub fn get_chromeos_extension_info_by_id(&self, id: &str) -> &ChromeOSSystemExtensionInfo {
        assert!(
            self.is_chromeos_system_extension(id),
            "not a ChromeOS system extension: {id}"
        );
        match self.map.get(id) {
            Some(info) => info,
            None => panic!("not a ChromeOS system extension: {id}"),
        }
    }

    /// `IsChromeOSSystemExtensionProvider(manufacturer)`.
    pub fn is_chromeos_system_extension_provider(&self, manufacturer: &str) -> bool {
        self.map
            .values()
            .any(|info| info.manufacturers.contains(manufacturer))
    }

    /// `Is3pDiagnosticsIwaId(id)`.
    pub fn is_3p_diagnostics_iwa_id(&self, id: &SignedWebBundleId) -> bool {
        self.map
            .values()
            .any(|info| info.iwa_id.as_ref() == Some(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ash_constants_s1::ash_features::SHIMLESS_RMA3P_DIAGNOSTICS_DEV_MODE;
    use components_autofill_s13::base32::RustEncodePolicy;

    /// RFC 4648 base32 with the upper-case alphabet and no padding. The
    /// signed web bundle ID decodes the upper-cased ID. The Rust encoder of
    /// `base32.rs` is not in the source tree, so this stands in for it in
    /// these tests only.
    struct Rfc4648Lower;

    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

    impl Base32Rs for Rfc4648Lower {
        fn base32_encode(&self, input: &[u8], policy: RustEncodePolicy, out: &mut String) {
            let mut buffer: u32 = 0;
            let mut bits = 0;
            let mut written = 0;
            for &byte in input {
                buffer = ((buffer << 8) | u32::from(byte)) & 0xFFFF;
                bits += 8;
                while bits >= 5 {
                    bits -= 5;
                    out.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
                    written += 1;
                }
            }
            if bits > 0 {
                out.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
                written += 1;
            }
            if policy == RustEncodePolicy::IncludePadding {
                while written % 8 != 0 {
                    out.push('=');
                    written += 1;
                }
            }
        }

        fn base32_decode(&self, input: &[u8], out: &mut Vec<u8>) -> bool {
            let mut buffer: u32 = 0;
            let mut bits = 0;
            for &c in input {
                let Some(value) = ALPHABET.iter().position(|&a| a == c) else {
                    return false;
                };
                buffer = ((buffer << 5) | value as u32) & 0xFFFF;
                bits += 5;
                if bits >= 8 {
                    bits -= 8;
                    out.push(((buffer >> bits) & 0xFF) as u8);
                }
            }
            true
        }
    }

    fn default_registry() -> SystemExtensionRegistry {
        SystemExtensionRegistry::new(
            &Rfc4648Lower,
            &FeatureList::default(),
            &CommandLine::default(),
        )
    }

    fn dev_mode_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&SHIMLESS_RMA3P_DIAGNOSTICS_DEV_MODE, true);
        features
    }

    fn manufacturers(values: &[&str]) -> BTreeSet<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn google_extension() {
        let registry = default_registry();
        let google_extension_id = "gogonhoemckpdpadfnjnpgbjpbjnodgc";
        assert!(registry.is_chromeos_system_extension(google_extension_id));

        let extension_info = registry.get_chromeos_extension_info_by_id(google_extension_id);
        assert_eq!(
            extension_info.manufacturers,
            manufacturers(&["ASUS", "HP", "Acer", "Lenovo"])
        );
        assert_eq!(
            extension_info.pwa_origin.as_deref(),
            Some(GOOGLE_LABS_PWA_ORIGIN)
        );
        assert!(extension_info.iwa_id.is_none());
    }

    #[test]
    fn hp_extension() {
        let registry = default_registry();
        let hp_extension_id = "alnedpmllcfpgldkagbfbjkloonjlfjb";
        assert!(registry.is_chromeos_system_extension(hp_extension_id));

        let extension_info = registry.get_chromeos_extension_info_by_id(hp_extension_id);
        assert_eq!(extension_info.manufacturers, manufacturers(&["HP"]));
        assert_eq!(
            extension_info.pwa_origin.as_deref(),
            Some("https://hpcs-appschr.hpcloud.hp.com/*")
        );
        assert!(extension_info.iwa_id.is_none());
    }

    #[test]
    fn asus_extension() {
        let registry = default_registry();
        let asus_extension_id = "hdnhcpcfohaeangjpkcjkgmgmjanbmeo";
        assert!(registry.is_chromeos_system_extension(asus_extension_id));

        let extension_info = registry.get_chromeos_extension_info_by_id(asus_extension_id);
        assert_eq!(extension_info.manufacturers, manufacturers(&["ASUS"]));
        assert_eq!(
            extension_info.pwa_origin.as_deref(),
            Some("https://dlcdnccls.asus.com/*")
        );
        assert!(extension_info.iwa_id.is_none());
    }

    #[test]
    fn acer_extension() {
        let registry = default_registry();
        let acer_extension_id = "aoefhlbfcighemjpchndkhonjfjoehnm";
        assert!(registry.is_chromeos_system_extension(acer_extension_id));

        let extension_info = registry.get_chromeos_extension_info_by_id(acer_extension_id);
        assert_eq!(extension_info.manufacturers, manufacturers(&["Acer"]));
        assert_eq!(
            extension_info.pwa_origin.as_deref(),
            Some("https://acerpartners.com/*")
        );
        assert!(extension_info.iwa_id.is_none());
    }

    #[test]
    fn lenovo_extension() {
        let registry = default_registry();
        let lenovo_extension_id = "mconamggkmbalafmibfjlcmimnlbgmlb";
        assert!(registry.is_chromeos_system_extension(lenovo_extension_id));

        let extension_info = registry.get_chromeos_extension_info_by_id(lenovo_extension_id);
        assert_eq!(extension_info.manufacturers, manufacturers(&["Lenovo"]));
        assert_eq!(
            extension_info.pwa_origin.as_deref(),
            Some("https://chromebookdiags.lenovo.com/*")
        );

        let iwa_id = extension_info.iwa_id.as_ref();
        assert!(iwa_id.is_some());
        assert_eq!(iwa_id.map(SignedWebBundleId::id), Some(LENOVO_IWA_ID));
    }

    #[test]
    fn asus_ctp_extension() {
        let registry = default_registry();
        let asus_test_extension_id = "hoalheabnfilagemmocodoambpgngdcd";
        assert!(registry.is_chromeos_system_extension(asus_test_extension_id));

        let extension_info = registry.get_chromeos_extension_info_by_id(asus_test_extension_id);
        assert_eq!(extension_info.manufacturers, manufacturers(&["ASUS"]));
        assert_eq!(
            extension_info.pwa_origin.as_deref(),
            Some("https://cscpwa.asus.com/*")
        );
        assert!(extension_info.iwa_id.is_none());
    }

    #[test]
    fn dev_extension() {
        let mut registry = default_registry();
        assert!(
            !registry.is_chromeos_system_extension(K_CHROMEOS_SYSTEM_EXTENSION_DEV_EXTENSION_ID)
        );

        let features = dev_mode_features();
        registry.apply_command_line_switches_for_testing(
            &Rfc4648Lower,
            &features,
            &CommandLine::default(),
        );

        assert!(registry.is_chromeos_system_extension(K_CHROMEOS_SYSTEM_EXTENSION_DEV_EXTENSION_ID));
        let extension_info = registry
            .get_chromeos_extension_info_by_id(K_CHROMEOS_SYSTEM_EXTENSION_DEV_EXTENSION_ID);
        assert!(extension_info.manufacturers.contains("Google"));
        assert!(extension_info.pwa_origin.is_some());
        assert!(extension_info.iwa_id.is_some());
    }

    #[test]
    fn manufacturer_override() {
        const MANUFACTURER_OVERRIDE: &str = "TEST_OEM";

        let mut registry = default_registry();
        let mut command_line = CommandLine::default();
        command_line.append_switch(
            K_TELEMETRY_EXTENSION_MANUFACTURER_OVERRIDE_FOR_TESTING,
            MANUFACTURER_OVERRIDE,
        );
        registry.apply_command_line_switches_for_testing(
            &Rfc4648Lower,
            &FeatureList::default(),
            &command_line,
        );

        let google_extension_info =
            registry.get_chromeos_extension_info_by_id("gogonhoemckpdpadfnjnpgbjpbjnodgc");
        assert_eq!(
            google_extension_info.pwa_origin.as_deref(),
            Some(GOOGLE_LABS_PWA_ORIGIN)
        );
        assert_eq!(
            google_extension_info.manufacturers,
            manufacturers(&[MANUFACTURER_OVERRIDE])
        );
        assert!(google_extension_info.iwa_id.is_none());

        let hp_extension_info =
            registry.get_chromeos_extension_info_by_id("alnedpmllcfpgldkagbfbjkloonjlfjb");
        assert_eq!(
            hp_extension_info.pwa_origin.as_deref(),
            Some("https://hpcs-appschr.hpcloud.hp.com/*")
        );
        assert_eq!(
            hp_extension_info.manufacturers,
            manufacturers(&[MANUFACTURER_OVERRIDE])
        );
        assert!(hp_extension_info.iwa_id.is_none());
    }

    #[test]
    fn pwa_origin_override() {
        const PWA_ORIGIN_OVERRIDE: &str = "*://pwa.website.com/*";

        let mut registry = default_registry();
        let mut command_line = CommandLine::default();
        command_line.append_switch(
            K_TELEMETRY_EXTENSION_PWA_ORIGIN_OVERRIDE_FOR_TESTING,
            PWA_ORIGIN_OVERRIDE,
        );
        registry.apply_command_line_switches_for_testing(
            &Rfc4648Lower,
            &FeatureList::default(),
            &command_line,
        );

        let google_extension_info =
            registry.get_chromeos_extension_info_by_id("gogonhoemckpdpadfnjnpgbjpbjnodgc");
        assert_eq!(
            google_extension_info.pwa_origin.as_deref(),
            Some(PWA_ORIGIN_OVERRIDE)
        );
        assert_eq!(
            google_extension_info.manufacturers,
            manufacturers(&["HP", "ASUS", "Acer", "Lenovo"])
        );
        assert!(google_extension_info.iwa_id.is_none());

        let hp_extension_info =
            registry.get_chromeos_extension_info_by_id("alnedpmllcfpgldkagbfbjkloonjlfjb");
        assert_eq!(
            hp_extension_info.pwa_origin.as_deref(),
            Some(PWA_ORIGIN_OVERRIDE)
        );
        assert_eq!(hp_extension_info.manufacturers, manufacturers(&["HP"]));
        assert!(hp_extension_info.iwa_id.is_none());
    }

    #[test]
    fn iwa_id_override() {
        const IWA_ID_OVERRIDE: &str = DEV_IWA_ID;

        let mut registry = default_registry();
        let mut command_line = CommandLine::default();
        command_line.append_switch(
            K_TELEMETRY_EXTENSION_IWA_ID_OVERRIDE_FOR_TESTING,
            IWA_ID_OVERRIDE,
        );
        registry.apply_command_line_switches_for_testing(
            &Rfc4648Lower,
            &FeatureList::default(),
            &command_line,
        );

        let google_extension_info =
            registry.get_chromeos_extension_info_by_id("gogonhoemckpdpadfnjnpgbjpbjnodgc");
        assert_eq!(
            google_extension_info.pwa_origin.as_deref(),
            Some(GOOGLE_LABS_PWA_ORIGIN)
        );
        assert_eq!(
            google_extension_info.manufacturers,
            manufacturers(&["HP", "ASUS", "Acer", "Lenovo"])
        );
        assert_eq!(
            google_extension_info
                .iwa_id
                .as_ref()
                .map(SignedWebBundleId::id),
            Some(IWA_ID_OVERRIDE)
        );

        let hp_extension_info =
            registry.get_chromeos_extension_info_by_id("alnedpmllcfpgldkagbfbjkloonjlfjb");
        assert_eq!(
            hp_extension_info.pwa_origin.as_deref(),
            Some("https://hpcs-appschr.hpcloud.hp.com/*")
        );
        assert_eq!(hp_extension_info.manufacturers, manufacturers(&["HP"]));
        assert_eq!(
            hp_extension_info.iwa_id.as_ref().map(SignedWebBundleId::id),
            Some(IWA_ID_OVERRIDE)
        );
    }

    #[test]
    fn is_chromeos_system_extension_provider() {
        let mut registry = default_registry();

        assert!(registry.is_chromeos_system_extension_provider("HP"));
        assert!(registry.is_chromeos_system_extension_provider("ASUS"));
        assert!(registry.is_chromeos_system_extension_provider("Acer"));
        assert!(registry.is_chromeos_system_extension_provider("Lenovo"));

        assert!(!registry.is_chromeos_system_extension_provider("NotAProvider"));
        // "Google" is only for dev extension.
        assert!(!registry.is_chromeos_system_extension_provider("Google"));

        let features = dev_mode_features();
        registry.apply_command_line_switches_for_testing(
            &Rfc4648Lower,
            &features,
            &CommandLine::default(),
        );
        assert!(registry.is_chromeos_system_extension_provider("Google"));
    }

    #[test]
    fn is_3p_diagnostics_iwa_id() {
        let mut registry = default_registry();
        let dev_iwa_id = match SignedWebBundleId::create(&Rfc4648Lower, DEV_IWA_ID) {
            Ok(id) => id,
            Err(error) => panic!("{error}"),
        };
        // The dev IWA ID is only allowed when feature flag is on.
        assert!(!registry.is_3p_diagnostics_iwa_id(&dev_iwa_id));

        let features = dev_mode_features();
        registry.apply_command_line_switches_for_testing(
            &Rfc4648Lower,
            &features,
            &CommandLine::default(),
        );
        assert!(registry.is_3p_diagnostics_iwa_id(&dev_iwa_id));
    }

    #[test]
    fn non_ascii_override_reads_as_empty() {
        let mut registry = default_registry();
        let mut command_line = CommandLine::default();
        command_line.append_switch(
            K_TELEMETRY_EXTENSION_PWA_ORIGIN_OVERRIDE_FOR_TESTING,
            "https://caf\u{e9}.example/*",
        );
        registry.apply_command_line_switches_for_testing(
            &Rfc4648Lower,
            &FeatureList::default(),
            &command_line,
        );

        let google_extension_info =
            registry.get_chromeos_extension_info_by_id("gogonhoemckpdpadfnjnpgbjpbjnodgc");
        assert_eq!(google_extension_info.pwa_origin.as_deref(), Some(""));
    }
}
