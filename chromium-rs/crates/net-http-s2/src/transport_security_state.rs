// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/transport_security_state.h` and `.cc`: HSTS (dynamic and
//! preloaded), and the public key pinning and Certificate Transparency
//! requirements of a host.
//!
//! Differences from C++:
//! - The HSTS preload data is not in the tree, so the default has no preload
//!   list. Set one with [`set_transport_security_state_source_for_testing`]. The
//!   data is per thread, as the C++ global would be used on one thread.
//! - `base::GetBuildTime()` is generated and not in the tree. The state takes
//!   it in [`TransportSecurityState::with_build_time`]. [`TransportSecurityState::new`]
//!   uses the Unix epoch, which makes the static lists untimely.
//! - The key pinning state is passed in. The default is the dummy state, which
//!   has no static pins, because the compiled-in pins are not in the tree.
//! - The `FeatureList` is a snapshot, given with [`TransportSecurityState::set_feature_list`].
//!   C++ reads the global list on each call.
//! - The digest of host names is a [`Digest`]. The C++ `crypto::hash::Sha256`
//!   is not in the tree.
//! - [`TransportSecurityState::add_hpkp`] and the bypass setter exist only in
//!   Cronet builds in C++. Here they work when the key pinning state is one that
//!   no other state shares, and return whether they did.
//! - `Delegate` is owned by the state, as a `Box`. While a delegate method runs,
//!   it is taken out of the state.

use std::cell::RefCell;
use std::collections::{btree_map, BTreeMap, BTreeSet};
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::ct_policy_status::CTRequirementsStatus;
use http_util::security_headers::parse_hsts_header;
use net_base_s1::url_util::is_local_hostname;
use net_base_s2::hash_value::{HashValueVector, SHA256HashValue};
use net_base_s3::features::{
    ENFORCE_STRONG_KEYS_PRELOAD_LIST, HSTS_TOP_LEVEL_NAVIGATIONS_ONLY, IGNORE_HSTS_FOR_LOCALHOST,
};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_ssl_s1::ct_policy_status::CtPolicyCompliance;
use net_ssl_s1::x509_certificate::X509Certificate;
use third_party_api::crypto::Digest;

use crate::decoder::{BitReader, HuffmanDecoder, PreloadDecoder, ReadEntry};
use crate::dns_names_util::network_to_dotted_name;
use crate::key_pinning_state::{
    canonicalize_host, KeyPinningState, KeyPinningStateDummy, PkpState, PkpStatus,
};
use crate::key_pinning_state_chrome::KeyPinningStateChrome;
pub use crate::key_pinning_state_chrome::{PinSet, PinSetInfo};
use crate::key_pinning_state_chrome_data::CompiledPinsData;
use crate::key_pinning_state_dynamic::hash_host;
use crate::require_ct_delegate::{check_ct_requirements, RequireCtDelegate};
use crate::strong_key_requirements::StrongKeyRequirements;
use crate::transport_security_state_source::TransportSecurityStateSource;

/// `TransportSecurityState::HashedHost`: the SHA-256 of a canonicalized host.
pub type HashedHost = [u8; 32];

/// `TransportSecurityState::PKPState`.
pub type PKPState = PkpState;

/// `TransportSecurityState::PKPStatus`.
pub type PKPStatus = PkpStatus;

/// `SSLUpgradeDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SslUpgradeDecision {
    /// The connection is not upgraded.
    NoUpgrade,
    /// The upgrade comes from a dynamic (header) entry.
    DynamicUpgrade,
    /// The upgrade comes from the preload list.
    StaticUpgrade,
}

/// `TransportSecurityState::STSState::UpgradeMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpgradeMode {
    /// `MODE_FORCE_HTTPS`.
    ModeForceHttps = 0,
    /// `MODE_DEFAULT`.
    ModeDefault = 1,
}

