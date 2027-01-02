// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/diagnostics/networking_log.{h,cc}`.
//!
//! The time of each event is formatted with [`TimeFormatter`], as the C++ uses
//! `base::TimeFormatShortDateAndTime`. The `mojom::Network` types are in
//! [`super::networking_mojom`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::time::Clock;

use super::async_log::{AsyncLog, SequencedTaskRunner};
use super::networking_mojom::{
    AuthenticationType, CellularStateProperties, EthernetStateProperties, IpConfigProperties,
    LockType, Network, NetworkState, NetworkType, NetworkTypeProperties, RoamingState,
    SecurityType, WiFiStateProperties,
};
use super::time_format::{get_current_date_time_as_string, TimeFormatter};

const NEWLINE: &str = "\n";
const NETWORKING_INFO_SECTION_NAME: &str = "--- Network Info ---";
const NETWORK_EVENTS_SECTION_NAME: &str = "--- Network Events ---";
const NETWORK_NAME_TITLE: &str = "Name: ";
const NETWORK_TYPE_TITLE: &str = "Type: ";
const NETWORK_STATE_TITLE: &str = "State: ";
const ACTIVE_TITLE: &str = "Active: ";
const MAC_ADDRESS_TITLE: &str = "MAC Address: ";
const CELLULAR_ICCID_TITLE: &str = "ICCID: ";
const CELLULAR_EID_TITLE: &str = "EID: ";
const CELLULAR_NETWORK_TECHNOLOGY_TITLE: &str = "Technology: ";
const CELLULAR_ROAMING_TITLE: &str = "Roaming: ";
const CELLULAR_ROAMING_STATE_TITLE: &str = "Roaming State: ";
const CELLULAR_SIGNAL_STRENGTH_TITLE: &str = "Signal Strength: ";
const CELLULAR_SIM_LOCKED_TITLE: &str = "SIM Locked: ";
const CELLULAR_LOCK_TYPE_TITLE: &str = "SIM Lock Type: ";
const ETHERNET_AUTHENTICATION_TITLE: &str = "Authentication: ";
const WIFI_SIGNAL_STRENGTH_TITLE: &str = "Signal Strength: ";
const WIFI_FREQUENCY_TITLE: &str = "Frequency: ";
const WIFI_SSID_TITLE: &str = "SSID: ";
const WIFI_BSSID_TITLE: &str = "BSSID: ";
const SECURITY_TITLE: &str = "Security: ";
const NAME_SERVERS_TITLE: &str = "Name Servers: ";
const GATEWAY_TITLE: &str = "Gateway: ";
const IP_ADDRESS_TITLE: &str = "IP Address: ";
const SUBNET_MASK_TITLE: &str = "Subnet Mask: ";
const EVENT_LOG_FILENAME: &str = "network_events.log";

/// The subnet mask of `prefix` bits, as dotted decimal. A prefix of 0 is
/// handled by the caller. Shifts outside 0..32 give the mask 0.0.0.0.
fn get_subnet_mask(prefix: i32) -> String {
    let shift = 32_i64 - i64::from(prefix);
    let mask = u32::try_from(shift)
        .ok()
        .and_then(|shift| u32::MAX.checked_shl(shift))
        .unwrap_or(0);
    [
        mask >> 24,
        (mask >> 16) & 0xFF,
        (mask >> 8) & 0xFF,
        mask & 0xFF,
    ]
    .iter()
    .map(u32::to_string)
    .collect::<Vec<_>>()
    .join(".")
}

fn get_security_type(security: SecurityType) -> &'static str {
    match security {
        SecurityType::None => "None",
        SecurityType::Wep8021x | SecurityType::WpaEap => "EAP",
        SecurityType::WepPsk => "WEP",
        SecurityType::WpaPsk => "PSK (WPA or RSN)",
    }
}

/// The SSID of a WiFi network, or "" if it has no WiFi properties.
fn get_ssid(network: &Network) -> &str {
    debug_assert!(network.network_type == NetworkType::WiFi);
    wifi_properties(network).map_or("", |wifi| wifi.ssid.as_str())
}

