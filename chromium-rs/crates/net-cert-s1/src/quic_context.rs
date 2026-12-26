// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/quic/quic_context.h` and `net/quic/quic_context.cc`.
//!
//! QUICHE is not in this tree. Its constants that the defaults use are passed
//! in as [`QuicConstants`]. Its connection helper, clock and random generator
//! are traits that the caller supplies. `QuicContext()` in C++ builds a
//! `QuicChromiumConnectionHelper`, which is not in this crate. Here the
//! caller passes that helper to [`QuicContext::new`], which is the only
//! constructor.
//!
//! The feature flags are read from the [`FeatureList`] that is passed in, not
//! from a global list.

use std::collections::BTreeSet;

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;
use net_base_s3::features;
use net_base_s3::features::QuicDefaults;
use third_party_api::quiche::{
    all_supported_versions, ParsedQuicVersion, ParsedQuicVersionVector, QuicTagVector,
};
use url_s3::scheme_host_port::SchemeHostPort;

use crate::ssl_key_logger;

// The maximum receive window sizes for QUIC sessions and streams.
const QUIC_SESSION_MAX_RECV_WINDOW_SIZE: i32 = 15 * 1024 * 1024; // 15 MB
const QUIC_STREAM_MAX_RECV_WINDOW_SIZE: i32 = 6 * 1024 * 1024; // 6 MB

// The maximum number of undecryptable packets the connection will store.
const MAX_UNDECRYPTABLE_PACKETS: i32 = 100;

/// `kDefaultIdleSessionMigrationPeriod`.
pub const DEFAULT_IDLE_SESSION_MIGRATION_PERIOD: TimeDelta = TimeDelta::from_secs(30);
/// `kDefaultRetransmittableOnWireTimeout`.
pub const DEFAULT_RETRANSMITTABLE_ON_WIRE_TIMEOUT: TimeDelta = TimeDelta::from_millis(200);
/// `kMaxTimeOnNonDefaultNetwork`.
pub const MAX_TIME_ON_NON_DEFAULT_NETWORK: TimeDelta = TimeDelta::from_secs(128);
/// `kMaxMigrationsToNonDefaultNetworkOnWriteError`.
pub const MAX_MIGRATIONS_TO_NON_DEFAULT_NETWORK_ON_WRITE_ERROR: i64 = 5;
/// `kMaxMigrationsToNonDefaultNetworkOnPathDegrading`.
pub const MAX_MIGRATIONS_TO_NON_DEFAULT_NETWORK_ON_PATH_DEGRADING: i64 = 5;
/// `kQuicSocketReceiveBufferSize`: 1 MB.
pub const QUIC_SOCKET_RECEIVE_BUFFER_SIZE: i32 = 1024 * 1024;

/// The constants of QUICHE that the defaults use. QUICHE is not in this tree,
/// so the caller supplies them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuicConstants {
    /// `quic::kPingTimeoutSecs`, in seconds.
    pub ping_timeout_secs: i64,
    /// `quic::kMaxTimeForCryptoHandshakeSecs`, in seconds.
    pub max_time_for_crypto_handshake_secs: i64,
    /// `quic::kInitialIdleTimeoutSecs`, in seconds.
    pub initial_idle_timeout_secs: i64,
    /// `quic::kDefaultMaxPacketSize`, in bytes.
    pub default_max_packet_size: usize,
}

impl QuicConstants {
    /// The same constants, in the form that the feature parameters take.
    pub fn quic_defaults(&self) -> QuicDefaults {
        QuicDefaults {
            max_time_for_crypto_handshake_secs: self.max_time_for_crypto_handshake_secs,
            initial_idle_timeout_secs: self.initial_idle_timeout_secs,
            default_max_packet_size: self.default_max_packet_size,
        }
    }
}

/// `DefaultSupportedQuicVersions`: only the RFC v1 version.
pub fn default_supported_quic_versions() -> ParsedQuicVersionVector {
    vec![ParsedQuicVersion::rfc_v1()]
}

/// `SupportedQuicVersionForProxying`.
pub fn supported_quic_version_for_proxying() -> ParsedQuicVersion {
    ParsedQuicVersion::rfc_v1()
}

/// `ObsoleteQuicVersions`.
pub fn obsolete_quic_versions() -> ParsedQuicVersionVector {
    vec![ParsedQuicVersion::q046(), ParsedQuicVersion::draft29()]
}