/// `TransportSecurityState::STSState`: the HSTS state of a host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StsState {
    /// When the state was last observed.
    pub last_observed: Time,
    /// When the state expires.
    pub expiry: Time,
    /// The upgrade mode.
    pub upgrade_mode: UpgradeMode,
    /// Whether subdomains are covered too.
    pub include_subdomains: bool,
    /// The domain the state applies to, filled in when a state is returned.
    pub domain: String,
}

impl Default for StsState {
    fn default() -> Self {
        Self {
            last_observed: Time::default(),
            expiry: Time::default(),
            upgrade_mode: UpgradeMode::ModeDefault,
            include_subdomains: false,
            domain: String::new(),
        }
    }
}

impl StsState {
    /// True if the connection must be upgraded to SSL.
    pub fn should_upgrade_to_ssl(&self) -> bool {
        self.upgrade_mode == UpgradeMode::ModeForceHttps
    }
}

/// `TransportSecurityState::Delegate`: told when the dynamic state changes.
pub trait Delegate: Send {
    /// The dynamic state is dirty, and should be saved.
    fn state_is_dirty(&mut self, state: &TransportSecurityState);

    /// Saves the state now, then runs `callback`.
    fn write_now(&mut self, state: &TransportSecurityState, callback: Box<dyn FnOnce() + Send>);
}

/// `TransportSecurityState::STSStateIterator`: visits the dynamic states in key
/// order.
pub struct StsStateIterator<'a> {
    rest: btree_map::Iter<'a, HashedHost, StsState>,
    current: Option<(&'a HashedHost, &'a StsState)>,
}

impl<'a> StsStateIterator<'a> {
    /// Starts at the first dynamic state of `state`.
    pub fn new(state: &'a TransportSecurityState) -> Self {
        let mut rest = state.enabled_sts_hosts.iter();
        let current = rest.next();
        Self { rest, current }
    }

    /// True while there is a current state.
    pub fn has_next(&self) -> bool {
        self.current.is_some()
    }

    /// Moves to the next state. Does nothing at the end.
    pub fn advance(&mut self) {
        self.current = self.rest.next();
    }

    /// The hashed host of the current state. `None` at the end, where C++ is
    /// undefined.
    pub fn hostname(&self) -> Option<&'a HashedHost> {
        self.current.map(|(hostname, _)| hostname)
    }

    /// The current state. `None` at the end, where C++ is undefined.
    pub fn domain_state(&self) -> Option<&'a StsState> {
        self.current.map(|(_, state)| state)
    }
}

// The `TransportSecurityStateSource` of the C++ global, per thread. `None` means
// no preload list.
thread_local! {
    static HSTS_SOURCE: RefCell<Option<TransportSecurityStateSource>> = const { RefCell::new(None) };
}

/// `SetTransportSecurityStateSourceForTesting`. `None` restores the default,
/// which has no preload list here.
pub fn set_transport_security_state_source_for_testing(
    source: Option<TransportSecurityStateSource>,
) {
    HSTS_SOURCE.with(|cell| *cell.borrow_mut() = source);
}

/// The result of a preload lookup: `PreloadResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PreloadResult {
    /// The offset of the matched domain in the searched host.
    hostname_offset: usize,
    sts_include_subdomains: bool,
    force_https: bool,
}

/// `HSTSPreloadDecoder`: reads the entries of the HSTS preload trie.
#[derive(Debug, Default)]
struct HstsPreloadDecoder {
    pub result: PreloadResult,
}