/// The BSSID of a WiFi network, or "" if it has no WiFi properties.
fn get_bssid(network: &Network) -> &str {
    debug_assert!(network.network_type == NetworkType::WiFi);
    wifi_properties(network).map_or("", |wifi| wifi.bssid.as_str())
}

fn wifi_properties(network: &Network) -> Option<&WiFiStateProperties> {
    match &network.type_properties {
        Some(NetworkTypeProperties::WiFi(wifi)) => Some(wifi),
        _ => None,
    }
}

fn has_joined_wifi_network(old_state: &Network, new_state: &Network) -> bool {
    let old_ssid = get_ssid(old_state);
    old_ssid.is_empty() && (old_ssid != get_ssid(new_state))
}

fn has_left_wifi_network(old_state: &Network, new_state: &Network) -> bool {
    let new_ssid = get_ssid(new_state);
    new_ssid.is_empty() && (new_ssid != get_ssid(old_state))
}

fn has_roamed_access_point(old_state: &Network, new_state: &Network) -> bool {
    let new_ssid = get_ssid(new_state);
    !new_ssid.is_empty()
        && (new_ssid == get_ssid(old_state))
        && (get_bssid(old_state) != get_bssid(new_state))
}

fn add_wifi_info_to_log(wifi: &WiFiStateProperties, output: &mut String) {
    output.push_str(&format!(
        "{WIFI_SIGNAL_STRENGTH_TITLE}{}{NEWLINE}{WIFI_FREQUENCY_TITLE}{}{NEWLINE}\
         {WIFI_SSID_TITLE}{}{NEWLINE}{WIFI_BSSID_TITLE}{}{NEWLINE}{SECURITY_TITLE}{}{NEWLINE}",
        wifi.signal_strength,
        wifi.frequency,
        wifi.ssid,
        wifi.bssid,
        get_security_type(wifi.security),
    ));
}

fn get_bool_as_string(value: bool) -> &'static str {
    if value {
        "True"
    } else {
        "False"
    }
}

fn get_cellular_roaming_state(state: RoamingState) -> &'static str {
    match state {
        RoamingState::None => "None",
        RoamingState::Home => "Home",
        RoamingState::Roaming => "Roaming",
    }
}

fn get_cellular_lock_type(lock_type: LockType) -> &'static str {
    match lock_type {
        LockType::None => "None",
        LockType::SimPin => "sim-pin",
        LockType::SimPuk => "sim-puk",
        LockType::NetworkPin => "network-pin",
    }
}

fn add_cellular_info_to_log(cellular: &CellularStateProperties, output: &mut String) {
    output.push_str(&format!(
        "{CELLULAR_ICCID_TITLE}{}{NEWLINE}{CELLULAR_EID_TITLE}{}{NEWLINE}\
         {CELLULAR_NETWORK_TECHNOLOGY_TITLE}{}{NEWLINE}{CELLULAR_ROAMING_TITLE}{}{NEWLINE}\
         {CELLULAR_ROAMING_STATE_TITLE}{}{NEWLINE}{CELLULAR_SIGNAL_STRENGTH_TITLE}{}{NEWLINE}\
         {CELLULAR_SIM_LOCKED_TITLE}{}{NEWLINE}{CELLULAR_LOCK_TYPE_TITLE}{}{NEWLINE}",
        cellular.iccid,
        cellular.eid,
        cellular.network_technology,
        get_bool_as_string(cellular.roaming),
        get_cellular_roaming_state(cellular.roaming_state),
        cellular.signal_strength,
        get_bool_as_string(cellular.sim_locked),
        get_cellular_lock_type(cellular.lock_type),
    ));
}

fn get_ethernet_authentication_type(authentication: AuthenticationType) -> &'static str {
    match authentication {
        AuthenticationType::None => "None",
        AuthenticationType::K8021x => "EAP",
    }
}

/// Adds the lines of the type properties. The properties must match the
/// network type, else nothing is added.
fn add_type_properties_to_log(
    type_properties: &NetworkTypeProperties,
    network_type: NetworkType,
    output: &mut String,
) {
    match (network_type, type_properties) {
        (NetworkType::WiFi, NetworkTypeProperties::WiFi(wifi)) => {
            add_wifi_info_to_log(wifi, output)
        }
        (NetworkType::Cellular, NetworkTypeProperties::Cellular(cellular)) => {
            add_cellular_info_to_log(cellular, output)
        }
        (NetworkType::Ethernet, NetworkTypeProperties::Ethernet(ethernet)) => {
            add_ethernet_info_to_log(ethernet, output)
        }
        _ => {}
    }
}

