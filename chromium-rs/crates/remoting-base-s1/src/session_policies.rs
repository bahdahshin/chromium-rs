// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Policies to apply to the host session. Ports `remoting/base/session_policies.{h,cc}`.

use std::fmt::{self, Display};

use chromium_base::time::TimeDelta;

use crate::port_range::PortRange;

/// `SessionPolicies::AudioMode`: the allowed directions of audio remoting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioMode {
    Unspecified = 0,
    None = 1,
    ClientToHost = 2,
    HostToClient = 3,
    Both = 4,
}

/// Policies to apply to the host. A `None` option means the default value,
/// which is documented on each field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionPolicies {
    /// The maximum size, in bytes, of clipboard data sent between client and
    /// host. `None` means no restriction. 0 disables clipboard sync.
    pub clipboard_size_bytes: Option<usize>,
    /// Allow connections over STUN. `None` means true.
    pub allow_stun_connections: Option<bool>,
    /// Allow connections over a relay server. `None` means true.
    pub allow_relayed_connections: Option<bool>,
    /// The UDP port range of the host. A null range means no restriction.
    pub host_udp_port_range: PortRange,
    /// Allow file transfer. `None` means true.
    pub allow_file_transfer: Option<bool>,
    /// Allow opening a host-side URI on the client browser. `None` means true.
    pub allow_uri_forwarding: Option<bool>,
    /// Maximum session duration. `None` means no restriction.
    pub maximum_session_duration: Option<TimeDelta>,
    /// Require curtaining. `None` means false.
    pub curtain_required: Option<bool>,
    /// Require that the local user name matches the host owner. `None` means
    /// false.
    pub host_username_match_required: Option<bool>,
    /// Allow the client to control the host. `None` means true.
    pub allow_remote_input: Option<bool>,
    /// Allow the client to service WebAuthn requests from the host. `None`
    /// means true.
    pub allow_webauthn_forwarding: Option<bool>,
    /// Allow the client to service security key requests from the host. `None`
    /// means true.
    pub allow_security_key_forwarding: Option<bool>,
    /// Allow terminal sessions. `None` means true.
    pub allow_terminal_mode: Option<bool>,
    /// The allowed audio directions. `None` or `Unspecified` means `Both`.
    pub audio_mode: Option<AudioMode>,
}

impl SessionPolicies {
    /// Returns true if host-to-client audio playback is allowed by `audio_mode`.
    pub fn is_host_to_client_audio_allowed(&self) -> bool {
        match self.audio_mode.unwrap_or(AudioMode::Both) {
            AudioMode::Unspecified | AudioMode::HostToClient | AudioMode::Both => true,
            AudioMode::None | AudioMode::ClientToHost => false,
        }
    }

    /// Returns true if client-to-host microphone audio is allowed by `audio_mode`.
    pub fn is_client_to_host_audio_allowed(&self) -> bool {
        match self.audio_mode.unwrap_or(AudioMode::Both) {
            AudioMode::Unspecified | AudioMode::ClientToHost | AudioMode::Both => true,
            AudioMode::None | AudioMode::HostToClient => false,
        }
    }
}

impl Display for AudioMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            AudioMode::Unspecified => "kUnspecified",
            AudioMode::None => "kNone",
            AudioMode::ClientToHost => "kClientToHost",
            AudioMode::HostToClient => "kHostToClient",
            AudioMode::Both => "kBoth",
        };
        f.write_str(name)
    }
}

/// Writes an `std::optional`: the value, or `<unspecified>`.
fn fmt_optional<T: Display>(value: &Option<T>) -> String {
    match value {
        None => "<unspecified>".to_string(),
        Some(value) => value.to_string(),
    }
}

/// How `std::ostream` writes a bool without `boolalpha`.
fn bool_text(value: bool) -> &'static str {
    if value {
        "1"
    } else {
        "0"
    }
}

/// Writes a `base::TimeDelta` as `InSecondsF()` followed by \" s\".
fn time_delta_text(delta: TimeDelta) -> String {
    let seconds = if delta.is_infinite() {
        if delta > TimeDelta::ZERO {
            "inf".to_string()
        } else {
            "-inf".to_string()
        }
    } else {
        format_general_6(delta.in_micros() as f64 / 1_000_000.0)
    };
    format!("{seconds} s")
}

/// Formats a double like the default `std::ostream` output (`%g`, precision 6).
fn format_general_6(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let scientific = format!("{value:.5e}");
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..6).contains(&exponent) {
        let mantissa = trim_fraction_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exponent.unsigned_abs());
    }
    let decimals = usize::try_from(5 - exponent).unwrap_or(0);
    trim_fraction_zeros(&format!("{value:.decimals$}"))
}

