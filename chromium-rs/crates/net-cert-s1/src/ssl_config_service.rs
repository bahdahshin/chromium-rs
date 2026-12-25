// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_config_service.h` and `net/ssl/ssl_config_service.cc`.
//!
//! `base::ObserverList` keeps raw pointers, which the owner removes before the
//! observer is destroyed. Here the list keeps [`Weak`] references, so that
//! observers are not kept alive. Observers are passed as `&Arc<dyn Observer>`.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::Time;
use net_base_s3::features;
use net_base_s4::ech_mode::EchMode;
use net_ssl_s1::ssl_config::{DEFAULT_SSL_VERSION_MAX, DEFAULT_SSL_VERSION_MIN};

/// `SSL_GROUP_X25519_MLKEM768` from BoringSSL. This is the IANA codepoint.
pub const SSL_GROUP_X25519_MLKEM768: u16 = 0x11ec;
/// `SSL_GROUP_X25519` from BoringSSL.
pub const SSL_GROUP_X25519: u16 = 0x001d;
/// `SSL_GROUP_SECP256R1` from BoringSSL.
pub const SSL_GROUP_SECP256R1: u16 = 0x0017;
/// `SSL_GROUP_SECP384R1` from BoringSSL.
pub const SSL_GROUP_SECP384R1: u16 = 0x0018;

// The default NamedGroups supported by Chromium. This list matches the result
// of prepending X25519MLKEM768 to BoringSSL's default groups.
const DEFAULT_SSL_SUPPORTED_GROUPS: [SSLNamedGroupInfo; 4] = [
    SSLNamedGroupInfo {
        group_id: SSL_GROUP_X25519_MLKEM768,
        send_key_share: true,
    },
    SSLNamedGroupInfo {
        group_id: SSL_GROUP_X25519,
        send_key_share: true,
    },
    SSLNamedGroupInfo {
        group_id: SSL_GROUP_SECP256R1,
        send_key_share: false,
    },
    SSLNamedGroupInfo {
        group_id: SSL_GROUP_SECP384R1,
        send_key_share: false,
    },
];

// The default list, with P-384 as the most preferred ECC group and in the
// initial key shares.
const ECC_PREFER_P384_SSL_SUPPORTED_GROUPS: [SSLNamedGroupInfo; 4] = [
    SSLNamedGroupInfo {
        group_id: SSL_GROUP_X25519_MLKEM768,
        send_key_share: true,
    },
    SSLNamedGroupInfo {
        group_id: SSL_GROUP_SECP384R1,
        send_key_share: true,
    },
    SSLNamedGroupInfo {
        group_id: SSL_GROUP_X25519,
        send_key_share: true,
    },
    SSLNamedGroupInfo {
        group_id: SSL_GROUP_SECP256R1,
        send_key_share: false,
    },
];

/// `SSLNamedGroupInfo`: a named group and whether a key share is sent for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SSLNamedGroupInfo {
    pub group_id: u16,
    pub send_key_share: bool,
}

/// `TimeBoundTrustAnchorIDs`: trust anchor IDs that are used until a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeBoundTrustAnchorIDs {
    pub max_usable_time: Time,
    pub trust_anchor_ids: Vec<u8>,
}

/// `SSLContextConfig`: the settings of the SSL contexts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SSLContextConfig {
    pub version_min: u16,
    pub version_max: u16,
    pub disabled_cipher_suites: Vec<u16>,
    pub tls13_cipher_prefer_aes_256: bool,
    pub supported_named_groups: Option<Vec<SSLNamedGroupInfo>>,
    pub time_bound_trust_anchor_ids: Option<TimeBoundTrustAnchorIDs>,
    pub trust_anchor_ids: Vec<u8>,
}

impl Default for SSLContextConfig {
    fn default() -> Self {
        Self {
            version_min: DEFAULT_SSL_VERSION_MIN,
            version_max: DEFAULT_SSL_VERSION_MAX,
            disabled_cipher_suites: Vec::new(),
            tls13_cipher_prefer_aes_256: false,
            supported_named_groups: None,
            time_bound_trust_anchor_ids: None,
            trust_anchor_ids: Vec::new(),
        }
    }
}