fn add_ethernet_info_to_log(ethernet: &EthernetStateProperties, output: &mut String) {
    output.push_str(&format!(
        "{ETHERNET_AUTHENTICATION_TITLE}{}{NEWLINE}",
        get_ethernet_authentication_type(ethernet.authentication)
    ));
}

fn add_ip_config_properties_to_log(ip_config: &IpConfigProperties, output: &mut String) {
    let name_servers = ip_config
        .name_servers
        .as_deref()
        .unwrap_or_default()
        .join(", ");
    // A routing prefix can not be 0, 0 indicates an unset value.
    let subnet_mask = if ip_config.routing_prefix != 0 {
        get_subnet_mask(ip_config.routing_prefix)
    } else {
        String::new()
    };
    output.push_str(&format!(
        "{GATEWAY_TITLE}{}{NEWLINE}{IP_ADDRESS_TITLE}{}{NEWLINE}\
         {NAME_SERVERS_TITLE}{name_servers}{NEWLINE}{SUBNET_MASK_TITLE}{subnet_mask}{NEWLINE}",
        ip_config.gateway.as_deref().unwrap_or(""),
        ip_config.ip_address.as_deref().unwrap_or(""),
    ));
}

fn get_network_state_string(state: NetworkState) -> &'static str {
    match state {
        NetworkState::Online => "Online",
        NetworkState::Connected => "Connected",
        NetworkState::Connecting => "Connecting",
        NetworkState::NotConnected => "Not Connected",
        NetworkState::Disabled => "Disabled",
        NetworkState::Portal => "Portal",
    }
}

/// # Panics
///
/// Panics for [`NetworkType::Unsupported`], as `NOTREACHED()` does in C++.
fn get_network_type(network_type: NetworkType) -> &'static str {
    match network_type {
        NetworkType::WiFi => "WiFi",
        NetworkType::Cellular => "Cellular",
        NetworkType::Ethernet => "Ethernet",
        NetworkType::Unsupported => panic!("NOTREACHED: unsupported network type"),
    }
}

/// Logs the history of the networks, and their current state.
pub struct NetworkingLog {
    event_log_path: PathBuf,
    event_log: AsyncLog,
    clock: Rc<dyn Clock>,
    formatter: Rc<dyn TimeFormatter>,
    active_guid: String,
    /// Latest state of each network, by observer guid.
    latest_network_states: BTreeMap<String, Network>,
    update_network_list_call_count_for_testing: usize,
}

impl NetworkingLog {
    /// Creates a log in `log_base_path`. The events are written on a background
    /// thread.
    pub fn new(
        log_base_path: &Path,
        clock: Rc<dyn Clock>,
        formatter: Rc<dyn TimeFormatter>,
    ) -> Self {
        let event_log_path = log_base_path.join(EVENT_LOG_FILENAME);
        Self {
            event_log: AsyncLog::new(event_log_path.clone()),
            event_log_path,
            clock,
            formatter,
            active_guid: String::new(),
            latest_network_states: BTreeMap::new(),
            update_network_list_call_count_for_testing: 0,
        }
    }

    /// Like [`NetworkingLog::new`], but the events are written on
    /// `task_runner`.
    pub fn with_task_runner(
        log_base_path: &Path,
        task_runner: Rc<dyn SequencedTaskRunner>,
        clock: Rc<dyn Clock>,
        formatter: Rc<dyn TimeFormatter>,
    ) -> Self {
        let event_log_path = log_base_path.join(EVENT_LOG_FILENAME);
        Self {
            event_log: AsyncLog::with_task_runner(event_log_path.clone(), task_runner),
            event_log_path,
            clock,
            formatter,
            active_guid: String::new(),
            latest_network_states: BTreeMap::new(),
            update_network_list_call_count_for_testing: 0,
        }
    }

