// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wifi/network_properties.{h,cc}`.
//!
//! The properties of a WiFi network, parsed from and written to the ONC
//! dictionaries that `components/onc` defines.
//!
//! The SSID is kept as text. A SSID that is not UTF-8 cannot be written to an
//! ONC value here.

use std::collections::BTreeSet;

use chromium_base::strings::hex_encode;
use chromium_base::value::{Dict, Value};
use components_viz_s1::onc_constants::{connection_state, network_config, network_type, wifi};

/// `wifi::Frequency`: a frequency in MHz.
pub type Frequency = i32;
/// `kFrequencyAny`.
pub const FREQUENCY_ANY: Frequency = 0;
/// `kFrequencyUnknown`.
pub const FREQUENCY_UNKNOWN: Frequency = 0;
/// `kFrequency2400`.
pub const FREQUENCY_2400: Frequency = 2400;
/// `kFrequency5000`.
pub const FREQUENCY_5000: Frequency = 5000;

/// `wifi::FrequencySet`.
pub type FrequencySet = BTreeSet<Frequency>;

/// `wifi::NetworkList`.
pub type NetworkList = Vec<NetworkProperties>;

/// `wifi::NetworkProperties`: the properties of a network, as returned by
/// `GetProperties` and `GetVisibleNetworks`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkProperties {
    pub connection_state: String,
    pub guid: String,
    pub name: String,
    pub ssid: String,
    pub bssid: String,
    /// `type`: the network type, which is WiFi for these properties.
    pub r#type: String,
    pub security: String,
    /// Used to pass the password for network creation or connection. It does not
    /// persist once the operation is completed.
    pub password: String,
    /// The signal strength, from 0 to 100.
    pub signal_strength: u32,
    pub auto_connect: bool,
    pub frequency: Frequency,
    pub frequency_set: FrequencySet,
}

impl Default for NetworkProperties {
    fn default() -> Self {
        Self {
            connection_state: connection_state::NOT_CONNECTED.to_owned(),
            guid: String::new(),
            name: String::new(),
            ssid: String::new(),
            bssid: String::new(),
            r#type: String::new(),
            security: wifi::SECURITY_NONE.to_owned(),
            password: String::new(),
            signal_strength: 0,
            auto_connect: false,
            frequency: FREQUENCY_UNKNOWN,
            frequency_set: FrequencySet::new(),
        }
    }
}