impl SSLContextConfig {
    /// `SSLContextConfig::GetSupportedGroups`. The explicit
    /// `supported_named_groups` wins over the defaults. The P-384 preference
    /// is read from `features`. With `key_shares_only`, only the groups that
    /// send a key share are returned.
    pub fn get_supported_groups(&self, features: &FeatureList, key_shares_only: bool) -> Vec<u16> {
        let supported_groups: &[SSLNamedGroupInfo] = match &self.supported_named_groups {
            Some(groups) => groups,
            None => {
                if features.is_enabled(&features::TLS_KEY_EXCHANGE_ECC_PREFER_P384) {
                    &ECC_PREFER_P384_SSL_SUPPORTED_GROUPS
                } else {
                    &DEFAULT_SSL_SUPPORTED_GROUPS
                }
            }
        };
        supported_groups
            .iter()
            .filter(|group| !key_shares_only || group.send_key_share)
            .map(|group| group.group_id)
            .collect()
    }

    /// `SSLContextConfig::RequestServerPadding`. `None` when the padding
    /// feature is off. Otherwise the padding length, saturated to `u16`.
    pub fn request_server_padding(&self, features: &FeatureList) -> Option<u16> {
        if !features.is_enabled(&features::ADD_TLS_SERVER_HANDSHAKE_PADDING) {
            return None;
        }
        let bytes = features::ADD_TLS_SERVER_HANDSHAKE_PADDING_BYTES.get(features);
        // `base::saturated_cast<uint16_t>`: a negative value gives 0.
        Some(u16::try_from(bytes.clamp(0, i32::from(u16::MAX))).unwrap_or(u16::MAX))
    }

    /// `SSLContextConfig::ShouldAdvertiseTrustAnchorIDs`. Only `trust_anchor_ids`
    /// is used, since `time_bound_trust_anchor_ids` is never set without it.
    pub fn should_advertise_trust_anchor_ids(&self) -> bool {
        !self.trust_anchor_ids.is_empty()
    }

    /// `SSLContextConfig::SelectAllTrustAnchorIDs`. `now` is `base::Time::Now()`
    /// in C++, which the caller passes here. The time-bound IDs are used until
    /// their maximum usable time, and then the plain list is used.
    pub fn select_all_trust_anchor_ids(&self, now: Time) -> &[u8] {
        if let Some(time_bound) = &self.time_bound_trust_anchor_ids {
            if now <= time_bound.max_usable_time {
                return &time_bound.trust_anchor_ids;
            }
        }
        &self.trust_anchor_ids
    }
}

/// `SSLConfigService::Observer`.
pub trait Observer: Send + Sync {
    /// Called when the SSL context configuration changes.
    fn on_ssl_context_config_changed(&self);
}

/// The observers of an [`SSLConfigService`], which is the state of the C++
/// base class. Notification uses a snapshot of the list, so an observer may
/// add or remove observers while it is notified.
#[derive(Debug, Default)]
pub struct ObserverList {
    observers: Mutex<Vec<Weak<dyn Observer>>>,
}

impl ObserverList {
    /// Creates an empty list. The C++ `ObserverListPolicy::EXISTING_ONLY` has
    /// no effect here, since the snapshot has the same meaning.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Weak<dyn Observer>>> {
        self.observers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// `SSLConfigService::AddObserver`. Adding an observer that is already in
    /// the list does nothing.
    pub fn add_observer(&self, observer: &Arc<dyn Observer>) {
        let mut observers = self.lock();
        observers.retain(|weak| weak.strong_count() > 0);
        if !observers
            .iter()
            .any(|weak| std::ptr::addr_eq(weak.as_ptr(), Arc::as_ptr(observer)))
        {
            observers.push(Arc::downgrade(observer));
        }
    }