impl ReadEntry for HstsPreloadDecoder {
    fn read_entry(
        &mut self,
        reader: &mut BitReader<'_>,
        _huffman_decoder: &HuffmanDecoder<'_>,
        search: &[u8],
        current_search_offset: usize,
        out_found: &mut bool,
    ) -> bool {
        let mut is_simple_entry = false;
        if !reader.next_bit(&mut is_simple_entry) {
            return false;
        }

        let mut tmp = PreloadResult::default();
        if is_simple_entry {
            tmp.force_https = true;
            tmp.sts_include_subdomains = true;
        } else if !reader.next_bit(&mut tmp.sts_include_subdomains)
            || !reader.next_bit(&mut tmp.force_https)
        {
            return false;
        }

        tmp.hostname_offset = current_search_offset;
        if current_search_offset == 0 || search.get(current_search_offset - 1) == Some(&b'.') {
            *out_found = tmp.sts_include_subdomains;
            self.result = tmp;
            if current_search_offset > 0 {
                self.result.force_https &= tmp.sts_include_subdomains;
            } else {
                *out_found = true;
                return true;
            }
        }
        true
    }
}

/// `DecodeHSTSPreload`: looks up `search_hostname` in the preload list.
fn decode_hsts_preload(search_hostname: &str, out: &mut PreloadResult) -> bool {
    let Some(source) = HSTS_SOURCE.with(|cell| *cell.borrow()) else {
        return false;
    };

    if canonicalize_host(search_hostname).is_empty() {
        return false;
    }
    // Remove the trailing dots, which are used for DNS suffix searches.
    let Some(last_not_dot) = search_hostname.rfind(|c: char| c != '.') else {
        return false;
    };
    let hostname = search_hostname[..last_not_dot + 1].to_ascii_lowercase();
    if hostname.is_empty() {
        return false;
    }

    let Some(mut decoder) = PreloadDecoder::new(
        source.huffman_tree,
        source.preloaded_data,
        source.preloaded_bits,
        source.root_position,
    ) else {
        return false;
    };
    let mut entry = HstsPreloadDecoder::default();
    let mut found = false;
    if !decoder.decode(&mut entry, hostname.as_bytes(), &mut found) {
        // The C++ DCHECKs this internal error.
        return false;
    }
    if found {
        *out = entry.result;
    }
    found
}

/// `TransportSecurityState`: the HSTS, key pinning and CT state of the hosts.
pub struct TransportSecurityState {
    enabled_sts_hosts: BTreeMap<HashedHost, StsState>,
    delegate: Option<Box<dyn Delegate>>,
    require_ct_delegate: Option<Arc<dyn RequireCtDelegate>>,
    hsts_host_bypass_list: BTreeSet<String>,
    ct_emergency_disable: bool,
    key_pinning_state: Arc<dyn KeyPinningState>,
    build_time: Time,
    features: FeatureList,
    digest: Arc<dyn Digest + Send + Sync>,
}

impl TransportSecurityState {
    /// `TransportSecurityState()`. See the module notes for the defaults.
    pub fn new(digest: Arc<dyn Digest + Send + Sync>) -> Self {
        Self::with_hsts_host_bypass_list(digest, Vec::new())
    }

    /// `TransportSecurityState(hsts_host_bypass_list)`. The hosts of the list
    /// are never upgraded by the preload list. None of them may contain a dot.
    pub fn with_hsts_host_bypass_list(
        digest: Arc<dyn Digest + Send + Sync>,
        hsts_host_bypass_list: Vec<String>,
    ) -> Self {
        let mut bypass = BTreeSet::new();
        for host in hsts_host_bypass_list {
            // The C++ DCHECKs that `host` has no dot.
            bypass.insert(host);
        }
        Self {
            enabled_sts_hosts: BTreeMap::new(),
            delegate: None,
            require_ct_delegate: None,
            hsts_host_bypass_list: bypass,
            ct_emergency_disable: false,
            key_pinning_state: Arc::new(KeyPinningStateDummy::default()),
            build_time: Time::UNIX_EPOCH,
            features: FeatureList::default(),
            digest,
        }
    }

    /// Sets the build time, which `base::GetBuildTime()` gives in C++.
    pub fn with_build_time(mut self, build_time: Time) -> Self {
        self.build_time = build_time;
        self
    }

