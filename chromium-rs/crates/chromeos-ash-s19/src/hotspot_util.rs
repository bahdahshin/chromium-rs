// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/hotspot_util.h` and `.cc`.
//!
//! The C++ compares and builds shill strings from `shill::k...` constants of
//! `third_party/cros_system_api/dbus/shill/dbus-constants.h`. That header is not
//! in the source tree of this port, so the values are not known here. The
//! functions take them in a [`ShillTetheringNames`] that the caller fills in.
//! Every name is a field, so no value is assumed.
//!
//! The C++ `NET_LOG(ERROR)` calls are left out (logging is not ported).

use std::collections::BTreeMap;

use chromium_base::strings::hex_encode;
use chromium_base::value::{Dict, Value};
use chromium_mojom::chromeos::ash::services::hotspot_config::public::mojom::cros_hotspot_config::{
    DisableReason, HotspotConfig, HotspotControlResult, HotspotState, WiFiBand, WiFiSecurityMode,
};

/// The shill strings that this file compares with or writes. Each field is the
/// C++ constant of the same meaning, named in the field's doc comment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShillTetheringNames {
    /// `shill::kBand2GHz`.
    pub band_2ghz: String,
    /// `shill::kBandAll`.
    pub band_all: String,
    /// `shill::kSecurityWpa2`.
    pub security_wpa2: String,
    /// `shill::kSecurityWpa3`.
    pub security_wpa3: String,
    /// `shill::kSecurityWpa2Wpa3`.
    pub security_wpa2_wpa3: String,
    /// `shill::kTetheringStateActive`.
    pub state_active: String,
    /// `shill::kTetheringStateIdle`.
    pub state_idle: String,
    /// `shill::kTetheringStateStarting`.
    pub state_starting: String,
    /// `shill::kTetheringStateRestarting`.
    pub state_restarting: String,
    /// `shill::kTetheringStateStopping`.
    pub state_stopping: String,
    /// `shill::kTetheringIdleReasonInactive`.
    pub idle_reason_inactive: String,
    /// `shill::kTetheringIdleReasonUpstreamDisconnect`.
    pub idle_reason_upstream_disconnect: String,
    /// `shill::kTetheringIdleReasonError`.
    pub idle_reason_error: String,
    /// `shill::kTetheringIdleReasonSuspend`.
    pub idle_reason_suspend: String,
    /// `shill::kTetheringIdleReasonUserExit`.
    pub idle_reason_user_exit: String,
    /// `shill::kTetheringIdleReasonClientStop`.
    pub idle_reason_client_stop: String,
    /// `shill::kTetheringIdleReasonConfigChange`.
    pub idle_reason_config_change: String,
    /// `shill::kTetheringIdleReasonUpstreamNoInternet`.
    pub idle_reason_upstream_no_internet: String,
    /// `shill::kTetheringIdleReasonDownstreamLinkDisconnect`.
    pub idle_reason_downstream_link_disconnect: String,
    /// `shill::kTetheringIdleReasonDownstreamNetworkDisconnect`.
    pub idle_reason_downstream_network_disconnect: String,
    /// `shill::kTetheringIdleReasonStartTimeout`.
    pub idle_reason_start_timeout: String,
    /// `shill::kTetheringIdleReasonUpstreamNotAvailable`.
    pub idle_reason_upstream_not_available: String,
    /// `shill::kTetheringIdleReasonResourceBusy`.
    pub idle_reason_resource_busy: String,
    /// `shill::kTetheringConfAutoDisableProperty`.
    pub conf_auto_disable_property: String,
    /// `shill::kTetheringConfBandProperty`.
    pub conf_band_property: String,
    /// `shill::kTetheringConfSecurityProperty`.
    pub conf_security_property: String,
    /// `shill::kTetheringConfSSIDProperty`.
    pub conf_ssid_property: String,
    /// `shill::kTetheringConfPassphraseProperty`.
    pub conf_passphrase_property: String,
    /// `shill::kTetheringConfMARProperty`.
    pub conf_mar_property: String,
    /// `shill::kTetheringEnableResultSuccess`.
    pub enable_result_success: String,
    /// `shill::kTetheringEnableResultInvalidProperties`.
    pub enable_result_invalid_properties: String,
    /// `shill::kTetheringEnableResultUpstreamNotAvailable`.
    pub enable_result_upstream_not_available: String,
    /// `shill::kTetheringEnableResultNetworkSetupFailure`.
    pub enable_result_network_setup_failure: String,
    /// `shill::kTetheringEnableResultDownstreamWiFiFailure`.
    pub enable_result_downstream_wifi_failure: String,
    /// `shill::kTetheringEnableResultUpstreamFailure`.
    pub enable_result_upstream_failure: String,
    /// `shill::kTetheringEnableResultWrongState`.
    pub enable_result_wrong_state: String,
    /// `shill::kTetheringEnableResultAbort`.
    pub enable_result_abort: String,
    /// `shill::kTetheringEnableResultNotAllowed`.
    pub enable_result_not_allowed: String,
    /// `shill::kTetheringEnableResultBusy`.
    pub enable_result_busy: String,
    /// `shill::kTetheringEnableResultConcurrencyNotSupported`.
    pub enable_result_concurrency_not_supported: String,
    /// `shill::kTetheringEnableResultFailure`.
    pub enable_result_failure: String,
}