    /// `SSLConfigService::RemoveObserver`. Also drops observers that no longer
    /// exist.
    pub fn remove_observer(&self, observer: &Arc<dyn Observer>) {
        let mut observers = self.lock();
        observers.retain(|weak| {
            weak.strong_count() > 0 && !std::ptr::addr_eq(weak.as_ptr(), Arc::as_ptr(observer))
        });
    }

    /// `SSLConfigService::NotifySSLContextConfigChange`.
    pub fn notify_ssl_context_config_change(&self) {
        let live: Vec<Arc<dyn Observer>> = self.lock().iter().filter_map(Weak::upgrade).collect();
        for observer in live {
            observer.on_ssl_context_config_changed();
        }
    }
}

/// `SSLConfigService`: the source of the SSL configuration. Its methods take
/// `&self`, so that an implementation can change its state behind a lock.
pub trait SSLConfigService {
    /// The observers, which is the state that the C++ base class keeps.
    fn observers(&self) -> &ObserverList;

    /// `SSLConfigService::GetSSLContextConfig`.
    fn get_ssl_context_config(&self) -> SSLContextConfig;

    /// `SSLConfigService::GetEchMode`.
    fn get_ech_mode(&self, hostname: &str) -> EchMode;

    /// `SSLConfigService::CanShareConnectionWithClientCerts`.
    fn can_share_connection_with_client_certs(&self, hostname: &str) -> bool;

    /// `SSLConfigService::AddObserver`.
    fn add_observer(&self, observer: &Arc<dyn Observer>) {
        self.observers().add_observer(observer);
    }

    /// `SSLConfigService::RemoveObserver`.
    fn remove_observer(&self, observer: &Arc<dyn Observer>) {
        self.observers().remove_observer(observer);
    }

    /// `SSLConfigService::NotifySSLContextConfigChange`.
    fn notify_ssl_context_config_change(&self) {
        self.observers().notify_ssl_context_config_change();
    }

    /// `SSLConfigService::ProcessConfigUpdate`, for implementations. Observers
    /// are notified when the configuration changed, or when `force_notification`
    /// is set.
    fn process_config_update(
        &self,
        old_config: &SSLContextConfig,
        new_config: &SSLContextConfig,
        force_notification: bool,
    ) {
        if old_config != new_config || force_notification {
            self.notify_ssl_context_config_change();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use chromium_base::time::TimeDelta;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Debug, Default)]
    struct CountingObserver(AtomicUsize);