    /// Sets the key pinning state. See [`KeyPinningStateChrome::create_for_compiled_in`].
    pub fn with_key_pinning_state(mut self, key_pinning_state: Arc<dyn KeyPinningState>) -> Self {
        self.key_pinning_state = key_pinning_state;
        self
    }

    /// Sets the feature list that the state reads.
    pub fn set_feature_list(&mut self, features: FeatureList) {
        self.features = features;
    }

    /// `AssertCalledOnValidThread`. The C++ thread checker has no counterpart:
    /// the state is not `Sync`, so it cannot be used from several threads.
    pub fn assert_called_on_valid_thread(&self) {}

    /// `IsBuildTimely`: the build is less than 70 days (10 weeks) old at `now`.
    fn is_build_timely(&self) -> bool {
        (crate::time_now() - self.build_time).in_days() < 70
    }

    /// `NetLogUpgradeToSSLParam`.
    fn net_log_upgrade_to_ssl_param(&mut self, host: &str) -> Dict {
        let mut sts_state = StsState::default();
        let get_sts_state_result = self.get_sts_state(host, &mut sts_state);
        let mut dict = Dict::new();
        dict.insert("host".to_string(), Value::String(host.to_string()));
        dict.insert(
            "get_sts_state_result".to_string(),
            Value::Bool(get_sts_state_result),
        );
        dict.insert(
            "should_upgrade_to_ssl".to_string(),
            Value::Bool(sts_state.should_upgrade_to_ssl()),
        );
        dict.insert(
            "host_found_in_hsts_bypass_list".to_string(),
            Value::Bool(self.hsts_host_bypass_list.contains(host)),
        );
        dict
    }

    /// `GetSSLUpgradeDecision`: whether `host` must be upgraded to SSL.
    pub fn get_ssl_upgrade_decision(
        &mut self,
        host: &str,
        is_top_level_nav: bool,
        net_log: &NetLogWithSource<'_>,
    ) -> SslUpgradeDecision {
        net_log.add_event_with_params(
            NetLogEventType::TransportSecurityStateShouldUpgradeToSsl,
            || self.net_log_upgrade_to_ssl_param(host),
        );

        if !is_top_level_nav && self.features.is_enabled(&HSTS_TOP_LEVEL_NAVIGATIONS_ONLY) {
            return SslUpgradeDecision::NoUpgrade;
        }

        let mut sts_state = StsState::default();
        if self.get_dynamic_sts_state(host, &mut sts_state) {
            if sts_state.should_upgrade_to_ssl()
                && !(is_local_hostname(host)
                    && self.features.is_enabled(&IGNORE_HSTS_FOR_LOCALHOST))
            {
                let mut static_sts_state = StsState::default();
                if self.get_static_sts_state(host, &mut static_sts_state)
                    && static_sts_state.should_upgrade_to_ssl()
                {
                    return SslUpgradeDecision::StaticUpgrade;
                }
                return SslUpgradeDecision::DynamicUpgrade;
            }
            return SslUpgradeDecision::NoUpgrade;
        }

        if self.get_static_sts_state(host, &mut sts_state) && sts_state.should_upgrade_to_ssl() {
            return SslUpgradeDecision::StaticUpgrade;
        }
        SslUpgradeDecision::NoUpgrade
    }

    /// `ShouldSSLErrorsBeFatal`. `strong_keys` is the strong key requirement,
    /// if the caller has it. It is used only when the
    /// `kEnforceStrongKeysPreloadList` feature is on.
    pub fn should_ssl_errors_be_fatal(
        &mut self,
        host: &str,
        strong_keys: Option<&StrongKeyRequirements<'_>>,
    ) -> bool {
        let mut unused_sts = StsState::default();
        if self.get_sts_state(host, &mut unused_sts)
            || self.key_pinning_state.has_public_key_pins(host)
        {
            return true;
        }

        // The C++ code has this only when the Chrome root store or Fuchsia is
        // used. Here it is on, since the feature is off by default.
        if self.features.is_enabled(&ENFORCE_STRONG_KEYS_PRELOAD_LIST)
            && strong_keys.is_some_and(|keys| keys.requires_strong_key(host, crate::time_now()))
        {
            return true;
        }
        false
    }

