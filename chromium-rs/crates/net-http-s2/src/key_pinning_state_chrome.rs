// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/key_pinning_state_chrome.h` and `.cc`: the static public
//! key pins, from the compiled-in table or from a list that the component
//! updater supplies.
//!
//! C++ has one abstract class and two subclasses. Here they are the two
//! variants of [`ChromePins`] in one struct.
//!
//! Differences from C++:
//! - The C++ process-wide overrides are per thread here. Setting them is
//!   `set_key_pinning_state_chrome_overrides_for_testing`, and they apply to
//!   the states created on that thread afterwards.
//! - `kStaticKeyPinningEnforcement` is read from the `FeatureList` passed to
//!   the constructor, once. C++ reads the global list on every lookup.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::time::Time;
use net_base_s2::hash_value::SHA256HashValue;
use net_base_s3::features::STATIC_KEY_PINNING_ENFORCEMENT;

use crate::key_pinning_state::{canonicalize_host, KeyPinningState, KeyPinningStateBase, PkpState};
use crate::key_pinning_state_chrome_data::CompiledPinsData;
use crate::transport_security_state_pins_source::TransportSecurityStatePinsSource;

/// `KeyPinningStateChrome::PinSet`: a named set of static pins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinSet {
    name: String,
    static_spki_hashes: Vec<SHA256HashValue>,
    bad_static_spki_hashes: Vec<SHA256HashValue>,
}

impl PinSet {
    /// Creates a pin set.
    pub fn new(
        name: String,
        static_spki_hashes: Vec<SHA256HashValue>,
        bad_static_spki_hashes: Vec<SHA256HashValue>,
    ) -> Self {
        Self {
            name,
            static_spki_hashes,
            bad_static_spki_hashes,
        }
    }

    /// The name of the pin set.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The hashes that may be in the chain.
    pub fn static_spki_hashes(&self) -> &[SHA256HashValue] {
        &self.static_spki_hashes
    }

    /// The hashes that must not be in the chain.
    pub fn bad_static_spki_hashes(&self) -> &[SHA256HashValue] {
        &self.bad_static_spki_hashes
    }
}

/// `KeyPinningStateChrome::PinSetInfo`: one host of the updated list, with the
/// name of its pin set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinSetInfo {
    /// The host name.
    pub hostname: String,
    /// The name of the [`PinSet`] of the host.
    pub pinset_name: String,
    /// Whether subdomains are covered too.
    pub include_subdomains: bool,
}

impl PinSetInfo {
    /// Creates the info of one host.
    pub fn new(hostname: String, pinset_name: String, include_subdomains: bool) -> Self {
        Self {
            hostname,
            pinset_name,
            include_subdomains,
        }
    }
}

/// The timeliness rule: the static list is timely for 10 weeks (70 days) after
/// its timestamp.
fn is_timely_at(now: Time, timestamp: Time) -> bool {
    (now - timestamp).in_days() < 70
}

/// Where the static pins come from: the variants of the C++ subclasses.
#[derive(Clone)]
enum ChromePins {
    /// `KeyPinningStateChromeCompiledIn`.
    CompiledIn {
        pins_source: Arc<dyn TransportSecurityStatePinsSource>,
        timestamp: Time,
    },
    /// `KeyPinningStateChromeComponentUpdated`. `host_pins` maps each host to
    /// the index of its pin set in `pinsets`, and to its `include_subdomains`.
    ComponentUpdated {
        update_time: Time,
        pinsets: Vec<PinSet>,
        host_pins: BTreeMap<String, (usize, bool)>,
    },
}

/// `KeyPinningStateChrome`: static key pinning.
pub struct KeyPinningStateChrome {
    base: KeyPinningStateBase,
    /// True if static pins are used.
    enable_static_pins: bool,
    /// True if the static pins count as up to date, always. For tests only.
    pins_list_always_timely_for_testing: bool,
    /// The value of `kStaticKeyPinningEnforcement` when the state was created.
    static_key_pinning_enforcement: bool,
    pins: ChromePins,
}

/// The overrides of the C++ `g_default_state_overrides`.
#[derive(Clone)]
struct DefaultOverrides {
    pins_source: Arc<dyn TransportSecurityStatePinsSource>,
    enabled: bool,
    pins_list_always_timely_for_testing: bool,
}