/// `AllSupportedQuicVersions`: the QUICHE versions, without the obsolete ones.
pub fn all_supported_quic_versions() -> ParsedQuicVersionVector {
    let obsolete_versions = obsolete_quic_versions();
    all_supported_versions()
        .into_iter()
        .filter(|version| !obsolete_versions.contains(version))
        .collect()
}

/// `GetIdleConnectionTimeout`: 300 seconds with `QuicLongerIdleConnectionTimeout`,
/// and 30 seconds otherwise.
pub fn get_idle_connection_timeout(features: &FeatureList) -> TimeDelta {
    if features.is_enabled(&features::QUIC_LONGER_IDLE_CONNECTION_TIMEOUT) {
        return TimeDelta::from_secs(300);
    }
    TimeDelta::from_secs(30)
}

/// `QuicParams`: the settings of QUIC.
#[derive(Clone, Debug, PartialEq)]
pub struct QuicParams {
    pub supported_versions: ParsedQuicVersionVector,
    pub max_packet_length: usize,
    pub additional_proxy_packet_length: usize,
    pub max_server_configs_stored_in_properties: usize,
    pub force_quic_everywhere: bool,
    pub origins_to_force_quic_on: BTreeSet<SchemeHostPort>,
    pub webtransport_developer_mode: bool,
    pub debug_allow_quic_for_local_trust_anchors: bool,
    pub connection_options: QuicTagVector,
    pub client_connection_options: QuicTagVector,
    pub enable_socket_recv_optimization: bool,
    pub retry_without_alt_svc_on_quic_errors: bool,
    pub close_sessions_on_ip_change: bool,
    pub goaway_sessions_on_ip_change: bool,
    pub idle_connection_timeout: TimeDelta,
    pub ping_timeout: TimeDelta,
    pub reduced_ping_timeout: TimeDelta,
    pub retransmittable_on_wire_timeout: TimeDelta,
    pub max_time_before_crypto_handshake: TimeDelta,
    pub max_idle_time_before_crypto_handshake: TimeDelta,
    pub migrate_sessions_on_network_change_v2: bool,
    pub migrate_sessions_early_v2: bool,
    pub retry_on_alternate_network_before_handshake: bool,
    pub migrate_idle_sessions: bool,
    pub allow_port_migration: bool,
    pub idle_session_migration_period: TimeDelta,
    pub multi_port_probing_interval: i32,
    pub max_time_on_non_default_network: TimeDelta,
    pub max_migrations_to_non_default_network_on_write_error: i64,
    pub max_migrations_to_non_default_network_on_path_degrading: i64,
    pub allow_server_migration: bool,
    pub allow_remote_alt_svc: bool,
    pub estimate_initial_rtt: bool,
    pub initial_rtt_for_handshake: TimeDelta,
    pub disable_tls_zero_rtt: bool,
    pub disable_gquic_zero_rtt: bool,
    pub ios_network_service_type: i32,
    pub initial_delay_for_broken_alternative_service: Option<TimeDelta>,
    pub exponential_backoff_on_initial_delay: Option<bool>,
    pub delay_main_job_with_available_spdy_session: bool,
    pub use_new_alps_codepoint: bool,
    pub enable_origin_frame: bool,
    pub skip_dns_with_origin_frame: bool,
    pub ignore_ip_matching_when_finding_existing_sessions: bool,
    pub enable_debugging_sni_in_transport_param: bool,
}