    /// `ShouldUpgradeToSSL`: `GetSSLUpgradeDecision` is not `NoUpgrade`.
    pub fn should_upgrade_to_ssl(
        &mut self,
        host: &str,
        is_top_level_nav: bool,
        net_log: &NetLogWithSource<'_>,
    ) -> bool {
        self.get_ssl_upgrade_decision(host, is_top_level_nav, net_log)
            != SslUpgradeDecision::NoUpgrade
    }

    /// `CheckPublicKeyPins`.
    pub fn check_public_key_pins(
        &self,
        host: &str,
        is_issued_by_known_root: bool,
        public_key_hashes: &[SHA256HashValue],
    ) -> PKPStatus {
        self.key_pinning_state.check_public_key_pins(
            host,
            is_issued_by_known_root,
            public_key_hashes,
        )
    }

    /// `HasPublicKeyPins`.
    pub fn has_public_key_pins(&self, host: &str) -> bool {
        self.key_pinning_state.has_public_key_pins(host)
    }

    /// `CheckCTRequirements`.
    pub fn check_ct_requirements(
        &self,
        host: &str,
        is_issued_by_known_root: bool,
        public_key_hashes: &[SHA256HashValue],
        validated_certificate_chain: Option<&dyn X509Certificate>,
        policy_compliance: CtPolicyCompliance,
    ) -> CTRequirementsStatus {
        if self.ct_emergency_disable {
            return CTRequirementsStatus::kNotRequired;
        }
        let Some(delegate) = self.require_ct_delegate.as_deref() else {
            return CTRequirementsStatus::kNotRequired;
        };
        check_ct_requirements(
            Some(delegate),
            host,
            is_issued_by_known_root,
            public_key_hashes,
            validated_certificate_chain,
            policy_compliance,
        )
    }

    /// `SetDelegate`.
    pub fn set_delegate(&mut self, delegate: Option<Box<dyn Delegate>>) {
        self.delegate = delegate;
    }

    /// `SetRequireCTDelegate`.
    pub fn set_require_ct_delegate(&mut self, delegate: Option<Arc<dyn RequireCtDelegate>>) {
        self.require_ct_delegate = delegate;
    }

    /// `SetCTEmergencyDisabled`.
    pub fn set_ct_emergency_disabled(&mut self, emergency_disable: bool) {
        self.ct_emergency_disable = emergency_disable;
    }

    /// `is_ct_emergency_disabled_for_testing`.
    pub fn is_ct_emergency_disabled_for_testing(&self) -> bool {
        self.ct_emergency_disable
    }

    /// `UpdatePinList`: replaces the static pins with the list of the component
    /// updater.
    pub fn update_pin_list(
        &mut self,
        pinsets: &[PinSet],
        host_pins: &[PinSetInfo],
        update_time: Time,
    ) {
        self.key_pinning_state = Arc::new(KeyPinningStateChrome::create_for_updated(
            pinsets.to_vec(),
            host_pins,
            update_time,
            &self.features,
        ));
    }

    /// `ReinitializePinningForTesting`, with the state to use instead of the
    /// compiled-in one.
    pub fn reinitialize_pinning_for_testing(
        &mut self,
        key_pinning_state: Arc<dyn KeyPinningState>,
    ) {
        self.key_pinning_state = key_pinning_state;
    }

    /// `AddHSTSInternal`.
    fn add_hsts_internal(
        &mut self,
        host: &str,
        upgrade_mode: UpgradeMode,
        expiry: Time,
        include_subdomains: bool,
    ) {
        let canonicalized_host = canonicalize_host(host);
        if canonicalized_host.is_empty() {
            return;
        }

        let sts_state = StsState {
            last_observed: crate::time_now(),
            include_subdomains,
            expiry,
            upgrade_mode,
            domain: String::new(),
        };
        let hashed_host = hash_host(self.digest.as_ref(), &canonicalized_host);
        if sts_state.should_upgrade_to_ssl() {
            self.enabled_sts_hosts.insert(hashed_host, sts_state);
        } else {
            self.enabled_sts_hosts.remove(&hashed_host);
        }
        self.dirty_notify();
    }