impl NetworkProperties {
    /// `ToValue`: the ONC dictionary of the network. `network_list` gives the
    /// subset of the data that the network list expects.
    pub fn to_value(&self, network_list: bool) -> Dict {
        debug_assert_eq!(self.r#type, network_type::WI_FI);
        let mut value = Dict::new();
        set(
            &mut value,
            network_config::GUID,
            Value::String(self.guid.clone()),
        );
        set(
            &mut value,
            network_config::NAME,
            Value::String(self.name.clone()),
        );
        set(
            &mut value,
            network_config::CONNECTION_STATE,
            Value::String(self.connection_state.clone()),
        );
        set(
            &mut value,
            network_config::TYPE,
            Value::String(self.r#type.clone()),
        );
        // For now, all WiFi services are assumed to be connectable.
        set(&mut value, network_config::CONNECTABLE, Value::Bool(true));

        let mut wifi_dict = Dict::new();
        set(
            &mut wifi_dict,
            wifi::SECURITY,
            Value::String(self.security.clone()),
        );
        set(
            &mut wifi_dict,
            wifi::SIGNAL_STRENGTH,
            Value::Int(self.signal_strength as i32),
        );
        // The network list expects a subset of the data.
        if !network_list {
            if self.frequency != FREQUENCY_UNKNOWN {
                set(&mut wifi_dict, wifi::FREQUENCY, Value::Int(self.frequency));
            }
            let frequency_list: Vec<Value> = self
                .frequency_set
                .iter()
                .map(|&frequency| Value::Int(frequency))
                .collect();
            if !frequency_list.is_empty() {
                set(
                    &mut wifi_dict,
                    wifi::FREQUENCY_LIST,
                    Value::List(frequency_list),
                );
            }
            if !self.bssid.is_empty() {
                set(
                    &mut wifi_dict,
                    wifi::BSSID,
                    Value::String(self.bssid.clone()),
                );
            }
            set(&mut wifi_dict, wifi::SSID, Value::String(self.ssid.clone()));
            set(
                &mut wifi_dict,
                wifi::HEX_SSID,
                Value::String(hex_encode(self.ssid.as_bytes())),
            );
        }
        set(&mut value, network_type::WI_FI, Value::Dict(wifi_dict));
        value
    }

    /// `UpdateFromValue`: updates the properties that are set in `value`. Returns
    /// false if the network type is not WiFi, or if there is no WiFi dictionary.
    pub fn update_from_value(&mut self, value: &Dict) -> bool {
        // The network type must be WiFi, if it is given.
        if let Some(network_type_text) = value.get(network_config::TYPE).and_then(Value::as_str) {
            if network_type_text != network_type::WI_FI {
                return false;
            }
            self.r#type = network_type_text.to_owned();
        }
        let Some(wifi_dict) = value.get(network_type::WI_FI).and_then(Value::as_dict) else {
            return false;
        };
        if let Some(name) = value.get(network_config::NAME).and_then(Value::as_str) {
            self.name = name.to_owned();
        }
        if let Some(guid) = value.get(network_config::GUID).and_then(Value::as_str) {
            self.guid = guid.to_owned();
        }
        if let Some(state) = value
            .get(network_config::CONNECTION_STATE)
            .and_then(Value::as_str)
        {
            self.connection_state = state.to_owned();
        }
        if let Some(security) = wifi_dict.get(wifi::SECURITY).and_then(Value::as_str) {
            self.security = security.to_owned();
        }
        if let Some(ssid) = wifi_dict.get(wifi::SSID).and_then(Value::as_str) {
            self.ssid = ssid.to_owned();
        }
        if let Some(password) = wifi_dict.get(wifi::PASSPHRASE).and_then(Value::as_str) {
            self.password = password.to_owned();
        }
        if let Some(auto_connect) = wifi_dict.get(wifi::AUTO_CONNECT).and_then(Value::as_bool) {
            self.auto_connect = auto_connect;
        }
        true
    }

    /// `MacAddressAsString`: a MAC address as `xx:xx:xx:xx:xx:xx`, in lower case.
    pub fn mac_address_as_string(mac_as_int: &[u8; 6]) -> String {
        let [a, b, c, d, e, f] = *mac_as_int;
        format!("{a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{f:02x}")
    }

    /// `OrderByType`: the order of the networks for the network list. Networks
    /// are ordered by connection state, then by type (ethernet first, then the
    /// others in descending order of name), then by GUID.
    pub fn order_by_type(l: &NetworkProperties, r: &NetworkProperties) -> bool {
        if l.connection_state != r.connection_state {
            return l.connection_state < r.connection_state;
        }
        // The browser tests expect this order of network types:
        // ethernet < wifi < vpn < cellular.
        if l.r#type == r.r#type {
            return l.guid < r.guid;
        }
        if l.r#type == network_type::ETHERNET {
            return true;
        }
        if r.r#type == network_type::ETHERNET {
            return false;
        }
        l.r#type > r.r#type
    }
}