impl QuicParams {
    /// `QuicParams::QuicParams()`, the default values. The feature flags that
    /// set a default are read from `features`, and the QUICHE constants from
    /// `quic`.
    pub fn new(features: &FeatureList, quic: &QuicConstants) -> Self {
        let ping_timeout = TimeDelta::from_secs(quic.ping_timeout_secs);
        Self {
            supported_versions: default_supported_quic_versions(),
            max_packet_length: quic.default_max_packet_size,
            additional_proxy_packet_length: 100,
            max_server_configs_stored_in_properties: 0,
            force_quic_everywhere: false,
            origins_to_force_quic_on: BTreeSet::new(),
            webtransport_developer_mode: false,
            debug_allow_quic_for_local_trust_anchors: false,
            connection_options: QuicTagVector::new(),
            client_connection_options: QuicTagVector::new(),
            enable_socket_recv_optimization: false,
            retry_without_alt_svc_on_quic_errors: true,
            close_sessions_on_ip_change: false,
            goaway_sessions_on_ip_change: false,
            idle_connection_timeout: get_idle_connection_timeout(features),
            ping_timeout,
            reduced_ping_timeout: ping_timeout,
            retransmittable_on_wire_timeout: TimeDelta::default(),
            max_time_before_crypto_handshake: TimeDelta::from_secs(
                quic.max_time_for_crypto_handshake_secs,
            ),
            max_idle_time_before_crypto_handshake: TimeDelta::from_secs(
                quic.initial_idle_timeout_secs,
            ),
            migrate_sessions_on_network_change_v2: features
                .is_enabled(&features::MIGRATE_SESSIONS_ON_NETWORK_CHANGE_V2),
            migrate_sessions_early_v2: false,
            retry_on_alternate_network_before_handshake: false,
            migrate_idle_sessions: false,
            allow_port_migration: true,
            idle_session_migration_period: DEFAULT_IDLE_SESSION_MIGRATION_PERIOD,
            multi_port_probing_interval: 0,
            max_time_on_non_default_network: MAX_TIME_ON_NON_DEFAULT_NETWORK,
            max_migrations_to_non_default_network_on_write_error:
                MAX_MIGRATIONS_TO_NON_DEFAULT_NETWORK_ON_WRITE_ERROR,
            max_migrations_to_non_default_network_on_path_degrading:
                MAX_MIGRATIONS_TO_NON_DEFAULT_NETWORK_ON_PATH_DEGRADING,
            allow_server_migration: true,
            allow_remote_alt_svc: true,
            estimate_initial_rtt: false,
            initial_rtt_for_handshake: TimeDelta::default(),
            disable_tls_zero_rtt: false,
            disable_gquic_zero_rtt: false,
            ios_network_service_type: 0,
            initial_delay_for_broken_alternative_service: None,
            exponential_backoff_on_initial_delay: None,
            delay_main_job_with_available_spdy_session: false,
            use_new_alps_codepoint: true,
            enable_origin_frame: true,
            skip_dns_with_origin_frame: true,
            ignore_ip_matching_when_finding_existing_sessions: false,
            enable_debugging_sni_in_transport_param: false,
        }
    }
}

/// `quic::QuicConnectionHelperInterface`. The helper gives the clock and the
/// random generator of a connection.
pub trait QuicConnectionHelperInterface {
    /// `GetClock()`.
    fn clock(&self) -> &dyn QuicClock;
    /// `GetRandomGenerator()`.
    fn random_generator(&self) -> &dyn QuicRandom;
}

/// `quic::QuicClock`. QUICHE's clock, which the caller supplies. This crate
/// only passes it on.
pub trait QuicClock {}

/// `quic::QuicRandom`. QUICHE's random generator, which the caller supplies.
/// This crate only passes it on.
pub trait QuicRandom {}

/// `QuicContext`: the connection helper and the settings of QUIC.
pub struct QuicContext {
    helper: Box<dyn QuicConnectionHelperInterface>,
    params: QuicParams,
}

impl QuicContext {
    /// `QuicContext(helper)`, with the default parameters. The C++
    /// `QuicContext()` builds the Chromium helper, so the caller passes that
    /// helper here too.
    pub fn new(
        helper: Box<dyn QuicConnectionHelperInterface>,
        features: &FeatureList,
        quic: &QuicConstants,
    ) -> Self {
        Self {
            helper,
            params: QuicParams::new(features, quic),
        }
    }

    /// `QuicContext::helper()`.
    pub fn helper(&mut self) -> &mut dyn QuicConnectionHelperInterface {
        self.helper.as_mut()
    }

    /// `QuicContext::clock()`.
    pub fn clock(&self) -> &dyn QuicClock {
        self.helper.clock()
    }

    /// `QuicContext::random_generator()`.
    pub fn random_generator(&self) -> &dyn QuicRandom {
        self.helper.random_generator()
    }

    /// `QuicContext::params()`.
    pub fn params(&self) -> &QuicParams {
        &self.params
    }

    /// `QuicContext::params()`, for changing the parameters.
    pub fn params_mut(&mut self) -> &mut QuicParams {
        &mut self.params
    }

    /// `QuicContext::GetDefaultVersion()`: the first supported version. C++
    /// indexes the vector without a check. Here an empty list gives
    /// `Unsupported`.
    pub fn get_default_version(&self) -> ParsedQuicVersion {
        self.params
            .supported_versions
            .first()
            .copied()
            .unwrap_or_else(ParsedQuicVersion::unsupported)
    }