    /// `AddHPKP`: adds pins as if they came from an HPKP header. Returns false,
    /// and does nothing, unless the key pinning state is a
    /// [`KeyPinningStateDynamic`](crate::key_pinning_state_dynamic::KeyPinningStateDynamic)
    /// that is not shared. For Cronet only.
    pub fn add_hpkp(
        &mut self,
        host: &str,
        expiry: Time,
        include_subdomains: bool,
        hashes: &HashValueVector,
    ) -> bool {
        let Some(state) =
            Arc::get_mut(&mut self.key_pinning_state).and_then(|state| state.as_dynamic_mut())
        else {
            return false;
        };
        state.add_hpkp(host, expiry, include_subdomains, hashes);
        true
    }

    /// `SetEnablePublicKeyPinningBypassForLocalTrustAnchors`. Returns false, and
    /// does nothing, if the key pinning state is shared. For Cronet only.
    pub fn set_enable_public_key_pinning_bypass_for_local_trust_anchors(
        &mut self,
        value: bool,
    ) -> bool {
        let Some(state) = Arc::get_mut(&mut self.key_pinning_state) else {
            return false;
        };
        state.set_enable_public_key_pinning_bypass_for_local_trust_anchors(value);
        true
    }

    /// `DeleteDynamicDataForHost`.
    pub fn delete_dynamic_data_for_host(&mut self, host: &str) -> bool {
        let canonicalized_host = canonicalize_host(host);
        if canonicalized_host.is_empty() {
            return false;
        }
        let hashed_host = hash_host(self.digest.as_ref(), &canonicalized_host);
        let deleted = self.enabled_sts_hosts.remove(&hashed_host).is_some();
        if deleted {
            self.dirty_notify();
        }
        deleted
    }

    /// `ClearDynamicData`.
    pub fn clear_dynamic_data(&mut self) {
        self.enabled_sts_hosts.clear();
    }

    /// `DeleteAllDynamicDataBetween`: removes the states observed in
    /// `[start_time, end_time)`, then runs `callback`. The delegate writes the
    /// state first, if anything was removed and there is a delegate.
    pub fn delete_all_dynamic_data_between(
        &mut self,
        start_time: Time,
        end_time: Time,
        callback: Box<dyn FnOnce() + Send>,
    ) {
        let mut dirtied = false;
        self.enabled_sts_hosts.retain(|_, sts_state| {
            if sts_state.last_observed >= start_time && sts_state.last_observed < end_time {
                dirtied = true;
                false
            } else {
                true
            }
        });

        if dirtied {
            if let Some(mut delegate) = self.delegate.take() {
                delegate.write_now(self, callback);
                self.delegate = Some(delegate);
                return;
            }
        }
        callback();
    }

    /// `DirtyNotify`.
    fn dirty_notify(&mut self) {
        if let Some(mut delegate) = self.delegate.take() {
            delegate.state_is_dirty(self);
            self.delegate = Some(delegate);
        }
    }

    /// `AddHSTSHeader`: parses a `Strict-Transport-Security` header value for
    /// `host`. Returns false if the value does not parse.
    pub fn add_hsts_header(&mut self, host: &str, value: &[u8]) -> bool {
        let now = crate::time_now();
        let Some(header) = parse_hsts_header(value) else {
            return false;
        };
        let max_age =
            TimeDelta::from_micros(i64::try_from(header.max_age.as_micros()).unwrap_or(i64::MAX));
        let upgrade_mode = if header.max_age.as_secs() == 0 {
            UpgradeMode::ModeDefault
        } else {
            UpgradeMode::ModeForceHttps
        };
        self.add_hsts_internal(host, upgrade_mode, now + max_age, header.include_subdomains);
        true
    }