/// `ShillBandToMojom` (anonymous namespace).
fn shill_band_to_mojom(names: &ShillTetheringNames, shill_band: &str) -> WiFiBand {
    if shill_band == names.band_2ghz {
        return WiFiBand::k2_4GHz;
    }
    if shill_band == names.band_all {
        return WiFiBand::kAutoChoose;
    }
    WiFiBand::kAutoChoose
}

/// `MojomBandToString` (anonymous namespace).
fn mojom_band_to_string(names: &ShillTetheringNames, mojom_band: WiFiBand) -> String {
    match mojom_band {
        WiFiBand::k2_4GHz => names.band_2ghz.clone(),
        WiFiBand::kAutoChoose => names.band_all.clone(),
    }
}

/// `MojomSecurityToString` (anonymous namespace).
fn mojom_security_to_string(
    names: &ShillTetheringNames,
    mojom_security: WiFiSecurityMode,
) -> String {
    match mojom_security {
        WiFiSecurityMode::kWpa2 => names.security_wpa2.clone(),
        WiFiSecurityMode::kWpa3 => names.security_wpa3.clone(),
        WiFiSecurityMode::kWpa2Wpa3 => names.security_wpa2_wpa3.clone(),
    }
}

/// `HexDecode` (anonymous namespace): `base::HexStringToString`.
///
/// The C++ writes each byte pair as it is read, so an invalid pair after some
/// valid ones keeps the bytes before it. An empty or odd-length input gives an
/// empty result. The C++ `std::string` holds any bytes; here the bytes are
/// decoded as UTF-8 with U+FFFD for each invalid sequence, since the mojom
/// `ssid` field is a `String`.
fn hex_decode_string(hex_ssid: &str) -> String {
    let bytes = hex_string_to_bytes_partial(hex_ssid);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `base::internal::HexStringToByteContainer`: writes the pairs that decode,
/// and stops at the first pair that does not.
fn hex_string_to_bytes_partial(input: &str) -> Vec<u8> {
    let digits = input.as_bytes();
    let mut out = Vec::new();
    if digits.is_empty() || !digits.len().is_multiple_of(2) {
        return out;
    }
    for pair in digits.chunks_exact(2) {
        let msb = hex_digit(pair[0]);
        let lsb = hex_digit(pair[1]);
        match (msb, lsb) {
            (Some(msb), Some(lsb)) => out.push((msb << 4) | lsb),
            _ => break,
        }
    }
    out
}

fn hex_digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// `ShillTetheringStateToMojomState`.
pub fn shill_tethering_state_to_mojom_state(
    names: &ShillTetheringNames,
    shill_state: &str,
) -> HotspotState {
    if shill_state == names.state_active {
        return HotspotState::kEnabled;
    }
    if shill_state == names.state_idle {
        return HotspotState::kDisabled;
    }
    if shill_state == names.state_starting || shill_state == names.state_restarting {
        return HotspotState::kEnabling;
    }
    if shill_state == names.state_stopping {
        return HotspotState::kDisabling;
    }
    HotspotState::kDisabled
}

/// `ShillTetheringIdleReasonToMojomState`.
pub fn shill_tethering_idle_reason_to_mojom_state(
    names: &ShillTetheringNames,
    idle_reason: &str,
) -> DisableReason {
    if idle_reason == names.idle_reason_inactive {
        return DisableReason::kAutoDisabled;
    }
    if idle_reason == names.idle_reason_upstream_disconnect {
        return DisableReason::kUpstreamNetworkNotAvailable;
    }
    if idle_reason == names.idle_reason_error {
        return DisableReason::kInternalError;
    }
    if idle_reason == names.idle_reason_suspend {
        return DisableReason::kSuspended;
    }
    if idle_reason == names.idle_reason_user_exit || idle_reason == names.idle_reason_client_stop {
        return DisableReason::kUserInitiated;
    }
    if idle_reason == names.idle_reason_config_change {
        return DisableReason::kRestart;
    }
    if idle_reason == names.idle_reason_upstream_no_internet {
        return DisableReason::kUpstreamNoInternet;
    }
    if idle_reason == names.idle_reason_downstream_link_disconnect {
        return DisableReason::kDownstreamLinkDisconnect;
    }
    if idle_reason == names.idle_reason_downstream_network_disconnect {
        return DisableReason::kDownstreamNetworkDisconnect;
    }
    if idle_reason == names.idle_reason_start_timeout {
        return DisableReason::kStartTimeout;
    }
    if idle_reason == names.idle_reason_upstream_not_available {
        return DisableReason::kUpstreamNotAvailable;
    }
    if idle_reason == names.idle_reason_resource_busy {
        return DisableReason::kResourceBusy;
    }
    DisableReason::kUnknownError
}

/// `ShillSecurityToMojom`.
pub fn shill_security_to_mojom(
    names: &ShillTetheringNames,
    shill_security: &str,
) -> WiFiSecurityMode {
    if shill_security == names.security_wpa2 {
        return WiFiSecurityMode::kWpa2;
    }
    if shill_security == names.security_wpa3 {
        return WiFiSecurityMode::kWpa3;
    }
    if shill_security == names.security_wpa2_wpa3 {
        return WiFiSecurityMode::kWpa2Wpa3;
    }
    WiFiSecurityMode::kWpa2
}

/// `ShillTetheringConfigToMojomConfig`. Missing or wrongly typed entries take
/// the defaults that the C++ uses: `auto_disable` and `bssid_randomization`
/// default to true, the band to auto choose, the security to WPA2, and the
/// strings to empty.
pub fn shill_tethering_config_to_mojom_config(
    names: &ShillTetheringNames,
    shill_tethering_config: &Dict,
) -> HotspotConfig {
    let auto_disable = find_bool(shill_tethering_config, &names.conf_auto_disable_property);
    let band = match find_string(shill_tethering_config, &names.conf_band_property) {
        None => WiFiBand::kAutoChoose,
        Some(wifi_band) => shill_band_to_mojom(names, wifi_band),
    };
    let security = match find_string(shill_tethering_config, &names.conf_security_property) {
        None => WiFiSecurityMode::kWpa2,
        Some(security) => shill_security_to_mojom(names, security),
    };
    let ssid = match find_string(shill_tethering_config, &names.conf_ssid_property) {
        None => String::new(),
        Some(ssid) => hex_decode_string(ssid),
    };
    let passphrase = find_string(shill_tethering_config, &names.conf_passphrase_property)
        .map(str::to_owned)
        .unwrap_or_default();
    // Default to true for privacy concern, specifically, to lower the possibility
    // of a user tracking.
    let bssid_randomization = find_bool(shill_tethering_config, &names.conf_mar_property);
    HotspotConfig {
        auto_disable: auto_disable.unwrap_or(true),
        security,
        band,
        ssid,
        passphrase,
        bssid_randomization: bssid_randomization.unwrap_or(true),
    }
}

/// `MojomConfigToShillConfig`. The C++ takes a `HotspotConfigPtr`, which must not
/// be null; here the config is a reference.
pub fn mojom_config_to_shill_config(
    names: &ShillTetheringNames,
    mojom_config: &HotspotConfig,
) -> Dict {
    let mut result: Dict = BTreeMap::new();
    result.insert(
        names.conf_auto_disable_property.clone(),
        Value::Bool(mojom_config.auto_disable),
    );
    result.insert(
        names.conf_band_property.clone(),
        Value::String(mojom_band_to_string(names, mojom_config.band)),
    );
    result.insert(
        names.conf_security_property.clone(),
        Value::String(mojom_security_to_string(names, mojom_config.security)),
    );
    result.insert(
        names.conf_ssid_property.clone(),
        Value::String(hex_encode(mojom_config.ssid.as_bytes())),
    );
    result.insert(
        names.conf_passphrase_property.clone(),
        Value::String(mojom_config.passphrase.clone()),
    );
    result.insert(
        names.conf_mar_property.clone(),
        Value::Bool(mojom_config.bssid_randomization),
    );
    result
}

/// `SetTetheringEnabledResultToMojom`.
pub fn set_tethering_enabled_result_to_mojom(
    names: &ShillTetheringNames,
    shill_enabled_result: &str,
) -> HotspotControlResult {
    let r = shill_enabled_result;
    if r == names.enable_result_success {
        return HotspotControlResult::kSuccess;
    }
    if r == names.enable_result_invalid_properties {
        return HotspotControlResult::kInvalidConfiguration;
    }
    if r == names.enable_result_upstream_not_available {
        return HotspotControlResult::kUpstreamNotAvailable;
    }
    if r == names.enable_result_network_setup_failure {
        return HotspotControlResult::kNetworkSetupFailure;
    }
    if r == names.enable_result_downstream_wifi_failure {
        return HotspotControlResult::kDownstreamWifiFailure;
    }
    if r == names.enable_result_upstream_failure {
        return HotspotControlResult::kUpstreamFailure;
    }
    if r == names.enable_result_wrong_state {
        return HotspotControlResult::kAlreadyFulfilled;
    }
    if r == names.enable_result_abort {
        return HotspotControlResult::kAborted;
    }
    if r == names.enable_result_not_allowed {
        return HotspotControlResult::kNotAllowed;
    }
    if r == names.enable_result_busy {
        return HotspotControlResult::kBusy;
    }
    if r == names.enable_result_concurrency_not_supported {
        return HotspotControlResult::kConcurrencyNotSupported;
    }
    if r == names.enable_result_failure {
        return HotspotControlResult::kOperationFailure;
    }
    HotspotControlResult::kUnknownFailure
}

/// `base::DictValue::FindBool`: only a boolean value is found.
fn find_bool(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key).and_then(Value::as_bool)
}