thread_local! {
    static DEFAULT_STATE_OVERRIDES: RefCell<Option<DefaultOverrides>> = const { RefCell::new(None) };
}

/// `kDefaultEnableStaticPins`: off, since this is not a branded build of Chrome.
const DEFAULT_ENABLE_STATIC_PINS: bool = false;

impl KeyPinningStateChrome {
    /// `CreateForCompiledIn`: a state for the compiled-in static pins.
    pub fn create_for_compiled_in(compiled: &dyn CompiledPinsData, features: &FeatureList) -> Self {
        let overrides = DEFAULT_STATE_OVERRIDES.with(|cell| cell.borrow().clone());
        let (pins_source, enable_static_pins, always_timely) = match overrides {
            Some(overrides) => (
                overrides.pins_source,
                overrides.enabled,
                overrides.pins_list_always_timely_for_testing,
            ),
            None => (compiled.pins_source(), DEFAULT_ENABLE_STATIC_PINS, false),
        };
        Self {
            base: KeyPinningStateBase::default(),
            enable_static_pins,
            pins_list_always_timely_for_testing: always_timely,
            static_key_pinning_enforcement: features.is_enabled(&STATIC_KEY_PINNING_ENFORCEMENT),
            pins: ChromePins::CompiledIn {
                pins_source,
                timestamp: compiled.pins_list_timestamp(),
            },
        }
    }

    /// `CreateForUpdated`: a state for the list of the component updater.
    /// `pinsets` holds every known pin set. `host_pins` gives each host's pin
    /// set, and `update_time` is when the list was last known to be up to date.
    ///
    /// A host whose pin set name is unknown is ignored. If two entries have
    /// the same host, or two pin sets the same name, the first one is used.
    pub fn create_for_updated(
        pinsets: Vec<PinSet>,
        host_pins: &[PinSetInfo],
        update_time: Time,
        features: &FeatureList,
    ) -> Self {
        let mut pinset_names: BTreeMap<&str, usize> = BTreeMap::new();
        for (index, pinset) in pinsets.iter().enumerate() {
            pinset_names.entry(pinset.name()).or_insert(index);
        }

        let mut entries: BTreeMap<String, (usize, bool)> = BTreeMap::new();
        for pin in host_pins {
            let Some(&index) = pinset_names.get(pin.pinset_name.as_str()) else {
                // The component is missing an entry. Ignore this pin.
                continue;
            };
            entries
                .entry(pin.hostname.clone())
                .or_insert((index, pin.include_subdomains));
        }

        let (enable_static_pins, always_timely) = Self::default_flags();
        Self {
            base: KeyPinningStateBase::default(),
            enable_static_pins,
            pins_list_always_timely_for_testing: always_timely,
            static_key_pinning_enforcement: features.is_enabled(&STATIC_KEY_PINNING_ENFORCEMENT),
            pins: ChromePins::ComponentUpdated {
                update_time,
                pinsets,
                host_pins: entries,
            },
        }
    }

    /// `InitDefaultEnableState` and `InitDefaultPinsListAlwaysTimelyState`.
    fn default_flags() -> (bool, bool) {
        DEFAULT_STATE_OVERRIDES.with(|cell| match cell.borrow().as_ref() {
            Some(overrides) => (
                overrides.enabled,
                overrides.pins_list_always_timely_for_testing,
            ),
            None => (DEFAULT_ENABLE_STATIC_PINS, false),
        })
    }

    /// `GetBuiltInPinsListTimestamp`: the timestamp of the compiled-in list.
    pub fn built_in_pins_list_timestamp(compiled: &dyn CompiledPinsData) -> Time {
        compiled.pins_list_timestamp()
    }

    /// `GetPinListTimestamp`: when the list in use was last updated.
    fn pin_list_timestamp(&self) -> Time {
        match &self.pins {
            ChromePins::CompiledIn { timestamp, .. } => *timestamp,
            ChromePins::ComponentUpdated { update_time, .. } => *update_time,
        }
    }

    /// `IsStaticPKPListTimely` at `now`.
    fn is_static_pkp_list_timely_at(&self, now: Time) -> bool {
        if self.pins_list_always_timely_for_testing {
            return true;
        }
        is_timely_at(now, self.pin_list_timestamp())
    }