    /// `QuicContext::supported_versions()`.
    pub fn supported_versions(&self) -> &ParsedQuicVersionVector {
        &self.params.supported_versions
    }

    /// `QuicContext::SelectQuicVersion`. Returns the first advertised version
    /// that is supported, or the first supported one when none is advertised.
    /// `Unsupported` when no version matches.
    pub fn select_quic_version(
        &self,
        advertised_versions: &ParsedQuicVersionVector,
    ) -> ParsedQuicVersion {
        let supported_versions = &self.params.supported_versions;
        if advertised_versions.is_empty() {
            return self.get_default_version();
        }
        for advertised in advertised_versions {
            for supported in supported_versions {
                if supported == advertised {
                    return *supported;
                }
            }
        }
        ParsedQuicVersion::unsupported()
    }

    /// `QuicContext::SetHelperForTesting`.
    pub fn set_helper_for_testing(&mut self, helper: Box<dyn QuicConnectionHelperInterface>) {
        self.helper = helper;
    }
}

/// `quic::QuicConfig`: the settings that a QUIC connection sends and accepts.
/// Only the fields that [`initialize_quic_config`] sets are here.
#[derive(Clone, Debug, PartialEq)]
pub struct QuicConfig {
    /// `SetIdleNetworkTimeout`.
    pub idle_network_timeout: TimeDelta,
    /// `set_max_time_before_crypto_handshake`.
    pub max_time_before_crypto_handshake: TimeDelta,
    /// `set_max_idle_time_before_crypto_handshake`.
    pub max_idle_time_before_crypto_handshake: TimeDelta,
    /// `SetConnectionOptionsToSend`.
    pub connection_options: QuicTagVector,
    /// `SetClientConnectionOptions`.
    pub client_connection_options: QuicTagVector,
    /// `set_max_undecryptable_packets`.
    pub max_undecryptable_packets: i32,
    /// `SetInitialSessionFlowControlWindowToSend`.
    pub initial_session_flow_control_window_to_send: i32,
    /// `SetInitialStreamFlowControlWindowToSend`.
    pub initial_stream_flow_control_window_to_send: i32,
    /// `SetBytesForConnectionIdToSend`.
    pub bytes_for_connection_id_to_send: u8,
}

/// The handshake timeout: the feature parameter when `ExtendQuicHandshakeTimeout`
/// is on, and the parameter otherwise.
fn get_quic_handshake_timeout(
    params: &QuicParams,
    features: &FeatureList,
    quic: &QuicConstants,
) -> TimeDelta {
    if features.is_enabled(&features::EXTEND_QUIC_HANDSHAKE_TIMEOUT) {
        return features::quic_handshake_timeout(features, &quic.quic_defaults());
    }
    params.max_time_before_crypto_handshake
}

/// The idle time before the crypto handshake: the feature parameter when
/// `ExtendQuicHandshakeTimeout` is on, and the parameter otherwise.
fn get_max_idle_time_before_crypto_handshake(
    params: &QuicParams,
    features: &FeatureList,
    quic: &QuicConstants,
) -> TimeDelta {
    if features.is_enabled(&features::EXTEND_QUIC_HANDSHAKE_TIMEOUT) {
        return features::max_idle_time_before_crypto_handshake(features, &quic.quic_defaults());
    }
    params.max_idle_time_before_crypto_handshake
}

/// `InitializeQuicConfig`. The C++ `DCHECK_GT` on the idle timeout is not
/// ported.
pub fn initialize_quic_config(
    params: &QuicParams,
    features: &FeatureList,
    quic: &QuicConstants,
) -> QuicConfig {
    QuicConfig {
        idle_network_timeout: params.idle_connection_timeout,
        max_time_before_crypto_handshake: get_quic_handshake_timeout(params, features, quic),
        max_idle_time_before_crypto_handshake: get_max_idle_time_before_crypto_handshake(
            params, features, quic,
        ),
        connection_options: params.connection_options.clone(),
        client_connection_options: params.client_connection_options.clone(),
        max_undecryptable_packets: MAX_UNDECRYPTABLE_PACKETS,
        initial_session_flow_control_window_to_send: QUIC_SESSION_MAX_RECV_WINDOW_SIZE,
        initial_stream_flow_control_window_to_send: QUIC_STREAM_MAX_RECV_WINDOW_SIZE,
        bytes_for_connection_id_to_send: 0,
    }
}