/// `base::DictValue::FindString`: only a string value is found.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test values only. They are not the shill constants, which are not in the
    /// source tree.
    fn names() -> ShillTetheringNames {
        ShillTetheringNames {
            band_2ghz: "b2".into(),
            band_all: "ball".into(),
            security_wpa2: "w2".into(),
            security_wpa3: "w3".into(),
            security_wpa2_wpa3: "w23".into(),
            state_active: "active".into(),
            state_idle: "idle".into(),
            state_starting: "starting".into(),
            state_restarting: "restarting".into(),
            state_stopping: "stopping".into(),
            idle_reason_inactive: "inactive".into(),
            idle_reason_upstream_disconnect: "updisc".into(),
            idle_reason_error: "error".into(),
            idle_reason_suspend: "suspend".into(),
            idle_reason_user_exit: "userexit".into(),
            idle_reason_client_stop: "clientstop".into(),
            idle_reason_config_change: "configchange".into(),
            idle_reason_upstream_no_internet: "upnoint".into(),
            idle_reason_downstream_link_disconnect: "dllink".into(),
            idle_reason_downstream_network_disconnect: "dlnet".into(),
            idle_reason_start_timeout: "starttimeout".into(),
            idle_reason_upstream_not_available: "upna".into(),
            idle_reason_resource_busy: "busy".into(),
            conf_auto_disable_property: "ad".into(),
            conf_band_property: "band".into(),
            conf_security_property: "sec".into(),
            conf_ssid_property: "ssid".into(),
            conf_passphrase_property: "pass".into(),
            conf_mar_property: "mar".into(),
            enable_result_success: "ok".into(),
            enable_result_invalid_properties: "invalid".into(),
            enable_result_upstream_not_available: "upna2".into(),
            enable_result_network_setup_failure: "nsf".into(),
            enable_result_downstream_wifi_failure: "dwf".into(),
            enable_result_upstream_failure: "uf".into(),
            enable_result_wrong_state: "wrongstate".into(),
            enable_result_abort: "abort".into(),
            enable_result_not_allowed: "notallowed".into(),
            enable_result_busy: "busy2".into(),
            enable_result_concurrency_not_supported: "cns".into(),
            enable_result_failure: "fail".into(),
        }
    }

    #[test]
    fn state_mapping() {
        let n = names();
        assert_eq!(
            shill_tethering_state_to_mojom_state(&n, "active"),
            HotspotState::kEnabled
        );
        assert_eq!(
            shill_tethering_state_to_mojom_state(&n, "restarting"),
            HotspotState::kEnabling
        );
        assert_eq!(
            shill_tethering_state_to_mojom_state(&n, "stopping"),
            HotspotState::kDisabling
        );
        assert_eq!(
            shill_tethering_state_to_mojom_state(&n, "unknown"),
            HotspotState::kDisabled
        );
    }

    #[test]
    fn idle_reason_mapping() {
        let n = names();
        assert_eq!(
            shill_tethering_idle_reason_to_mojom_state(&n, "userexit"),
            DisableReason::kUserInitiated
        );
        assert_eq!(
            shill_tethering_idle_reason_to_mojom_state(&n, "clientstop"),
            DisableReason::kUserInitiated
        );
        assert_eq!(
            shill_tethering_idle_reason_to_mojom_state(&n, "nope"),
            DisableReason::kUnknownError
        );
    }

    #[test]
    fn enable_result_mapping() {
        let n = names();
        assert_eq!(
            set_tethering_enabled_result_to_mojom(&n, "wrongstate"),
            HotspotControlResult::kAlreadyFulfilled
        );
        assert_eq!(
            set_tethering_enabled_result_to_mojom(&n, "nope"),
            HotspotControlResult::kUnknownFailure
        );
    }

    #[test]
    fn hex_decode_keeps_bytes_before_a_bad_pair() {
        assert_eq!(hex_decode_string("4142"), "AB");
        assert_eq!(hex_decode_string("41zz"), "A");
        assert_eq!(hex_decode_string("zz41"), "");
        assert_eq!(hex_decode_string("414"), "");
        assert_eq!(hex_decode_string(""), "");
    }

    #[test]
    fn config_defaults_when_missing() {
        let n = names();
        let config = shill_tethering_config_to_mojom_config(&n, &BTreeMap::new());
        assert!(config.auto_disable);
        assert!(config.bssid_randomization);
        assert_eq!(config.band, WiFiBand::kAutoChoose);
        assert_eq!(config.security, WiFiSecurityMode::kWpa2);
        assert_eq!(config.ssid, "");
        assert_eq!(config.passphrase, "");
    }

    #[test]
    fn config_round_trip() {
        let n = names();
        let config = HotspotConfig {
            auto_disable: false,
            security: WiFiSecurityMode::kWpa3,
            band: WiFiBand::k2_4GHz,
            ssid: "Hi".into(),
            passphrase: "secret".into(),
            bssid_randomization: false,
        };
        let shill = mojom_config_to_shill_config(&n, &config);
        assert_eq!(shill.get("ssid"), Some(&Value::String("4869".into())));
        assert_eq!(shill.get("band"), Some(&Value::String("b2".into())));
        assert_eq!(shill_tethering_config_to_mojom_config(&n, &shill), config);
    }

    #[test]
    fn wrong_type_is_treated_as_missing() {
        let n = names();
        let mut dict: Dict = BTreeMap::new();
        dict.insert("ad".into(), Value::String("false".into()));
        let config = shill_tethering_config_to_mojom_config(&n, &dict);
        assert!(config.auto_disable);
    }
}