    /// `GetPKPState` with the time given. The trait method uses `crate::time_now()`.
    pub fn get_pkp_state_at(&self, host: &str, pkp_result: &mut PkpState, now: Time) -> bool {
        if !self.enable_static_pins
            || !self.is_static_pkp_list_timely_at(now)
            || !self.static_key_pinning_enforcement
        {
            return false;
        }

        // The host must be a valid hostname.
        if canonicalize_host(host).is_empty() {
            return false;
        }

        // Remove the trailing dots that are used for DNS suffix searches.
        let Some(last_not_dot) = host.rfind(|c: char| c != '.') else {
            // The host is empty or only dots.
            return false;
        };
        let trimmed = &host[..last_not_dot + 1];
        let normalized_host = trimmed.to_ascii_lowercase();
        self.get_pkp_state_impl(&normalized_host, pkp_result)
    }

    /// `GetPKPStateImpl` of both subclasses: walks the parents of
    /// `normalized_host`, and takes the first pin that applies.
    fn get_pkp_state_impl(&self, normalized_host: &str, pkp_result: &mut PkpState) -> bool {
        let mut search_hostname: &str = normalized_host;
        loop {
            if let Some((include_subdomains, accepted, rejected)) = self.find_pins(search_hostname)
            {
                // Only a match if `include_subdomains` is set, or the full host
                // matches exactly.
                if include_subdomains || search_hostname == normalized_host {
                    pkp_result.include_subdomains = include_subdomains;
                    for hash in accepted {
                        pkp_result.spki_hashes.insert(*hash);
                    }
                    for hash in rejected {
                        pkp_result.bad_spki_hashes.insert(*hash);
                    }
                    return true;
                }
            }

            // No match here. If there is no dot left, there is no parent.
            let Some(dot_pos) = search_hostname.find('.') else {
                return false;
            };
            // Try the parent: a subdomain of a pinned domain may be covered.
            let Some(rest) = search_hostname.get(dot_pos + 1..) else {
                return false;
            };
            search_hostname = rest;
        }
    }

    /// The pins of exactly `hostname`: its `include_subdomains`, and its
    /// accepted and rejected hashes.
    #[allow(clippy::type_complexity)]
    fn find_pins(&self, hostname: &str) -> Option<(bool, &[SHA256HashValue], &[SHA256HashValue])> {
        match &self.pins {
            ChromePins::CompiledIn { pins_source, .. } => {
                let pin = pins_source.find_host_pin(hostname)?;
                Some((
                    pin.include_subdomains,
                    &pin.pinset.accepted_pins,
                    &pin.pinset.rejected_pins,
                ))
            }
            ChromePins::ComponentUpdated {
                pinsets, host_pins, ..
            } => {
                let &(index, include_subdomains) = host_pins.get(hostname)?;
                let pinset = pinsets.get(index)?;
                Some((
                    include_subdomains,
                    pinset.static_spki_hashes(),
                    pinset.bad_static_spki_hashes(),
                ))
            }
        }
    }
}

impl KeyPinningState for KeyPinningStateChrome {
    fn base(&self) -> &KeyPinningStateBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut KeyPinningStateBase {
        &mut self.base
    }

    fn get_pkp_state(&self, host: &str, pkp_result: &mut PkpState) -> bool {
        self.get_pkp_state_at(host, pkp_result, crate::time_now())
    }
}

/// `SetKeyPinningStateChromeOverridesForTesting`: the states created on this
/// thread from now on use `source` (or the compiled-in pins if `None`), and
/// `enabled` and `pins_list_always_timely_for_testing` as their flags.
pub fn set_key_pinning_state_chrome_overrides_for_testing(
    source: Option<Arc<dyn TransportSecurityStatePinsSource>>,
    compiled: &dyn CompiledPinsData,
    enabled: bool,
    pins_list_always_timely_for_testing: bool,
) {
    let overrides = DefaultOverrides {
        pins_source: source.unwrap_or_else(|| compiled.pins_source()),
        enabled,
        pins_list_always_timely_for_testing,
    };
    DEFAULT_STATE_OVERRIDES.with(|cell| *cell.borrow_mut() = Some(overrides));
}

/// `ClearKeyPinningStateChromeOverridesForTesting`.
pub fn clear_key_pinning_state_chrome_overrides_for_testing() {
    DEFAULT_STATE_OVERRIDES.with(|cell| *cell.borrow_mut() = None);
}
