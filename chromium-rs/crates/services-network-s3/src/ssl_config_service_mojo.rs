// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/ssl_config_service_mojo.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::services::network::public::mojom::ssl_config::{SSLConfig, SSLConfigClient};
use net_base_s4::ech_mode::EchMode;
use net_cert_s1::cert_verifier::{CertVerifier, Config as CertVerifierConfig};
use net_cert_s1::ssl_config_service::{ObserverList, SSLConfigService, SSLContextConfig};
use net_cert_s3::ech_mode_getter::EchModeGetter;

use crate::ssl_config_type_converter::{
    mojo_ssl_config_to_cert_verifier_config, mojo_ssl_config_to_ssl_context_config,
};

/// Returns true if `hostname` is a subdomain of `pattern`, or equal to it.
fn is_subdomain(hostname: &[u8], pattern: &[u8]) -> bool {
    if hostname == pattern {
        return true;
    }
    if hostname.len() <= pattern.len() + 1 {
        return false;
    }
    if !hostname.ends_with(pattern) {
        return false;
    }
    hostname[hostname.len() - pattern.len() - 1] == b'.'
}

/// Sets the configuration of a certificate verifier.
type SetCertVerifierConfig = Rc<dyn Fn(&CertVerifierConfig)>;

/// The state that changes with the configuration.
struct State {
    ech_enabled: bool,
    ssl_context_config: SSLContextConfig,
    cert_verifier_config: CertVerifierConfig,
    /// Sets the configuration of the certificate verifier. It is `None` until
    /// [`SSLConfigServiceMojo::set_cert_verifier_for_configuring`] is called.
    /// It holds the verifier weakly, as C++ holds a raw pointer.
    set_cert_verifier_config: Option<SetCertVerifierConfig>,
    /// The domains and subdomains where connections may be shared when client
    /// certificates are used, from enterprise policy.
    client_cert_pooling_policy: Vec<String>,
}

struct Inner {
    observers: ObserverList,
    state: RefCell<State>,
    ech_mode_getter: Option<Box<dyn EchModeGetter>>,
    /// The receiver of the config updates. It is kept here so that the pipe
    /// stays open, as the C++ member does.
    receiver: RefCell<Option<Receiver<dyn SSLConfigClient>>>,
}

/// The `SSLConfigClient` end of the pipe. It holds the service weakly, so that
/// the pipe does not keep the service alive.
struct ConfigClient {
    inner: Weak<Inner>,
}

impl SSLConfigClient for ConfigClient {
    fn on_ssl_config_updated(&self, ssl_config: SSLConfig) {
        if let Some(inner) = self.inner.upgrade() {
            inner.on_ssl_config_updated(ssl_config);
        }
    }
}

impl Inner {
    /// `SSLConfigServiceMojo::OnSSLConfigUpdated()`.
    fn on_ssl_config_updated(&self, ssl_config: SSLConfig) {
        // Connection pooling does not take the ECH mode into account. If ECH is
        // turned on or off by a policy change, the connections are updated, so
        // that the new policy applies. A change of policy is the only way to
        // change the ECH mode of a host.
        let (force_notification, old_config, new_config, cert_update) = {
            let mut state = self.state.borrow_mut();
            let force_notification = state.client_cert_pooling_policy
                != ssl_config.client_cert_pooling_policy
                || state.ech_enabled != ssl_config.ech_enabled;
            state.ech_enabled = ssl_config.ech_enabled;
            state.client_cert_pooling_policy = ssl_config.client_cert_pooling_policy.clone();
            let old_config = state.ssl_context_config.clone();
            state.ssl_context_config = mojo_ssl_config_to_ssl_context_config(&ssl_config);
            let new_config = state.ssl_context_config.clone();

            let old_cert_verifier_config = state.cert_verifier_config.clone();
            state.cert_verifier_config = mojo_ssl_config_to_cert_verifier_config(&ssl_config);
            let cert_update = match &state.set_cert_verifier_config {
                Some(set) if old_cert_verifier_config != state.cert_verifier_config => {
                    Some((Rc::clone(set), state.cert_verifier_config.clone()))
                }
                _ => None,
            };
            (force_notification, old_config, new_config, cert_update)
        };
        // The observers can call back into the service, so no borrow is held.
        // This is `ProcessConfigUpdate`.
        self.process_config_update_now(&old_config, &new_config, force_notification);
        if let Some((set, config)) = cert_update {
            set(&config);
        }
    }