    impl Observer for CountingObserver {
        fn on_ssl_context_config_changed(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl CountingObserver {
        fn count(&self) -> usize {
            self.0.load(Ordering::SeqCst)
        }
    }

    struct MockSSLConfigService {
        observers: ObserverList,
        config: Mutex<SSLContextConfig>,
    }

    impl MockSSLConfigService {
        fn new(config: SSLContextConfig) -> Self {
            Self {
                observers: ObserverList::new(),
                config: Mutex::new(config),
            }
        }

        fn set_ssl_context_config(&self, config: SSLContextConfig) {
            let old = {
                let mut current = self.config.lock().unwrap_or_else(PoisonError::into_inner);
                std::mem::replace(&mut *current, config.clone())
            };
            self.process_config_update(&old, &config, false);
        }
    }

    impl SSLConfigService for MockSSLConfigService {
        fn observers(&self) -> &ObserverList {
            &self.observers
        }
        fn get_ssl_context_config(&self) -> SSLContextConfig {
            self.config
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
        fn get_ech_mode(&self, _hostname: &str) -> EchMode {
            EchMode::Opportunistic
        }
        fn can_share_connection_with_client_certs(&self, _hostname: &str) -> bool {
            false
        }
    }

    fn observer() -> Arc<dyn Observer> {
        Arc::new(CountingObserver::default())
    }

    #[test]
    fn no_changes_wont_notify_observers() {
        let initial = SSLContextConfig {
            version_min: 0x0303,
            version_max: 0x0304,
            ..SSLContextConfig::default()
        };
        let service = MockSSLConfigService::new(initial.clone());
        let counting = Arc::new(CountingObserver::default());
        let obs: Arc<dyn Observer> = counting.clone();
        service.add_observer(&obs);
        service.set_ssl_context_config(initial);
        assert_eq!(counting.count(), 0);
        service.remove_observer(&obs);
    }

    #[test]
    fn force_notification_notifies_observers() {
        let initial = SSLContextConfig::default();
        let service = MockSSLConfigService::new(initial.clone());
        let counting = Arc::new(CountingObserver::default());
        let obs: Arc<dyn Observer> = counting.clone();
        service.add_observer(&obs);
        service.process_config_update(&initial, &initial, true);
        assert_eq!(counting.count(), 1);
        service.remove_observer(&obs);
        service.process_config_update(&initial, &initial, true);
        assert_eq!(counting.count(), 1);
    }

    #[test]
    fn config_updates_notify_observers() {
        let mut config = SSLContextConfig {
            version_max: 0x0304,
            ..SSLContextConfig::default()
        };
        let service = MockSSLConfigService::new(config.clone());
        let counting = Arc::new(CountingObserver::default());
        let obs: Arc<dyn Observer> = counting.clone();
        service.add_observer(&obs);

        config.version_min = 0x0304;
        service.set_ssl_context_config(config.clone());
        assert_eq!(counting.count(), 1);
        config.version_min = 0x0303;
        service.set_ssl_context_config(config.clone());
        assert_eq!(counting.count(), 2);
        config.version_max = 0x0303;
        service.set_ssl_context_config(config.clone());
        assert_eq!(counting.count(), 3);

        config.disabled_cipher_suites = vec![0x0004, 0xBEEF, 0xDEAD];
        service.set_ssl_context_config(config.clone());
        assert_eq!(counting.count(), 4);
        config.disabled_cipher_suites[1] = 0xCAFE;
        service.set_ssl_context_config(config.clone());
        assert_eq!(counting.count(), 5);
        config.disabled_cipher_suites.pop();
        service.set_ssl_context_config(config.clone());
        assert_eq!(counting.count(), 6);

        config.supported_named_groups = Some(vec![
            SSLNamedGroupInfo {
                group_id: SSL_GROUP_X25519,
                send_key_share: true,
            },
            SSLNamedGroupInfo {
                group_id: SSL_GROUP_SECP256R1,
                send_key_share: false,
            },
        ]);
        service.set_ssl_context_config(config.clone());
        assert_eq!(counting.count(), 7);
        if let Some(groups) = config.supported_named_groups.as_mut() {
            groups.pop();
        }
        service.set_ssl_context_config(config.clone());
        assert_eq!(counting.count(), 8);
        service.remove_observer(&obs);
    }

    #[test]
    fn dropped_observers_are_not_notified() {
        let service = MockSSLConfigService::new(SSLContextConfig::default());
        let counting = Arc::new(CountingObserver::default());
        let obs: Arc<dyn Observer> = counting.clone();
        service.add_observer(&obs);
        drop(obs);
        drop(counting);
        // Notifying with no live observer does nothing and does not panic.
        service.notify_ssl_context_config_change();
    }

    #[test]
    fn observer_list_ignores_duplicates_and_removes_by_identity() {
        let list = ObserverList::new();
        let first = observer();
        let second = observer();
        list.add_observer(&first);
        list.add_observer(&first);
        list.add_observer(&second);
        list.remove_observer(&first);
        let remaining = list.lock().len();
        assert_eq!(remaining, 1);
    }

    fn features_with_p384(enabled: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&features::TLS_KEY_EXCHANGE_ECC_PREFER_P384, enabled);
        features
    }

    #[test]
    fn get_supported_groups() {
        for prefer_p384 in [false, true] {
            let features = features_with_p384(prefer_p384);
            let config = SSLContextConfig::default();
            assert!(config.supported_named_groups.is_none());
            let expected = if prefer_p384 {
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
            assert_eq!(config.get_supported_groups(&features, false), expected);
            let key_shares = if prefer_p384 {
                vec![
                    SSL_GROUP_X25519_MLKEM768,
                    SSL_GROUP_SECP384R1,
                    SSL_GROUP_X25519,
                ]
            } else {
                vec![SSL_GROUP_X25519_MLKEM768, SSL_GROUP_X25519]
            };
            assert_eq!(config.get_supported_groups(&features, true), key_shares);
        }
    }

    #[test]
    fn explicit_supported_groups_override_defaults() {
        let features = features_with_p384(false);
        let mut config = SSLContextConfig {
            supported_named_groups: Some(vec![
                SSLNamedGroupInfo {
                    group_id: SSL_GROUP_X25519_MLKEM768,
                    send_key_share: true,
                },
                SSLNamedGroupInfo {
                    group_id: SSL_GROUP_X25519,
                    send_key_share: true,
                },
                SSLNamedGroupInfo {
                    group_id: SSL_GROUP_SECP256R1,
                    send_key_share: false,
                },
            ]),
            ..SSLContextConfig::default()
        };
        assert_eq!(
            config.get_supported_groups(&features, false),
            vec![
                SSL_GROUP_X25519_MLKEM768,
                SSL_GROUP_X25519,
                SSL_GROUP_SECP256R1
            ]
        );
        assert_eq!(
            config.get_supported_groups(&features, true),
            vec![SSL_GROUP_X25519_MLKEM768, SSL_GROUP_X25519]
        );
        if let Some(groups) = config.supported_named_groups.as_mut() {
            groups.pop();
        }
        assert_eq!(
            config.get_supported_groups(&features, false),
            vec![SSL_GROUP_X25519_MLKEM768, SSL_GROUP_X25519]
        );
    }

    #[test]
    fn request_server_padding() {
        let config = SSLContextConfig::default();
        let mut features = FeatureList::default();
        assert_eq!(config.request_server_padding(&features), None);

        features.set_enabled(&features::ADD_TLS_SERVER_HANDSHAKE_PADDING, true);
        features.set_param(
            &features::ADD_TLS_SERVER_HANDSHAKE_PADDING,
            "AddTLSServerHandshakePaddingBytes",
            "128",
        );
        assert_eq!(config.request_server_padding(&features), Some(128));

        features.set_param(
            &features::ADD_TLS_SERVER_HANDSHAKE_PADDING,
            "AddTLSServerHandshakePaddingBytes",
            "0",
        );
        assert_eq!(config.request_server_padding(&features), Some(0));

        features.set_param(
            &features::ADD_TLS_SERVER_HANDSHAKE_PADDING,
            "AddTLSServerHandshakePaddingBytes",
            "-5",
        );
        assert_eq!(config.request_server_padding(&features), Some(0));

        features.set_param(
            &features::ADD_TLS_SERVER_HANDSHAKE_PADDING,
            "AddTLSServerHandshakePaddingBytes",
            "100000",
        );
        assert_eq!(config.request_server_padding(&features), Some(u16::MAX));
    }

    #[test]
    fn trust_anchor_ids() {
        let now = Time::UNIX_EPOCH + TimeDelta::from_days(10);
        let mut config = SSLContextConfig::default();
        assert!(!config.should_advertise_trust_anchor_ids());
        let list1 = vec![0x00, 0x02, 0x01, 0x11];
        config.trust_anchor_ids = list1.clone();
        assert!(config.should_advertise_trust_anchor_ids());
        assert_eq!(config.select_all_trust_anchor_ids(now), list1.as_slice());

        let list2 = vec![0x00, 0x02, 0x01, 0x21];
        config.time_bound_trust_anchor_ids = Some(TimeBoundTrustAnchorIDs {
            max_usable_time: now + TimeDelta::from_secs(1000),
            trust_anchor_ids: list2.clone(),
        });
        assert!(config.should_advertise_trust_anchor_ids());
        assert_eq!(config.select_all_trust_anchor_ids(now), list2.as_slice());

        if let Some(time_bound) = config.time_bound_trust_anchor_ids.as_mut() {
            time_bound.max_usable_time = now - TimeDelta::from_secs(10);
        }
        assert!(config.should_advertise_trust_anchor_ids());
        assert_eq!(config.select_all_trust_anchor_ids(now), list1.as_slice());
    }
}