/// Sets `key` in `dict`, replacing any value there.
fn set(dict: &mut Dict, key: &str, value: Value) {
    dict.insert(key.to_owned(), value);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wifi_network(guid: &str, state: &str) -> NetworkProperties {
        NetworkProperties {
            guid: guid.to_owned(),
            connection_state: state.to_owned(),
            r#type: network_type::WI_FI.to_owned(),
            ..NetworkProperties::default()
        }
    }

    #[test]
    fn default_is_a_not_connected_open_network() {
        let network = NetworkProperties::default();
        assert_eq!(network.connection_state, connection_state::NOT_CONNECTED);
        assert_eq!(network.security, wifi::SECURITY_NONE);
        assert_eq!(network.frequency, FREQUENCY_UNKNOWN);
        assert!(!network.auto_connect);
    }

    #[test]
    fn to_value_writes_the_wifi_dictionary() {
        let mut network = wifi_network("guid", connection_state::CONNECTED);
        network.name = "name".to_owned();
        network.ssid = "ssid".to_owned();
        network.signal_strength = 70;
        network.frequency = FREQUENCY_5000;
        network.frequency_set = BTreeSet::from([FREQUENCY_2400, FREQUENCY_5000]);
        network.bssid = "00:11:22:33:44:55".to_owned();

        let value = network.to_value(false);
        assert_eq!(
            value.get(network_config::GUID).and_then(Value::as_str),
            Some("guid")
        );
        assert_eq!(
            value.get(network_config::CONNECTABLE),
            Some(&Value::Bool(true))
        );
        let wifi_dict = value
            .get(network_type::WI_FI)
            .and_then(Value::as_dict)
            .expect("a WiFi dictionary");
        assert_eq!(wifi_dict.get(wifi::SIGNAL_STRENGTH), Some(&Value::Int(70)));
        assert_eq!(wifi_dict.get(wifi::FREQUENCY), Some(&Value::Int(5000)));
        assert_eq!(
            wifi_dict.get(wifi::FREQUENCY_LIST),
            Some(&Value::List(vec![Value::Int(2400), Value::Int(5000)]))
        );
        assert_eq!(
            wifi_dict.get(wifi::HEX_SSID),
            Some(&Value::String("73736964".to_owned()))
        );

        // The network list gets only the subset of the data.
        let list_value = network.to_value(true);
        let list_wifi = list_value
            .get(network_type::WI_FI)
            .and_then(Value::as_dict)
            .expect("a WiFi dictionary");
        assert!(!list_wifi.contains_key(wifi::SSID));
        assert!(!list_wifi.contains_key(wifi::FREQUENCY_LIST));
    }

    #[test]
    fn update_from_value_sets_only_the_given_properties() {
        let mut network = wifi_network("old", connection_state::NOT_CONNECTED);
        let mut wifi_dict = Dict::new();
        wifi_dict.insert(wifi::SSID.to_owned(), Value::String("ssid".to_owned()));
        wifi_dict.insert(
            wifi::PASSPHRASE.to_owned(),
            Value::String("secret".to_owned()),
        );
        wifi_dict.insert(wifi::AUTO_CONNECT.to_owned(), Value::Bool(true));
        let mut value = Dict::new();
        value.insert(
            network_config::TYPE.to_owned(),
            Value::String(network_type::WI_FI.to_owned()),
        );
        value.insert(network_type::WI_FI.to_owned(), Value::Dict(wifi_dict));

        assert!(network.update_from_value(&value));
        assert_eq!(network.guid, "old");
        assert_eq!(network.ssid, "ssid");
        assert_eq!(network.password, "secret");
        assert!(network.auto_connect);
    }

    #[test]
    fn update_from_value_rejects_other_types_and_missing_wifi() {
        let mut network = NetworkProperties::default();
        let mut other = Dict::new();
        other.insert(
            network_config::TYPE.to_owned(),
            Value::String(network_type::ETHERNET.to_owned()),
        );
        assert!(!network.update_from_value(&other));

        assert!(!network.update_from_value(&Dict::new()));
    }

    #[test]
    fn mac_address_is_written_in_lower_case() {
        assert_eq!(
            NetworkProperties::mac_address_as_string(&[0x0a, 0xbc, 0x00, 0x01, 0x02, 0xff]),
            "0a:bc:00:01:02:ff"
        );
    }

    #[test]
    fn order_by_type_puts_ethernet_first_and_then_descending_types() {
        let ethernet = NetworkProperties {
            connection_state: connection_state::CONNECTED.to_owned(),
            r#type: network_type::ETHERNET.to_owned(),
            ..NetworkProperties::default()
        };
        let wifi_network_a = wifi_network("a", connection_state::CONNECTED);
        let wifi_network_b = wifi_network("b", connection_state::CONNECTED);
        assert!(NetworkProperties::order_by_type(&ethernet, &wifi_network_a));
        assert!(!NetworkProperties::order_by_type(
            &wifi_network_a,
            &ethernet
        ));
        assert!(NetworkProperties::order_by_type(
            &wifi_network_a,
            &wifi_network_b
        ));
        // The connection state is compared first, as text: "Connected" sorts
        // before "Connecting".
        let connecting = wifi_network("z", connection_state::CONNECTING);
        assert!(NetworkProperties::order_by_type(
            &wifi_network_a,
            &connecting
        ));
        assert!(!NetworkProperties::order_by_type(
            &connecting,
            &wifi_network_a
        ));
    }
}