    /// Returns the networking info section as a string.
    pub fn get_network_info(&self) -> String {
        let mut output = String::new();
        output.push_str(NETWORKING_INFO_SECTION_NAME);
        output.push_str(NEWLINE);
        for network in self.latest_network_states.values() {
            let active = if network.observer_guid == self.active_guid {
                "True"
            } else {
                "False"
            };
            output.push_str(&format!(
                "{NEWLINE}{NETWORK_NAME_TITLE}{}{NEWLINE}{NETWORK_TYPE_TITLE}{}{NEWLINE}\
                 {NETWORK_STATE_TITLE}{}{NEWLINE}{ACTIVE_TITLE}{active}{NEWLINE}\
                 {MAC_ADDRESS_TITLE}{}{NEWLINE}",
                network.name,
                get_network_type(network.network_type),
                get_network_state_string(network.state),
                network.mac_address.as_deref().unwrap_or(""),
            ));
            if let Some(type_properties) = &network.type_properties {
                add_type_properties_to_log(type_properties, network.network_type, &mut output);
            }
            if let Some(ip_config) = &network.ip_config {
                add_ip_config_properties_to_log(ip_config, &mut output);
            }
        }
        output
    }

    /// Returns the networking events section, as the bytes of the log file.
    pub fn get_network_events(&self) -> Vec<u8> {
        let mut output = format!("{NETWORK_EVENTS_SECTION_NAME}{NEWLINE}{NEWLINE}").into_bytes();
        output.extend(self.event_log.get_contents());
        output
    }

    /// Returns the absolute path to the network events log file.
    pub fn get_log_file_path(&self) -> &Path {
        &self.event_log_path
    }

    /// Updates the list of valid networks, and which one is active. Networks
    /// whose guid is not in `observer_guids` are removed and logged.
    pub fn update_network_list(&mut self, observer_guids: &[String], active_guid: String) {
        // If a network is no longer valid, remove it from the map.
        let removed: Vec<String> = self
            .latest_network_states
            .keys()
            .filter(|guid| !observer_guids.iter().any(|observer| observer == *guid))
            .cloned()
            .collect();
        for guid in removed {
            if let Some(network) = self.latest_network_states.remove(&guid) {
                self.log_network_removed(&network);
            }
        }
        self.active_guid = active_guid;
        self.update_network_list_call_count_for_testing += 1;
    }

    /// Updates the state of a network, identified by its `observer_guid`. A
    /// `None` network is ignored.
    pub fn update_network_state(&mut self, network: Option<Network>) {
        let Some(network) = network else {
            // LOG(ERROR) is not ported.
            return;
        };
        let guid = network.observer_guid.clone();
        match self.latest_network_states.get(&guid) {
            None => {
                self.log_network_added(&network);
                self.latest_network_states.insert(guid, network);
            }
            Some(old_state) => {
                self.log_network_changes(old_state, &network);
                self.latest_network_states.insert(guid, network);
            }
        }
    }

    fn log_event(&self, event_string: &str) {
        let datetime =
            get_current_date_time_as_string(self.clock.as_ref(), self.formatter.as_ref());
        self.event_log
            .append(format!("{datetime} - {event_string}").as_bytes());
    }

    fn log_network_added(&self, network: &Network) {
        self.log_event(&format!(
            "{} network [{}] started in state {}{NEWLINE}",
            get_network_type(network.network_type),
            network.mac_address.as_deref().unwrap_or(""),
            get_network_state_string(network.state),
        ));
    }

    fn log_network_removed(&self, network: &Network) {
        self.log_event(&format!(
            "{} network [{}] removed{NEWLINE}",
            get_network_type(network.network_type),
            network.mac_address.as_deref().unwrap_or(""),
        ));
    }

    /// Logs the changes from `old_state` to `new_state`.
    fn log_network_changes(&self, old_state: &Network, new_state: &Network) {
        if new_state.network_type == NetworkType::WiFi {
            if has_joined_wifi_network(old_state, new_state) {
                self.log_joined_wifi_network(new_state);
            } else if has_left_wifi_network(old_state, new_state) {
                self.log_left_wifi_network(new_state, get_ssid(old_state));
            } else if has_roamed_access_point(old_state, new_state) {
                self.log_wifi_roamed_access_point(new_state, get_bssid(old_state));
            }
        }
        if old_state.state != new_state.state {
            self.log_network_state_changed(old_state, new_state);
        }
    }