    /// `AddHSTS`: adds a state that forces HTTPS.
    pub fn add_hsts(&mut self, host: &str, expiry: Time, include_subdomains: bool) {
        self.add_hsts_internal(
            host,
            UpgradeMode::ModeForceHttps,
            expiry,
            include_subdomains,
        );
    }

    /// `AddOrUpdateEnabledSTSHosts`: sets the state of a hashed host. The state
    /// must force HTTPS.
    pub fn add_or_update_enabled_sts_hosts(&mut self, hashed_host: &HashedHost, state: StsState) {
        // The C++ DCHECKs that `state` should upgrade to SSL.
        self.enabled_sts_hosts.insert(*hashed_host, state);
    }

    /// `num_sts_entries`.
    pub fn num_sts_entries(&self) -> usize {
        self.enabled_sts_hosts.len()
    }

    /// `GetStaticSTSState`: the preloaded state of `host`, if the list is timely
    /// and the host is in it.
    pub fn get_static_sts_state(&self, host: &str, sts_result: &mut StsState) -> bool {
        if !self.is_build_timely() {
            return false;
        }
        let mut result = PreloadResult::default();
        if decode_hsts_preload(host, &mut result)
            && !self.hsts_host_bypass_list.contains(host)
            && result.force_https
        {
            let Some(domain) = host.get(result.hostname_offset..) else {
                return false;
            };
            sts_result.domain = domain.to_string();
            sts_result.include_subdomains = result.sts_include_subdomains;
            sts_result.last_observed = self.build_time;
            sts_result.upgrade_mode = UpgradeMode::ModeForceHttps;
            return true;
        }
        false
    }

    /// `GetSTSState`: the dynamic state of `host`, then the static one.
    pub fn get_sts_state(&mut self, host: &str, result: &mut StsState) -> bool {
        self.get_dynamic_sts_state(host, result) || self.get_static_sts_state(host, result)
    }

    /// `GetPKPState`.
    pub fn get_pkp_state(&self, host: &str, pkp_result: &mut PKPState) -> bool {
        self.key_pinning_state.get_pkp_state(host, pkp_result)
    }

    /// `GetDynamicSTSState`: the dynamic state of `host` or of a parent domain
    /// that includes subdomains. Expired states found on the way are removed.
    pub fn get_dynamic_sts_state(&mut self, host: &str, result: &mut StsState) -> bool {
        let canonicalized_host = canonicalize_host(host);
        if canonicalized_host.is_empty() {
            return false;
        }

        let current_time = crate::time_now();
        let mut i: usize = 0;
        while let Some(&label_len) = canonicalized_host.get(i) {
            if label_len == 0 {
                break;
            }
            let Some(host_sub_chunk) = canonicalized_host.get(i..) else {
                break;
            };
            let hashed_host = hash_host(self.digest.as_ref(), host_sub_chunk);
            if let Some(state) = self.enabled_sts_hosts.get(&hashed_host) {
                if current_time > state.expiry {
                    self.enabled_sts_hosts.remove(&hashed_host);
                    self.dirty_notify();
                } else if i == 0 || state.include_subdomains {
                    let Some(dotted_name) = network_to_dotted_name(host_sub_chunk, false) else {
                        return false;
                    };
                    let Ok(domain) = String::from_utf8(dotted_name) else {
                        return false;
                    };
                    *result = state.clone();
                    result.domain = domain;
                    return true;
                }
            }
            i += usize::from(label_len) + 1;
        }
        false
    }
}

/// `GetBuiltInPinsListTimestamp`.
pub fn get_built_in_pins_list_timestamp(compiled: &dyn CompiledPinsData) -> Time {
    KeyPinningStateChrome::built_in_pins_list_timestamp(compiled)
}