    fn process_config_update_now(
        &self,
        old_config: &SSLContextConfig,
        new_config: &SSLContextConfig,
        force_notification: bool,
    ) {
        if old_config != new_config || force_notification {
            self.observers.notify_ssl_context_config_change();
        }
    }
}

/// `network::SSLConfigServiceMojo`: an `SSLConfigClient` that is also a
/// `net::SSLConfigService`. It listens to SSLConfig changes on a Mojo pipe and
/// gives the updated configuration.
pub struct SSLConfigServiceMojo {
    inner: Rc<Inner>,
}

impl SSLConfigServiceMojo {
    /// If `ssl_config_client_receiver` is `None`, the service keeps the initial
    /// configuration. If `ech_mode_getter` is set, it gives the ECH policy;
    /// otherwise [`SSLConfigService::get_ech_mode`] returns `kOpportunistic`.
    pub fn new(
        initial_config: Option<SSLConfig>,
        ssl_config_client_receiver: Option<PendingReceiver<dyn SSLConfigClient>>,
        ech_mode_getter: Option<Box<dyn EchModeGetter>>,
    ) -> Self {
        let mut state = State {
            ech_enabled: true,
            ssl_context_config: SSLContextConfig::default(),
            cert_verifier_config: CertVerifierConfig::default(),
            set_cert_verifier_config: None,
            client_cert_pooling_policy: Vec::new(),
        };
        if let Some(initial) = &initial_config {
            state.ech_enabled = initial.ech_enabled;
            state.cert_verifier_config = mojo_ssl_config_to_cert_verifier_config(initial);
            state.ssl_context_config = mojo_ssl_config_to_ssl_context_config(initial);
            state.client_cert_pooling_policy = initial.client_cert_pooling_policy.clone();
        }
        let inner = Rc::new(Inner {
            observers: ObserverList::new(),
            state: RefCell::new(state),
            ech_mode_getter,
            receiver: RefCell::new(None),
        });
        if let Some(pending) = ssl_config_client_receiver {
            let client: Rc<dyn SSLConfigClient> = Rc::new(ConfigClient {
                inner: Rc::downgrade(&inner),
            });
            *inner.receiver.borrow_mut() = Some(pending.bind(client));
        }
        Self { inner }
    }

    /// `SetCertVerifierForConfiguring(net::CertVerifier*)`. The configuration is
    /// sent to `cert_verifier` now, and on each change. `None` stops that. The
    /// verifier is held weakly, so it must live as long as the service uses it,
    /// as in C++.
    pub fn set_cert_verifier_for_configuring<V: CertVerifier + 'static>(
        &self,
        cert_verifier: Option<Weak<V>>,
    ) {
        let (setter, config) = {
            let mut state = self.inner.state.borrow_mut();
            state.set_cert_verifier_config = cert_verifier.map(|verifier| {
                let set: SetCertVerifierConfig = Rc::new(move |config: &CertVerifierConfig| {
                    if let Some(verifier) = verifier.upgrade() {
                        verifier.set_config(config);
                    }
                });
                set
            });
            (
                state.set_cert_verifier_config.clone(),
                state.cert_verifier_config.clone(),
            )
        };
        if let Some(set) = setter {
            set(&config);
        }
    }
}

impl SSLConfigService for SSLConfigServiceMojo {
    fn observers(&self) -> &ObserverList {
        &self.inner.observers
    }

    fn get_ssl_context_config(&self) -> SSLContextConfig {
        self.inner.state.borrow().ssl_context_config.clone()
    }

    /// If an ECH getter is set, the mode comes from it. Otherwise the default
    /// `kOpportunistic` is returned. A disabled ECH policy wins over both.
    fn get_ech_mode(&self, hostname: &str) -> EchMode {
        if !self.inner.state.borrow().ech_enabled {
            return EchMode::Disabled;
        }
        match &self.inner.ech_mode_getter {
            Some(getter) => getter.get_ech_mode(hostname),
            None => EchMode::Opportunistic,
        }
    }