    fn log_network_state_changed(&self, old_state: &Network, new_state: &Network) {
        self.log_event(&format!(
            "{} network [{}] changed state from {} to {}{NEWLINE}",
            get_network_type(new_state.network_type),
            new_state.mac_address.as_deref().unwrap_or(""),
            get_network_state_string(old_state.state),
            get_network_state_string(new_state.state),
        ));
    }

    fn log_joined_wifi_network(&self, network: &Network) {
        self.log_event(&format!(
            "{} network [{}] joined SSID '{}' on access point [{}]{NEWLINE}",
            get_network_type(network.network_type),
            network.mac_address.as_deref().unwrap_or(""),
            get_ssid(network),
            get_bssid(network),
        ));
    }

    fn log_left_wifi_network(&self, network: &Network, old_ssid: &str) {
        self.log_event(&format!(
            "{} network [{}] left SSID '{old_ssid}'{NEWLINE}",
            get_network_type(network.network_type),
            network.mac_address.as_deref().unwrap_or(""),
        ));
    }

    fn log_wifi_roamed_access_point(&self, network: &Network, old_bssid: &str) {
        self.log_event(&format!(
            "{} network [{}] on SSID '{}' roamed from access point [{old_bssid}] to [{}]{NEWLINE}",
            get_network_type(network.network_type),
            network.mac_address.as_deref().unwrap_or(""),
            get_ssid(network),
            get_bssid(network),
        ));
    }