/// Removes trailing zeros after the decimal point, and the point if nothing is left.
fn trim_fraction_zeros(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text.to_string()
    }
}

impl Display for SessionPolicies {
    /// The `operator<<` of C++: one line with every policy.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let maximum_session_duration = match self.maximum_session_duration {
            None => "<unspecified>".to_string(),
            Some(duration) => time_delta_text(duration),
        };
        let optional_bool = |value: Option<bool>| match value {
            None => "<unspecified>".to_string(),
            Some(value) => bool_text(value).to_string(),
        };
        write!(
            f,
            "{{ clipboard_size_bytes: {}, allow_stun_connections: {}, allow_relayed_connections: {}, host_udp_port_range: {}, allow_file_transfer: {}, allow_uri_forwarding: {}, allow_webauthn_forwarding: {}, allow_security_key_forwarding: {}, maximum_session_duration: {}, curtain_required: {}, host_username_match_required: {}, allow_remote_input: {}, allow_terminal_mode: {}, audio_mode: {} }}",
            fmt_optional(&self.clipboard_size_bytes),
            optional_bool(self.allow_stun_connections),
            optional_bool(self.allow_relayed_connections),
            self.host_udp_port_range,
            optional_bool(self.allow_file_transfer),
            optional_bool(self.allow_uri_forwarding),
            optional_bool(self.allow_webauthn_forwarding),
            optional_bool(self.allow_security_key_forwarding),
            maximum_session_duration,
            optional_bool(self.curtain_required),
            optional_bool(self.host_username_match_required),
            optional_bool(self.allow_remote_input),
            optional_bool(self.allow_terminal_mode),
            fmt_optional(&self.audio_mode),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality() {
        let test_policies_1 = SessionPolicies {
            clipboard_size_bytes: Some(1024),
            host_udp_port_range: PortRange::create(123, 456).unwrap_or_default(),
            allow_file_transfer: Some(true),
            maximum_session_duration: Some(TimeDelta::from_hours(20)),
            curtain_required: Some(false),
            host_username_match_required: Some(true),
            allow_remote_input: Some(false),
            ..SessionPolicies::default()
        };

        let test_policies_2 = test_policies_1.clone();
        assert_eq!(test_policies_1, test_policies_2);

        let mut test_policies_3 = test_policies_1.clone();
        test_policies_3.allow_file_transfer = None;
        assert_ne!(test_policies_1, test_policies_3);

        let mut test_policies_4 = test_policies_1.clone();
        test_policies_4.maximum_session_duration = Some(TimeDelta::from_hours(10));
        assert_ne!(test_policies_1, test_policies_4);

        let mut test_policies_5 = test_policies_1.clone();
        test_policies_5.host_udp_port_range = PortRange::create(123, 789).unwrap_or_default();
        assert_ne!(test_policies_1, test_policies_5);

        let mut test_policies_6 = test_policies_1.clone();
        test_policies_6.allow_terminal_mode = Some(false);
        assert_ne!(test_policies_1, test_policies_6);

        let mut test_policies_7 = test_policies_1.clone();
        test_policies_7.audio_mode = Some(AudioMode::None);
        assert_ne!(test_policies_1, test_policies_7);
    }

    #[test]
    fn audio_mode_helpers() {
        let mut policies = SessionPolicies::default();
        assert!(policies.is_host_to_client_audio_allowed());
        assert!(policies.is_client_to_host_audio_allowed());

        policies.audio_mode = Some(AudioMode::Unspecified);
        assert!(policies.is_host_to_client_audio_allowed());
        assert!(policies.is_client_to_host_audio_allowed());

        policies.audio_mode = Some(AudioMode::None);
        assert!(!policies.is_host_to_client_audio_allowed());
        assert!(!policies.is_client_to_host_audio_allowed());

        policies.audio_mode = Some(AudioMode::ClientToHost);
        assert!(!policies.is_host_to_client_audio_allowed());
        assert!(policies.is_client_to_host_audio_allowed());

        policies.audio_mode = Some(AudioMode::HostToClient);
        assert!(policies.is_host_to_client_audio_allowed());
        assert!(!policies.is_client_to_host_audio_allowed());

        policies.audio_mode = Some(AudioMode::Both);
        assert!(policies.is_host_to_client_audio_allowed());
        assert!(policies.is_client_to_host_audio_allowed());
    }
}