    /// Hostnames and the patterns of the policy must be canonical before they are
    /// compared. A pattern that starts with a dot matches the hostname exactly,
    /// without the dot. Other patterns match the hostname and its subdomains.
    fn can_share_connection_with_client_certs(&self, hostname: &str) -> bool {
        let state = self.inner.state.borrow();
        let hostname = hostname.as_bytes();
        for pattern in &state.client_cert_pooling_policy {
            let pattern = pattern.as_bytes();
            if pattern.is_empty() {
                continue;
            }
            // If the pattern starts with a '.', the hostname must equal the rest
            // of the pattern exactly.
            if pattern[0] == b'.' {
                if &pattern[1..] == hostname {
                    return true;
                }
                continue;
            }
            if is_subdomain(hostname, pattern) {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    //! The tests of `ssl_config_service_mojo_unittest.cc`. The C++ tests create a
    //! `NetworkContext` and read the SSL config service of its request context.
    //! `NetworkContext` is not in this slice, so these tests build the
    //! `SSLConfigServiceMojo` directly, with the same mojom configs. The
    //! `NetworkContext` parts of the tests are not ported; see lib.rs.

    use super::*;
    use crate::ssl_config_type_converter::SSL_GROUP_MLKEM1024;
    use chromium_base::feature::FeatureList;
    use chromium_mojom::services::network::public::mojom::ssl_config::{
        SSLNamedGroupsPreset, SSLVersion,
    };
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s3::features;
    use net_cert_s1::cert_verifier::{RequestParams, VerifiedCertCallback};
    use net_cert_s1::ssl_config_service::{
        Observer, SSL_GROUP_SECP256R1, SSL_GROUP_SECP384R1, SSL_GROUP_X25519,
        SSL_GROUP_X25519_MLKEM768,
    };
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use net_ssl_s1::ssl_config::{
        DEFAULT_SSL_VERSION_MAX, DEFAULT_SSL_VERSION_MIN, SSL_PROTOCOL_VERSION_TLS1_2,
        SSL_PROTOCOL_VERSION_TLS1_3,
    };
    use net_ssl_s1::x509_certificate::X509Certificate;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// `TestSSLConfigServiceObserver`. It counts the changes. The C++ observer
    /// also reads the config at each change; the config is checked by the test
    /// after the update, as the update notifies synchronously.
    #[derive(Default)]
    struct CountingObserver {
        changes: AtomicUsize,
    }

    impl Observer for CountingObserver {
        fn on_ssl_context_config_changed(&self) {
            self.changes.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// `TestCertVerifierConfigObserver`: a verifier that only records the
    /// configuration it is given.
    #[derive(Default)]
    struct RecordingCertVerifier {
        configs: RefCell<Vec<CertVerifierConfig>>,
    }

    impl CertVerifier for RecordingCertVerifier {
        type VerifyResult = ();

        fn verify(
            &self,
            _params: &RequestParams,
            _verify_result: &mut Self::VerifyResult,
            _callback: CompletionOnceCallback,
            _out_req: &mut Option<Box<dyn net_cert_s1::cert_verifier::Request>>,
            _net_log: &NetLogWithSource<'_>,
        ) -> i32 {
            panic!("Verify should not be called by tests");
        }

        fn verify_2qwac_binding(
            &self,
            _binding: &str,
            _hostname: &str,
            _tls_cert: &Arc<dyn X509Certificate>,
            _callback: VerifiedCertCallback,
            _net_log: &NetLogWithSource<'_>,
        ) {
            panic!("Verify2QwacBinding should not be called by tests");
        }

        fn set_config(&self, config: &CertVerifierConfig) {
            self.configs.borrow_mut().push(config.clone());
        }

        fn add_observer(&self, _observer: &Arc<dyn net_cert_s1::cert_verifier::Observer>) {}

        fn remove_observer(&self, _observer: &Arc<dyn net_cert_s1::cert_verifier::Observer>) {}
    }

    fn last_cert_config(verifier: &RecordingCertVerifier) -> CertVerifierConfig {
        verifier
            .configs
            .borrow()
            .last()
            .cloned()
            .unwrap_or_default()
    }

    /// Creates the service with `initial` and an observer that counts changes.
    fn service_with(initial: Option<SSLConfig>) -> (SSLConfigServiceMojo, Arc<CountingObserver>) {
        let service = SSLConfigServiceMojo::new(initial, None, None);
        let observer = Arc::new(CountingObserver::default());
        let as_observer: Arc<dyn Observer> = observer.clone();
        service.add_observer(&as_observer);
        (service, observer)
    }

    /// `OnSSLConfigUpdated` as the client of the pipe calls it.
    fn update(service: &SSLConfigServiceMojo, config: SSLConfig) {
        service.inner.on_ssl_config_updated(config);
    }

    /// `NetworkServiceSSLConfigServiceTest.NoSSLConfig`.
    #[test]
    fn no_ssl_config() {
        let (service, _) = service_with(None);
        assert_eq!(
            service.get_ssl_context_config(),
            SSLContextConfig::default()
        );
        assert_eq!(
            DEFAULT_SSL_VERSION_MIN,
            service.get_ssl_context_config().version_min
        );
        assert_eq!(
            DEFAULT_SSL_VERSION_MAX,
            service.get_ssl_context_config().version_max
        );
    }

    /// `NetworkServiceSSLConfigServiceTest.Default`.
    #[test]
    fn default_config() {
        let (service, _) = service_with(Some(SSLConfig::default()));
        assert_eq!(
            service.get_ssl_context_config(),
            SSLContextConfig::default()
        );
        assert_eq!(
            DEFAULT_SSL_VERSION_MIN,
            service.get_ssl_context_config().version_min
        );
        assert_eq!(
            DEFAULT_SSL_VERSION_MAX,
            service.get_ssl_context_config().version_max
        );
    }

    /// `NetworkServiceSSLConfigServiceTest.DefaultCertConfig`.
    #[test]
    fn default_cert_config() {
        let verifier = Rc::new(RecordingCertVerifier::default());
        let (service, _) = service_with(Some(SSLConfig::default()));
        service.set_cert_verifier_for_configuring(Some(Rc::downgrade(&verifier)));
        assert_eq!(last_cert_config(&verifier), CertVerifierConfig::default());
    }

    /// Runs the cert conversion checks of `RunCertConversionTests`.
    fn run_cert_conversion_tests(mojo_config: SSLConfig, expected: CertVerifierConfig) {
        let verifier = Rc::new(RecordingCertVerifier::default());
        let (service, observer) = service_with(Some(mojo_config.clone()));
        assert_ne!(CertVerifierConfig::default(), expected);
        service.set_cert_verifier_for_configuring(Some(Rc::downgrade(&verifier)));
        assert_eq!(last_cert_config(&verifier), expected);

        update(&service, SSLConfig::default());
        assert_eq!(last_cert_config(&verifier), CertVerifierConfig::default());
        assert_ne!(CertVerifierConfig::default(), expected);

        update(&service, mojo_config);
        assert_eq!(last_cert_config(&verifier), expected);
        // The certificate settings do not change the SSL context config.
        assert_eq!(observer.changes.load(Ordering::SeqCst), 0);
    }

    /// Runs the SSL context conversion checks of `RunConversionTests`.
    fn run_conversion_tests(mojo_config: SSLConfig, expected: SSLContextConfig) {
        assert_ne!(SSLContextConfig::default(), expected);
        let (service, observer) = service_with(Some(mojo_config.clone()));
        assert_eq!(service.get_ssl_context_config(), expected);
        assert_ne!(
            service.get_ssl_context_config(),
            SSLContextConfig::default()
        );

        update(&service, SSLConfig::default());
        assert_eq!(
            service.get_ssl_context_config(),
            SSLContextConfig::default()
        );
        assert_ne!(service.get_ssl_context_config(), expected);

        update(&service, mojo_config);
        assert_eq!(service.get_ssl_context_config(), expected);
        assert_eq!(observer.changes.load(Ordering::SeqCst), 2);
    }

    /// `NetworkServiceSSLConfigServiceTest.RevCheckingEnabled`.
    #[test]
    fn rev_checking_enabled() {
        let expected = CertVerifierConfig {
            enable_rev_checking: true,
            ..CertVerifierConfig::default()
        };
        let mojo_config = SSLConfig {
            rev_checking_enabled: expected.enable_rev_checking,
            ..SSLConfig::default()
        };
        run_cert_conversion_tests(mojo_config, expected);
    }

    /// `NetworkServiceSSLConfigServiceTest.RevCheckingRequiredLocalTrustAnchors`.
    #[test]
    fn rev_checking_required_local_trust_anchors() {
        let expected = CertVerifierConfig {
            require_rev_checking_local_anchors: true,
            ..CertVerifierConfig::default()
        };
        let mojo_config = SSLConfig {
            rev_checking_required_local_anchors: expected.require_rev_checking_local_anchors,
            ..SSLConfig::default()
        };
        run_cert_conversion_tests(mojo_config, expected);
    }

    /// `NetworkServiceSSLConfigServiceTest.SSLVersion`.
    #[test]
    fn ssl_version() {
        let table = [
            (SSLVersion::kTLS12, SSL_PROTOCOL_VERSION_TLS1_2),
            (SSLVersion::kTLS13, SSL_PROTOCOL_VERSION_TLS1_3),
        ];
        for (min_index, (min_mojo, min_net)) in table.iter().enumerate() {
            for (max_mojo, max_net) in table.iter().skip(min_index) {
                if *min_net == SSLContextConfig::default().version_min
                    && *max_net == SSLContextConfig::default().version_max
                {
                    continue;
                }
                let expected = SSLContextConfig {
                    version_min: *min_net,
                    version_max: *max_net,
                    ..SSLContextConfig::default()
                };
                let mojo_config = SSLConfig {
                    version_min: *min_mojo,
                    version_max: *max_mojo,
                    ..SSLConfig::default()
                };
                run_conversion_tests(mojo_config, expected);
            }
        }
    }

    /// `NetworkServiceSSLConfigServiceTest.InitialConfigDisableCipherSuite`.
    #[test]
    fn initial_config_disable_cipher_suite() {
        let expected = SSLContextConfig {
            disabled_cipher_suites: vec![0x0004],
            ..SSLContextConfig::default()
        };
        let mojo_config = SSLConfig {
            disabled_cipher_suites: expected.disabled_cipher_suites.clone(),
            ..SSLConfig::default()
        };
        run_conversion_tests(mojo_config, expected);
    }

    /// `NetworkServiceSSLConfigServiceTest.InitialConfigDisableTwoCipherSuites`.
    #[test]
    fn initial_config_disable_two_cipher_suites() {
        let expected = SSLContextConfig {
            disabled_cipher_suites: vec![0x0004, 0x0005],
            ..SSLContextConfig::default()
        };
        let mojo_config = SSLConfig {
            disabled_cipher_suites: expected.disabled_cipher_suites.clone(),
            ..SSLConfig::default()
        };
        run_conversion_tests(mojo_config, expected);
    }

    /// `NetworkServiceSSLConfigServiceTest.CanShareConnectionWithClientCerts`.
    #[test]
    fn can_share_connection_with_client_certs() {
        let (service, observer) = service_with(None);
        assert!(!service.can_share_connection_with_client_certs("example.com"));
        assert!(!service.can_share_connection_with_client_certs("example.net"));

        let mojo_config = SSLConfig {
            client_cert_pooling_policy: vec![".example.com".into(), "example.net".into()],
            ..SSLConfig::default()
        };
        update(&service, mojo_config);
        assert!(service.can_share_connection_with_client_certs("example.com"));
        assert!(!service.can_share_connection_with_client_certs("sub.example.com"));
        assert!(service.can_share_connection_with_client_certs("example.net"));
        assert!(service.can_share_connection_with_client_certs("sub.example.net"));
        assert!(service.can_share_connection_with_client_certs("sub.sub.example.net"));
        assert!(!service.can_share_connection_with_client_certs("notexample.net"));
        assert!(!service.can_share_connection_with_client_certs("example.org"));

        update(&service, SSLConfig::default());
        assert!(!service.can_share_connection_with_client_certs("example.com"));
        assert!(!service.can_share_connection_with_client_certs("example.net"));
        assert_eq!(observer.changes.load(Ordering::SeqCst), 2);
    }

    /// `NetworkServiceSSLConfigServiceNamedGroupsTest.NamedGroupsDefaultPreset`,
    /// for both values of the `TLSKeyExchangeECCPreferP384` feature.
    fn named_groups_default_preset(prefer_p384: bool) {
        let (service, _) = service_with(Some(SSLConfig::default()));
        let net_config = service.get_ssl_context_config();
        let mut features = FeatureList::default();
        features.set_enabled(&features::TLS_KEY_EXCHANGE_ECC_PREFER_P384, prefer_p384);

        let expected_supported_groups = if prefer_p384 {
            vec![
                SSL_GROUP_X25519_MLKEM768,
                SSL_GROUP_SECP384R1,
                SSL_GROUP_X25519,
                SSL_GROUP_SECP256R1,
            ]
        } else {
            vec![
                SSL_GROUP_X25519_MLKEM768,
                SSL_GROUP_X25519,
                SSL_GROUP_SECP256R1,
                SSL_GROUP_SECP384R1,
            ]
        };
        assert_eq!(
            net_config.get_supported_groups(&features, false),
            expected_supported_groups
        );

        let expected_key_shares = if prefer_p384 {
            vec![
                SSL_GROUP_X25519_MLKEM768,
                SSL_GROUP_SECP384R1,
                SSL_GROUP_X25519,
            ]
        } else {
            vec![SSL_GROUP_X25519_MLKEM768, SSL_GROUP_X25519]
        };
        assert_eq!(
            net_config.get_supported_groups(&features, true),
            expected_key_shares
        );
    }

    #[test]
    fn named_groups_default_preset_prefer_p384_off() {
        named_groups_default_preset(false);
    }

    #[test]
    fn named_groups_default_preset_prefer_p384_on() {
        named_groups_default_preset(true);
    }

    /// `NetworkServiceSSLConfigServiceNamedGroupsTest.NamedGroupsCnsa2Preset`.
    #[test]
    fn named_groups_cnsa2_preset() {
        for prefer_p384 in [false, true] {
            let mojo_config = SSLConfig {
                named_groups_preset: SSLNamedGroupsPreset::kCnsa2,
                ..SSLConfig::default()
            };
            let (service, _) = service_with(Some(mojo_config));
            let net_config = service.get_ssl_context_config();
            let mut features = FeatureList::default();
            features.set_enabled(&features::TLS_KEY_EXCHANGE_ECC_PREFER_P384, prefer_p384);

            let expected_supported_groups = vec![
                SSL_GROUP_MLKEM1024,
                SSL_GROUP_X25519_MLKEM768,
                SSL_GROUP_SECP384R1,
                SSL_GROUP_SECP256R1,
                SSL_GROUP_X25519,
            ];
            assert_eq!(
                net_config.get_supported_groups(&features, false),
                expected_supported_groups
            );
            let expected_key_shares = vec![SSL_GROUP_X25519_MLKEM768, SSL_GROUP_X25519];
            assert_eq!(
                net_config.get_supported_groups(&features, true),
                expected_key_shares
            );
        }
    }

    /// `NetworkServiceSSLConfigServiceTest.Tls13CipherPreferAes256`.
    #[test]
    fn tls13_cipher_prefer_aes_256() {
        let expected = SSLContextConfig {
            tls13_cipher_prefer_aes_256: true,
            ..SSLContextConfig::default()
        };
        let mojo_config = SSLConfig {
            tls13_cipher_prefer_aes_256: true,
            ..SSLConfig::default()
        };
        run_conversion_tests(mojo_config, expected);
    }

    /// The ECH getter that the NetworkContext gives when the platform policy is
    /// used. The real one reads the policy of the platform, which is not in this
    /// slice, so the test uses a getter that returns one of the three modes.
    struct PlatformEchPolicy;

    impl EchModeGetter for PlatformEchPolicy {
        fn get_ech_mode(&self, _hostname: &str) -> EchMode {
            EchMode::Opportunistic
        }
    }

    /// `NetworkServiceSSLConfigServiceTest.GetEchMode`, with the platform policy
    /// part. The platform query may return any of the three modes, as the C++
    /// test allows, and the test checks only that it returns one of them.
    #[test]
    fn get_ech_mode_platform_policy() {
        let service = SSLConfigServiceMojo::new(
            Some(SSLConfig::default()),
            None,
            Some(Box::new(PlatformEchPolicy)),
        );
        let mode = service.get_ech_mode("example.com");
        assert!(matches!(
            mode,
            EchMode::Disabled | EchMode::Opportunistic | EchMode::Strict
        ));
    }

    /// `NetworkServiceSSLConfigServiceTest.GetEchMode`, without the platform
    /// policy part, which is in `get_ech_mode_platform_policy`.
    #[test]
    fn get_ech_mode() {
        let (service, observer) = service_with(Some(SSLConfig::default()));
        assert_eq!(EchMode::Opportunistic, service.get_ech_mode("example.com"));

        let disabled = SSLConfig {
            ech_enabled: false,
            ..SSLConfig::default()
        };
        let (service, observer2) = service_with(Some(disabled));
        assert_eq!(EchMode::Disabled, service.get_ech_mode("example.com"));

        update(
            &service,
            SSLConfig {
                ech_enabled: true,
                ..SSLConfig::default()
            },
        );
        assert_eq!(EchMode::Opportunistic, service.get_ech_mode("example.com"));

        update(
            &service,
            SSLConfig {
                ech_enabled: false,
                ..SSLConfig::default()
            },
        );
        assert_eq!(EchMode::Disabled, service.get_ech_mode("example.com"));
        assert_eq!(observer.changes.load(Ordering::SeqCst), 0);
        assert_eq!(observer2.changes.load(Ordering::SeqCst), 2);
    }
}