/// `quic::QuicCryptoClientConfig`, the parts that [`configure_quic_crypto_client_config`]
/// uses. The SSL context is in the implementation.
pub trait QuicCryptoClientConfig {
    /// `SSL_CTX_set_keylog_callback` on the context of the config, with the
    /// given callback.
    fn set_keylog_callback(&mut self, callback: fn(&[u8]));

    /// `ConfigureCertificateCompression` on the context of the config.
    fn configure_certificate_compression(&mut self);
}

/// `ConfigureQuicCryptoClientConfig`: sets the key log callback when a key
/// logger is active, and configures certificate compression.
pub fn configure_quic_crypto_client_config(crypto_config: &mut dyn QuicCryptoClientConfig) {
    if ssl_key_logger::is_active() {
        crypto_config.set_keylog_callback(ssl_key_logger::key_log_callback);
    }
    crypto_config.configure_certificate_compression();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::PoisonError;

    #[derive(Debug)]
    struct Clock;
    impl QuicClock for Clock {}

    #[derive(Debug)]
    struct Random;
    impl QuicRandom for Random {}

    struct Helper {
        clock: Clock,
        random: Random,
    }

    impl QuicConnectionHelperInterface for Helper {
        fn clock(&self) -> &dyn QuicClock {
            &self.clock
        }
        fn random_generator(&self) -> &dyn QuicRandom {
            &self.random
        }
    }

    fn helper() -> Box<dyn QuicConnectionHelperInterface> {
        Box::new(Helper {
            clock: Clock,
            random: Random,
        })
    }

    fn constants() -> QuicConstants {
        QuicConstants {
            ping_timeout_secs: 15,
            max_time_for_crypto_handshake_secs: 10,
            initial_idle_timeout_secs: 5,
            default_max_packet_size: 1350,
        }
    }

    fn features(extend_handshake: bool, longer_idle: bool) -> FeatureList {
        let mut list = FeatureList::default();
        list.set_enabled(&features::EXTEND_QUIC_HANDSHAKE_TIMEOUT, extend_handshake);
        list.set_enabled(&features::QUIC_LONGER_IDLE_CONNECTION_TIMEOUT, longer_idle);
        list
    }

    #[test]
    fn version_lists() {
        assert_eq!(
            default_supported_quic_versions(),
            vec![ParsedQuicVersion::rfc_v1()]
        );
        assert_eq!(
            supported_quic_version_for_proxying(),
            ParsedQuicVersion::rfc_v1()
        );
        assert_eq!(
            obsolete_quic_versions(),
            vec![ParsedQuicVersion::q046(), ParsedQuicVersion::draft29()]
        );
        let all = all_supported_quic_versions();
        assert!(!all.contains(&ParsedQuicVersion::q046()));
        assert!(!all.contains(&ParsedQuicVersion::draft29()));
    }

    #[test]
    fn idle_connection_timeout_follows_feature() {
        assert_eq!(
            get_idle_connection_timeout(&features(false, false)),
            TimeDelta::from_secs(30)
        );
        assert_eq!(
            get_idle_connection_timeout(&features(false, true)),
            TimeDelta::from_secs(300)
        );
    }

    #[test]
    fn params_defaults() {
        let params = QuicParams::new(&features(false, true), &constants());
        assert_eq!(params.max_packet_length, 1350);
        assert_eq!(params.additional_proxy_packet_length, 100);
        assert_eq!(params.idle_connection_timeout, TimeDelta::from_secs(300));
        assert_eq!(params.ping_timeout, TimeDelta::from_secs(15));
        assert_eq!(params.reduced_ping_timeout, TimeDelta::from_secs(15));
        assert_eq!(
            params.max_time_before_crypto_handshake,
            TimeDelta::from_secs(10)
        );
        assert_eq!(
            params.max_idle_time_before_crypto_handshake,
            TimeDelta::from_secs(5)
        );
        assert_eq!(
            params.idle_session_migration_period,
            TimeDelta::from_secs(30)
        );
        assert_eq!(
            params.max_time_on_non_default_network,
            TimeDelta::from_secs(128)
        );
        assert_eq!(
            params.max_migrations_to_non_default_network_on_write_error,
            5
        );
        assert!(params.retry_without_alt_svc_on_quic_errors);
        assert!(params.allow_port_migration);
        assert!(params.use_new_alps_codepoint);
        assert!(params.enable_origin_frame);
        assert!(params.skip_dns_with_origin_frame);
        assert!(!params.migrate_sessions_on_network_change_v2);
        assert!(params.origins_to_force_quic_on.is_empty());
        assert_eq!(params.initial_delay_for_broken_alternative_service, None);
    }

    #[test]
    fn context_versions_and_selection() {
        let mut context = QuicContext::new(helper(), &features(false, false), &constants());
        assert_eq!(context.get_default_version(), ParsedQuicVersion::rfc_v1());
        assert_eq!(
            context.supported_versions(),
            &vec![ParsedQuicVersion::rfc_v1()]
        );
        assert_eq!(
            context.select_quic_version(&Vec::new()),
            ParsedQuicVersion::rfc_v1()
        );
        assert_eq!(
            context.select_quic_version(&vec![
                ParsedQuicVersion::draft29(),
                ParsedQuicVersion::rfc_v1()
            ]),
            ParsedQuicVersion::rfc_v1()
        );
        assert_eq!(
            context.select_quic_version(&vec![ParsedQuicVersion::draft29()]),
            ParsedQuicVersion::unsupported()
        );
        context.params_mut().supported_versions.clear();
        assert_eq!(
            context.get_default_version(),
            ParsedQuicVersion::unsupported()
        );
        context.set_helper_for_testing(helper());
        let _ = context.clock();
        let _ = context.random_generator();
        let _ = context.helper();
        assert!(context.params().allow_remote_alt_svc);
    }

    #[test]
    fn initialize_quic_config_uses_defaults_without_feature() {
        let quic = constants();
        let features = features(false, false);
        let params = QuicParams::new(&features, &quic);
        let config = initialize_quic_config(&params, &features, &quic);
        assert_eq!(config.idle_network_timeout, TimeDelta::from_secs(30));
        assert_eq!(
            config.max_time_before_crypto_handshake,
            TimeDelta::from_secs(10)
        );
        assert_eq!(
            config.max_idle_time_before_crypto_handshake,
            TimeDelta::from_secs(5)
        );
        assert_eq!(config.max_undecryptable_packets, 100);
        assert_eq!(
            config.initial_session_flow_control_window_to_send,
            15 * 1024 * 1024
        );
        assert_eq!(
            config.initial_stream_flow_control_window_to_send,
            6 * 1024 * 1024
        );
        assert_eq!(config.bytes_for_connection_id_to_send, 0);
    }

    #[test]
    fn initialize_quic_config_uses_feature_parameters() {
        let quic = constants();
        let mut features = features(true, false);
        features.set_param(
            &features::EXTEND_QUIC_HANDSHAKE_TIMEOUT,
            "QuicHandshakeTimeout",
            "42s",
        );
        features.set_param(
            &features::EXTEND_QUIC_HANDSHAKE_TIMEOUT,
            "MaxIdleTimeBeforeCryptoHandshake",
            "7s",
        );
        let params = QuicParams::new(&features, &quic);
        let config = initialize_quic_config(&params, &features, &quic);
        assert_eq!(
            config.max_time_before_crypto_handshake,
            TimeDelta::from_secs(42)
        );
        assert_eq!(
            config.max_idle_time_before_crypto_handshake,
            TimeDelta::from_secs(7)
        );
    }

    #[derive(Default)]
    struct FakeCryptoConfig {
        keylog_set: bool,
        compression_set: bool,
    }

    impl QuicCryptoClientConfig for FakeCryptoConfig {
        fn set_keylog_callback(&mut self, _callback: fn(&[u8])) {
            self.keylog_set = true;
        }
        fn configure_certificate_compression(&mut self) {
            self.compression_set = true;
        }
    }

    #[test]
    fn configure_crypto_client_config_always_configures_compression() {
        let _guard = crate::ssl_key_logger::tests::KEY_LOGGER_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut config = FakeCryptoConfig::default();
        configure_quic_crypto_client_config(&mut config);
        assert!(config.compression_set);
        assert!(!config.keylog_set);

        crate::ssl_key_logger::set_ssl_key_logger(Some(Box::new(NoopLogger)));
        let mut config = FakeCryptoConfig::default();
        configure_quic_crypto_client_config(&mut config);
        crate::ssl_key_logger::set_ssl_key_logger(None);
        assert!(config.keylog_set);
        assert!(config.compression_set);
    }

    struct NoopLogger;

    impl crate::ssl_key_logger::SSLKeyLogger for NoopLogger {
        fn write_line(&mut self, _line: &[u8]) {}
    }
}
