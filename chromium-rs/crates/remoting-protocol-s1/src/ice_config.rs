// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/ice_config.{h,cc}`.
//!
//! `webrtc` is not ported, so its types are replaced by [`SocketAddress`],
//! [`ProtocolType`] and [`RelayServerConfig`], with the same fields.

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_proto::remoting::proto::remoting::v1::network_traversal_messages::GetIceConfigResponse;

const DEFAULT_STUN_TURN_PORT: i32 = 3478;
const DEFAULT_TURNS_PORT: i32 = 5349;

/// A STUN server address, `webrtc::SocketAddress`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketAddress {
    pub host: String,
    pub port: i32,
}

/// The transport of a TURN server, `webrtc::ProtocolType`. `Last` means that
/// the transport is not set, as `PROTO_LAST` does in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolType {
    Udp,
    Tcp,
    Last,
}

/// A TURN server, `webrtc::RelayServerConfig`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayServerConfig {
    pub host: String,
    pub port: i32,
    pub username: String,
    pub password: String,
    pub transport_type: ProtocolType,
    pub secure: bool,
}

/// The ICE configuration of a connection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IceConfig {
    /// Time when the config will stop being valid and need to be refreshed.
    pub expiration_time: Time,
    pub stun_servers: Vec<SocketAddress>,
    /// Standard TURN servers.
    pub turn_servers: Vec<RelayServerConfig>,
    /// If greater than 0, the max bandwidth used for relayed connections should
    /// be set to this value.
    pub max_bitrate_kbps: i32,
}

/// Returns true if `text` ends with `suffix`, ignoring the case of ASCII letters.
fn ends_with_ignore_ascii_case(text: &str, suffix: &str) -> bool {
    text.len()
        .checked_sub(suffix.len())
        .and_then(|start| text.as_bytes().get(start..))
        .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix.as_bytes()))
}