    /// The count of calls of [`NetworkingLog::update_network_list`].
    #[cfg(test)]
    fn update_network_list_call_count_for_test(&self) -> usize {
        self.update_network_list_call_count_for_testing
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::TestClock;

    use super::*;
    use crate::diagnostics::log_test_helpers::{
        get_log_line_contents, get_log_lines, FixedTimeFormatter, TempDir,
    };
    use crate::diagnostics::networking_mojom::{CellularStateProperties, EthernetStateProperties};

    const INFO_HEADER: &str = "--- Network Info ---";
    const EVENTS_HEADER: &str = "--- Network Events ---";

    #[allow(clippy::too_many_arguments)]
    fn wifi_network(
        signal_strength: i32,
        frequency: i32,
        ssid: &str,
        bssid: &str,
        routing_prefix: i32,
        gateway: &str,
        ip_address: &str,
        name_servers: Vec<String>,
        guid: &str,
        name: &str,
        mac_address: &str,
        security: SecurityType,
    ) -> Network {
        Network {
            state: NetworkState::Online,
            network_type: NetworkType::WiFi,
            type_properties: Some(NetworkTypeProperties::WiFi(WiFiStateProperties {
                signal_strength,
                frequency,
                ssid: ssid.to_string(),
                bssid: bssid.to_string(),
                security,
            })),
            observer_guid: guid.to_string(),
            name: name.to_string(),
            mac_address: Some(mac_address.to_string()),
            ip_config: Some(IpConfigProperties {
                name_servers: Some(name_servers),
                routing_prefix,
                gateway: Some(gateway.to_string()),
                ip_address: Some(ip_address.to_string()),
            }),
        }
    }

    fn ethernet_network(
        guid: &str,
        name: &str,
        mac_address: &str,
        authentication: AuthenticationType,
    ) -> Network {
        Network {
            state: NetworkState::Online,
            network_type: NetworkType::Ethernet,
            type_properties: Some(NetworkTypeProperties::Ethernet(EthernetStateProperties {
                authentication,
            })),
            observer_guid: guid.to_string(),
            name: name.to_string(),
            mac_address: Some(mac_address.to_string()),
            ip_config: Some(IpConfigProperties::default()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn cellular_network(
        guid: &str,
        name: &str,
        mac_address: &str,
        iccid: &str,
        eid: &str,
        network_technology: &str,
        roaming: bool,
        roaming_state: RoamingState,
        signal_strength: i32,
        sim_locked: bool,
        lock_type: LockType,
    ) -> Network {
        Network {
            state: NetworkState::Online,
            network_type: NetworkType::Cellular,
            type_properties: Some(NetworkTypeProperties::Cellular(CellularStateProperties {
                iccid: iccid.to_string(),
                eid: eid.to_string(),
                network_technology: network_technology.to_string(),
                roaming,
                roaming_state,
                signal_strength,
                sim_locked,
                lock_type,
            })),
            observer_guid: guid.to_string(),
            name: name.to_string(),
            mac_address: Some(mac_address.to_string()),
            ip_config: Some(IpConfigProperties::default()),
        }
    }

    /// Splits `line` on '-' ignoring the date, and checks the message.
    fn expect_correct_log_line(expected_message: &str, line: &str) {
        let event_parts = get_log_line_contents(line, "-");
        assert_eq!(event_parts.len(), 2);
        assert_eq!(event_parts[1], expected_message);
    }

    /// A log in `temp_dir` whose events are written on `queue`. Dates do not
    /// contain '-'.
    fn new_log(temp_dir: &TempDir, queue: &Rc<TaskQueue>) -> NetworkingLog {
        NetworkingLog::with_task_runner(
            &temp_dir.0,
            queue.clone(),
            Rc::new(TestClock::default()),
            Rc::new(FixedTimeFormatter),
        )
    }

    fn wifi_fixture(routing_prefix: i32) -> Network {
        wifi_network(
            99,
            5785,
            "ssid",
            "bssid",
            routing_prefix,
            "192.0.0.1",
            "192.168.1.1",
            vec!["192.168.1.100".to_string(), "192.168.1.101".to_string()],
            "guid",
            "name",
            "84:C5:A6:30:3F:31",
            SecurityType::WepPsk,
        )
    }

    #[test]
    fn detailed_log_contents_wifi() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let test_info = wifi_fixture(1);
        let mut log = new_log(&temp_dir, &queue);
        log.update_network_list(&["guid".to_string()], "guid".to_string());
        log.update_network_state(Some(test_info));
        queue.run_until_idle();

        let log_lines = get_log_lines(&log.get_network_info());
        // One title line and 14 content lines.
        assert_eq!(log_lines.len(), 15);
        assert_eq!(log_lines[0], INFO_HEADER);
        assert_eq!(log_lines[1], "Name: name");
        assert_eq!(log_lines[2], "Type: WiFi");
        assert_eq!(log_lines[3], "State: Online");
        assert_eq!(log_lines[4], "Active: True");
        assert_eq!(log_lines[5], "MAC Address: 84:C5:A6:30:3F:31");
        assert_eq!(log_lines[6], "Signal Strength: 99");
        assert_eq!(log_lines[7], "Frequency: 5785");
        assert_eq!(log_lines[8], "SSID: ssid");
        assert_eq!(log_lines[9], "BSSID: bssid");
        assert_eq!(log_lines[10], "Security: WEP");
        assert_eq!(log_lines[11], "Gateway: 192.0.0.1");
        assert_eq!(log_lines[12], "IP Address: 192.168.1.1");
        assert_eq!(log_lines[13], "Name Servers: 192.168.1.100, 192.168.1.101");
        assert_eq!(log_lines[14], "Subnet Mask: 128.0.0.0");

        // One title and one event for adding the network.
        let events = String::from_utf8(log.get_network_events()).expect("UTF-8 log");
        let events_lines = get_log_lines(&events);
        assert_eq!(events_lines.len(), 2);
        assert_eq!(events_lines[0], EVENTS_HEADER);
        expect_correct_log_line(
            "WiFi network [84:C5:A6:30:3F:31] started in state Online",
            &events_lines[1],
        );
    }

    #[test]
    fn detailed_log_contents_ethernet() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let test_info = ethernet_network(
            "guid",
            "name",
            "84:C5:A6:30:3F:31",
            AuthenticationType::K8021x,
        );
        let mut log = new_log(&temp_dir, &queue);
        log.update_network_list(&["guid".to_string()], "guid".to_string());
        log.update_network_state(Some(test_info));
        queue.run_until_idle();

        let log_lines = get_log_lines(&log.get_network_info());
        // One title line and 10 content lines.
        assert_eq!(log_lines.len(), 11);
        assert_eq!(log_lines[0], INFO_HEADER);
        assert_eq!(log_lines[1], "Name: name");
        assert_eq!(log_lines[2], "Type: Ethernet");
        assert_eq!(log_lines[3], "State: Online");
        assert_eq!(log_lines[4], "Active: True");
        assert_eq!(log_lines[5], "MAC Address: 84:C5:A6:30:3F:31");
        assert_eq!(log_lines[6], "Authentication: EAP");

        let events = String::from_utf8(log.get_network_events()).expect("UTF-8 log");
        let events_lines = get_log_lines(&events);
        assert_eq!(events_lines.len(), 2);
        assert_eq!(events_lines[0], EVENTS_HEADER);
        expect_correct_log_line(
            "Ethernet network [84:C5:A6:30:3F:31] started in state Online",
            &events_lines[1],
        );
    }

    #[test]
    fn detailed_log_contents_cellular() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let test_info = cellular_network(
            "guid",
            "name",
            "84:C5:A6:30:3F:31",
            "83948080007483825411",
            "82099038007008862600508229159883",
            "LTE",
            false,
            RoamingState::None,
            89,
            true,
            LockType::SimPin,
        );
        let mut log = new_log(&temp_dir, &queue);
        log.update_network_list(&["guid".to_string()], "guid".to_string());
        log.update_network_state(Some(test_info));
        queue.run_until_idle();

        let log_lines = get_log_lines(&log.get_network_info());
        // One title line and 17 content lines.
        assert_eq!(log_lines.len(), 18);
        assert_eq!(log_lines[0], INFO_HEADER);
        assert_eq!(log_lines[1], "Name: name");
        assert_eq!(log_lines[2], "Type: Cellular");
        assert_eq!(log_lines[3], "State: Online");
        assert_eq!(log_lines[4], "Active: True");
        assert_eq!(log_lines[5], "MAC Address: 84:C5:A6:30:3F:31");
        assert_eq!(log_lines[6], "ICCID: 83948080007483825411");
        assert_eq!(log_lines[7], "EID: 82099038007008862600508229159883");
        assert_eq!(log_lines[8], "Technology: LTE");
        assert_eq!(log_lines[9], "Roaming: False");
        assert_eq!(log_lines[10], "Roaming State: None");
        assert_eq!(log_lines[11], "Signal Strength: 89");
        assert_eq!(log_lines[12], "SIM Locked: True");
        assert_eq!(log_lines[13], "SIM Lock Type: sim-pin");

        let events = String::from_utf8(log.get_network_events()).expect("UTF-8 log");
        let events_lines = get_log_lines(&events);
        assert_eq!(events_lines.len(), 2);
        assert_eq!(events_lines[0], EVENTS_HEADER);
        expect_correct_log_line(
            "Cellular network [84:C5:A6:30:3F:31] started in state Online",
            &events_lines[1],
        );
    }

    #[test]
    fn network_events() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let test_info = ethernet_network(
            "guid",
            "name",
            "84:C5:A6:30:3F:31",
            AuthenticationType::K8021x,
        );
        let mut log = new_log(&temp_dir, &queue);
        // Add the network.
        log.update_network_list(&["guid".to_string()], "guid".to_string());
        log.update_network_state(Some(test_info.clone()));
        // Change the state of the network from Online to Disabled.
        let mut new_state = test_info;
        new_state.state = NetworkState::Disabled;
        log.update_network_state(Some(new_state));
        // Remove the network.
        log.update_network_list(&[], "expected_guid".to_string());
        queue.run_until_idle();

        let events = String::from_utf8(log.get_network_events()).expect("UTF-8 log");
        let events_lines = get_log_lines(&events);
        assert_eq!(events_lines.len(), 4);
        assert_eq!(events_lines[0], EVENTS_HEADER);
        expect_correct_log_line(
            "Ethernet network [84:C5:A6:30:3F:31] started in state Online",
            &events_lines[1],
        );
        expect_correct_log_line(
            "Ethernet network [84:C5:A6:30:3F:31] changed state from Online to Disabled",
            &events_lines[2],
        );
        expect_correct_log_line(
            "Ethernet network [84:C5:A6:30:3F:31] removed",
            &events_lines[3],
        );
    }