/// `base::StringToDouble`: the whole string must be a finite number, with no
/// leading whitespace.
fn string_to_double(text: &str) -> Option<f64> {
    if text.is_empty() || text.starts_with(|c: char| c.is_ascii_whitespace()) {
        return None;
    }
    // Rust accepts "inf" and "nan", which the C++ does not.
    if text
        .bytes()
        .any(|b| b.eq_ignore_ascii_case(&b'i') || b.eq_ignore_ascii_case(&b'n'))
    {
        return None;
    }
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// `ParseLifetime`: a number of seconds with a final `s`, such as `3600.5s`.
fn parse_lifetime(text: &str) -> Option<TimeDelta> {
    if !ends_with_ignore_ascii_case(text, "s") {
        return None;
    }
    let number = text.get(..text.len().checked_sub(1)?)?;
    let seconds = string_to_double(number)?;
    Some(TimeDelta::from_secs_f64(seconds))
}

/// The smaller of two bitrates, where a value of zero or less is not specified.
fn minimum_specified(value1: i32, value2: i32) -> i32 {
    if value1 <= 0 {
        // value1 is not specified, so return value2 (or 0).
        return value2.max(0);
    }
    if value2 <= 0 {
        // value1 is specified, so return it directly.
        return value1;
    }
    // Both values are specified, so return the minimum.
    value1.min(value2)
}

/// `Dict::FindStr`: a string value of `key`.
fn find_str<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// `Dict::FindDouble`: a double value of `key`. An int is converted.
fn find_double(dict: &Dict, key: &str) -> Option<f64> {
    dict.get(key).and_then(Value::as_double)
}

impl IceConfig {
    /// Whether the config is null, which is when it has no expiration time.
    pub fn is_null(&self) -> bool {
        self.expiration_time.is_null()
    }

    /// Parses the JSON representation of the config. Returns a null config if
    /// parsing fails. `clock` gives the current time.
    pub fn parse(dictionary: &Dict, clock: &dyn Clock) -> IceConfig {
        if let Some(data) = dictionary.get("data").and_then(Value::as_dict) {
            return Self::parse(data, clock);
        }
        let Some(ice_servers_list) = dictionary.get("iceServers").and_then(Value::as_list) else {
            return IceConfig::default();
        };
        let mut ice_config = IceConfig::default();

        // Parse the lifetimeDuration field. If it is missing or cannot be parsed,
        // the config is marked as expired so it is refreshed for the next session.
        match find_str(dictionary, "lifetimeDuration").and_then(parse_lifetime) {
            None => ice_config.expiration_time = clock.now(),
            Some(lifetime) => ice_config.expiration_time = clock.now() + lifetime,
        }

        // Parse the iceServers list and store the servers in `ice_config`.
        let mut errors_found = false;
        ice_config.max_bitrate_kbps = 0;
        for server in ice_servers_list {
            let Some(server_dict) = server.as_dict() else {
                errors_found = true;
                continue;
            };
            let Some(urls_list) = server_dict.get("urls").and_then(Value::as_list) else {
                errors_found = true;
                continue;
            };
            let username = find_str(server_dict, "username").unwrap_or("").to_string();
            let password = find_str(server_dict, "credential")
                .unwrap_or("")
                .to_string();

            // The lowest specified bitrate of all the ICE servers is used, since the
            // bitrate of the connection cannot be looked up per server.
            if let Some(new_bitrate) = find_double(server_dict, "maxRateKbps") {
                // The C++ casts the double to int. Rust saturates, and NaN is 0.
                ice_config.max_bitrate_kbps =
                    minimum_specified(ice_config.max_bitrate_kbps, new_bitrate as i32);
            }

            for url in urls_list {
                let Some(url_str) = url.as_str() else {
                    errors_found = true;
                    continue;
                };
                // The C++ logs an invalid URL and goes on.
                let _ = ice_config.add_server(url_str, &username, &password);
            }
        }

        // The C++ logs the config when there are errors. Logging is not ported.

        // If there are no STUN or no TURN servers, the config is marked as expired
        // so it is refreshed for the next session.
        if errors_found || ice_config.stun_servers.is_empty() || ice_config.turn_servers.is_empty()
        {
            ice_config.expiration_time = clock.now();
        }
        ice_config
    }

    /// Parses a `GetIceConfigResponse`. `clock` gives the current time.
    pub fn parse_response(config: &GetIceConfigResponse, clock: &dyn Clock) -> IceConfig {
        let mut ice_config = IceConfig::default();

        // The lifetime is seconds plus nanoseconds, and a missing field is zero.
        let duration = config.lifetime_duration.as_ref();
        let seconds = duration.and_then(|d| d.seconds).unwrap_or(0);
        let nanos = duration.and_then(|d| d.nanos).unwrap_or(0);
        let lifetime =
            TimeDelta::from_secs(seconds) + TimeDelta::from_micros(i64::from(nanos) / 1000);
        ice_config.expiration_time = clock.now() + lifetime;

        // Parse the iceServers list and store the servers in `ice_config`.
        ice_config.max_bitrate_kbps = 0;
        for server in &config.servers {
            // The lowest specified bitrate of all the ICE servers is used.
            let max_rate = server.max_rate_kbps.unwrap_or(0);
            ice_config.max_bitrate_kbps = minimum_specified(
                ice_config.max_bitrate_kbps,
                i32::try_from(max_rate).unwrap_or(if max_rate < 0 { i32::MIN } else { i32::MAX }),
            );
            let username = server.username.as_deref().unwrap_or("");
            let credential = server.credential.as_deref().unwrap_or("");
            for url in &server.urls {
                // The C++ logs an invalid URL and goes on.
                let _ = ice_config.add_server(url, username, credential);
            }
        }

        // If there are no STUN or no TURN servers, the config is marked as expired
        // so it is refreshed for the next session.
        if ice_config.stun_servers.is_empty() || ice_config.turn_servers.is_empty() {
            ice_config.expiration_time = clock.now();
        }
        ice_config
    }

    /// Parses a `stun:<host>[:<port>][?transport=<udp|tcp>]` URL and adds it.
    ///
    /// # Panics
    ///
    /// Panics when `url` does not start with `stun:`, as the C++ `CHECK` does.
    pub fn add_stun_server(&mut self, url: &str) -> bool {
        assert!(url.starts_with("stun:"), "not a stun: URL");
        self.add_server(url, "", "")
    }

    /// Parses a `<stun|turn|turns>:<host>[:<port>][?transport=<udp|tcp>]` URL and
    /// adds it. Returns false if the URL is not valid.
    pub fn add_server(&mut self, url: &str, username: &str, password: &str) -> bool {
        let mut url = url;
        let mut turn_transport_type = ProtocolType::Last;
        const TCP_TRANSPORT_SUFFIX: &str = "?transport=tcp";
        const UDP_TRANSPORT_SUFFIX: &str = "?transport=udp";
        if ends_with_ignore_ascii_case(url, TCP_TRANSPORT_SUFFIX) {
            turn_transport_type = ProtocolType::Tcp;
            url = &url[..url.len() - TCP_TRANSPORT_SUFFIX.len()];
        } else if ends_with_ignore_ascii_case(url, UDP_TRANSPORT_SUFFIX) {
            turn_transport_type = ProtocolType::Udp;
            url = &url[..url.len() - UDP_TRANSPORT_SUFFIX.len()];
        }

        let Some((protocol, host_and_port)) = url.split_once(':') else {
            return false;
        };
        let Some((host, mut port)) = net_base_s1::url_util::parse_host_and_port(host_and_port)
        else {
            return false;
        };

        match protocol {
            "stun" => {
                if port == -1 {
                    port = DEFAULT_STUN_TURN_PORT;
                }
                self.stun_servers.push(SocketAddress { host, port });
            }
            "turn" => {
                if port == -1 {
                    port = DEFAULT_STUN_TURN_PORT;
                }
                if turn_transport_type == ProtocolType::Last {
                    turn_transport_type = ProtocolType::Udp;
                }
                self.turn_servers.push(RelayServerConfig {
                    host,
                    port,
                    username: username.to_string(),
                    password: password.to_string(),
                    transport_type: turn_transport_type,
                    secure: false,
                });
            }
            "turns" => {
                if port == -1 {
                    port = DEFAULT_TURNS_PORT;
                }
                if turn_transport_type == ProtocolType::Last {
                    turn_transport_type = ProtocolType::Tcp;
                }
                self.turn_servers.push(RelayServerConfig {
                    host,
                    port,
                    username: username.to_string(),
                    password: password.to_string(),
                    transport_type: turn_transport_type,
                    secure: true,
                });
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::{TestClock, TimeDelta};
    use chromium_proto::remoting::proto::remoting::v1::duration::Duration;
    use chromium_proto::remoting::proto::remoting::v1::network_traversal_messages::IceServer;

    use super::*;

    /// Parses `text` as a JSON dictionary. The tests only use valid JSON.
    fn read_dict(text: &str) -> Dict {
        let Some(Value::Dict(dict)) = Value::from_json(text) else {
            panic!("the test JSON is not a dictionary");
        };
        dict
    }

    fn turn(
        host: &str,
        port: i32,
        username: &str,
        transport: ProtocolType,
        secure: bool,
    ) -> RelayServerConfig {
        RelayServerConfig {
            host: host.to_string(),
            port,
            username: username.to_string(),
            password: "abc".to_string(),
            transport_type: transport,
            secure,
        }
    }

    fn socket(host: &str, port: i32) -> SocketAddress {
        SocketAddress {
            host: host.to_string(),
            port,
        }
    }

    /// The tests use a fixed clock, so the expiration time is exact.
    fn expected_twelve_hours(clock: &TestClock) -> Time {
        clock.now() + TimeDelta::from_secs(43200)
    }

    #[test]
    fn parse_valid() {
        let config_json = r#"{
            "lifetimeDuration": "43200.000s",
            "iceServers": [
                {
                    "urls": [
                        "turn:8.8.8.8:19234",
                        "turn:[2001:4860:4860::8888]:333",
                        "turn:[2001:4860:4860::8888]",
                        "turn:[2001:4860:4860::8888]:333?transport=tcp",
                        "turns:the_server.com",
                        "turns:the_server.com?transport=udp"
                    ],
                    "username": "123",
                    "credential": "abc",
                    "maxRateKbps": 8000.0
                },
                {
                    "urls": [
                        "stun:stun_server.com:18344",
                        "stun:1.2.3.4"
                    ]
                }
            ]
        }"#;
        let clock = TestClock::default();
        let config = IceConfig::parse(&read_dict(config_json), &clock);
        assert_eq!(config.expiration_time, expected_twelve_hours(&clock));
        assert_eq!(
            config.turn_servers,
            vec![
                turn("8.8.8.8", 19234, "123", ProtocolType::Udp, false),
                turn("2001:4860:4860::8888", 333, "123", ProtocolType::Udp, false),
                turn(
                    "2001:4860:4860::8888",
                    3478,
                    "123",
                    ProtocolType::Udp,
                    false
                ),
                turn("2001:4860:4860::8888", 333, "123", ProtocolType::Tcp, false),
                turn("the_server.com", 5349, "123", ProtocolType::Tcp, true),
                turn("the_server.com", 5349, "123", ProtocolType::Udp, true),
            ]
        );
        assert_eq!(
            config.stun_servers,
            vec![socket("stun_server.com", 18344), socket("1.2.3.4", 3478)]
        );
        assert_eq!(config.max_bitrate_kbps, 8000);
    }

    #[test]
    fn parse_get_ice_config_response() {
        let turn_server = IceServer {
            urls: vec![
                "turn:8.8.8.8:19234".to_string(),
                "turn:[2001:4860:4860::8888]:333".to_string(),
                "turn:[2001:4860:4860::8888]".to_string(),
                "turn:[2001:4860:4860::8888]:333?transport=tcp".to_string(),
                "turns:the_server.com".to_string(),
                "turns:the_server.com?transport=udp".to_string(),
            ],
            username: Some("123".to_string()),
            credential: Some("abc".to_string()),
            max_rate_kbps: Some(8000),
            ..IceServer::default()
        };
        let stun_server = IceServer {
            urls: vec![
                "stun:stun_server.com:18344".to_string(),
                "stun:1.2.3.4".to_string(),
            ],
            ..IceServer::default()
        };
        let response = GetIceConfigResponse {
            lifetime_duration: Some(Duration {
                seconds: Some(43200),
                ..Duration::default()
            }),
            servers: vec![turn_server, stun_server],
            ..GetIceConfigResponse::default()
        };
        let clock = TestClock::default();
        let config = IceConfig::parse_response(&response, &clock);
        assert_eq!(config.expiration_time, expected_twelve_hours(&clock));
        assert_eq!(
            config.turn_servers,
            vec![
                turn("8.8.8.8", 19234, "123", ProtocolType::Udp, false),
                turn("2001:4860:4860::8888", 333, "123", ProtocolType::Udp, false),
                turn(
                    "2001:4860:4860::8888",
                    3478,
                    "123",
                    ProtocolType::Udp,
                    false
                ),
                turn("2001:4860:4860::8888", 333, "123", ProtocolType::Tcp, false),
                turn("the_server.com", 5349, "123", ProtocolType::Tcp, true),
                turn("the_server.com", 5349, "123", ProtocolType::Udp, true),
            ]
        );
        assert_eq!(
            config.stun_servers,
            vec![socket("stun_server.com", 18344), socket("1.2.3.4", 3478)]
        );
        assert_eq!(config.max_bitrate_kbps, 8000);
    }

    #[test]
    fn parse_data_envelope() {
        let config_json = r#"{"data": {
            "lifetimeDuration": "43200.000s",
            "iceServers": [ { "urls": [ "stun:1.2.3.4" ] } ]
        }}"#;
        let config = IceConfig::parse(&read_dict(config_json), &TestClock::default());
        assert_eq!(config.stun_servers, vec![socket("1.2.3.4", 3478)]);
    }

    #[test]
    fn parse_partially_invalid() {
        let config_json = r#"{
            "lifetimeDuration": "43200.000s",
            "iceServers": [
                {
                    "urls": [ "InvalidURL", "turn:[2001:4860:4860::8888]:333" ],
                    "username": "123",
                    "credential": "abc"
                },
                "42"
            ]
        }"#;
        let clock = TestClock::default();
        let config = IceConfig::parse(&read_dict(config_json), &clock);
        // The config is already expired, because it could not be parsed.
        assert!(config.expiration_time <= clock.now());
        assert_eq!(
            config.turn_servers,
            vec![turn(
                "2001:4860:4860::8888",
                333,
                "123",
                ProtocolType::Udp,
                false
            )]
        );
    }

    #[test]
    fn invalid_config() {
        let config = IceConfig::parse(&Dict::new(), &TestClock::default());
        assert!(config.expiration_time.is_null());
    }

    #[test]
    fn integer_max_rate_is_used() {
        let config_json = r#"{ "iceServers": [
            { "urls": [ "stun:1.2.3.4" ], "maxRateKbps": 1000 }
        ] }"#;
        let config = IceConfig::parse(&read_dict(config_json), &TestClock::default());
        assert_eq!(config.max_bitrate_kbps, 1000);
    }

    #[test]
    fn unspecified_max_rate_is_zero() {
        let config_json = r#"{ "iceServers": [ { "urls": [ "stun:1.2.3.4" ] } ] }"#;
        let config = IceConfig::parse(&read_dict(config_json), &TestClock::default());
        assert_eq!(config.max_bitrate_kbps, 0);
    }

    #[test]
    fn one_specified_max_rate_is_used() {
        let config_json1 = r#"{ "iceServers": [
            { "urls": [ "stun:1.2.3.4" ], "maxRateKbps": 1000.0 },
            { "urls": [ "stun:1.2.3.4" ] }
        ] }"#;
        let config1 = IceConfig::parse(&read_dict(config_json1), &TestClock::default());
        assert_eq!(config1.max_bitrate_kbps, 1000);

        let config_json2 = r#"{ "iceServers": [
            { "urls": [ "stun:1.2.3.4" ] },
            { "urls": [ "stun:1.2.3.4" ], "maxRateKbps": 2000.0 }
        ] }"#;
        let config2 = IceConfig::parse(&read_dict(config_json2), &TestClock::default());
        assert_eq!(config2.max_bitrate_kbps, 2000);
    }
}