    #[test]
    fn wifi_network_events() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let test_info = wifi_fixture(1);
        let mut log = new_log(&temp_dir, &queue);
        // Add the network.
        log.update_network_list(&["guid".to_string()], "guid".to_string());
        log.update_network_state(Some(test_info.clone()));
        // Leave the WiFi network.
        let mut new_state = test_info.clone();
        new_state.state = NetworkState::NotConnected;
        set_ssid(&mut new_state, "");
        log.update_network_state(Some(new_state));
        // Rejoin the WiFi network.
        let mut new_state = test_info.clone();
        new_state.state = NetworkState::Online;
        set_ssid(&mut new_state, "ssid");
        log.update_network_state(Some(new_state));
        // Roam to a new access point.
        let mut new_state = test_info;
        new_state.state = NetworkState::Online;
        set_bssid(&mut new_state, "bssid_roamed");
        log.update_network_state(Some(new_state));
        // Remove the network.
        log.update_network_list(&[], "expected_guid".to_string());
        queue.run_until_idle();

        let events = String::from_utf8(log.get_network_events()).expect("UTF-8 log");
        let events_lines = get_log_lines(&events);
        assert_eq!(events_lines.len(), 8);
        assert_eq!(events_lines[0], EVENTS_HEADER);
        let mac = "84:C5:A6:30:3F:31";
        let expected = [
            format!("WiFi network [{mac}] started in state Online"),
            format!("WiFi network [{mac}] left SSID 'ssid'"),
            format!("WiFi network [{mac}] changed state from Online to Not Connected"),
            format!("WiFi network [{mac}] joined SSID 'ssid' on access point [bssid]"),
            format!("WiFi network [{mac}] changed state from Not Connected to Online"),
            format!(
                "WiFi network [{mac}] on SSID 'ssid' roamed from access point [bssid] to [bssid_roamed]"
            ),
            format!("WiFi network [{mac}] removed"),
        ];
        for (line, message) in events_lines[1..].iter().zip(expected.iter()) {
            expect_correct_log_line(message, line);
        }
    }

    fn set_ssid(network: &mut Network, ssid: &str) {
        if let Some(NetworkTypeProperties::WiFi(wifi)) = &mut network.type_properties {
            wifi.ssid = ssid.to_string();
        }
    }

    fn set_bssid(network: &mut Network, bssid: &str) {
        if let Some(NetworkTypeProperties::WiFi(wifi)) = &mut network.type_properties {
            wifi.bssid = bssid.to_string();
        }
    }

    #[test]
    fn network_ptr_invalid_does_not_crash() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let mut log = new_log(&temp_dir, &queue);
        let observer_guids: Vec<String> = Vec::new();
        log.update_network_list(&observer_guids, String::new());
        // A missing network is ignored.
        log.update_network_state(None);
        queue.run_until_idle();
        // No networks, only header is logged.
        let logged = get_log_lines(&log.get_network_info());
        assert_eq!(logged, [INFO_HEADER]);

        // A network that is removed again leaves only the header.
        let removed_network = ethernet_network(
            "fake_guid",
            "eth0",
            "00:AA:11:BB:22:CC",
            AuthenticationType::None,
        );
        log.update_network_state(Some(removed_network));
        log.update_network_list(&observer_guids, String::new());
        queue.run_until_idle();
        let logged = get_log_lines(&log.get_network_info());
        assert_eq!(logged, [INFO_HEADER]);
    }

    #[test]
    fn subnet_mask_of_prefixes() {
        assert_eq!(get_subnet_mask(1), "128.0.0.0");
        assert_eq!(get_subnet_mask(24), "255.255.255.0");
        assert_eq!(get_subnet_mask(32), "255.255.255.255");
    }

    #[test]
    fn update_network_list_counts_calls() {
        let temp_dir = TempDir::create();
        let queue = Rc::new(TaskQueue::default());
        let mut log = new_log(&temp_dir, &queue);
        log.update_network_list(&[], String::new());
        log.update_network_list(&[], String::new());
        assert_eq!(log.update_network_list_call_count_for_test(), 2);
    }
}
