// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/net/secure_dns_util.{h,cc}`.
//!
//! Differences from the C++:
//! - `SelectEnabledProviders` takes the [`FeatureList`] that it checks. The C++
//!   uses the global `base::FeatureList`, which this crate does not have.
//! - `UpdateValidationHistogram` and `UpdateProbeHistogram` take the
//!   [`Histograms`] that receive the samples.
//! - `MakeProbeRunner` takes the `TaskQueue` of the runner, as
//!   [`DnsProbeRunner::new`] does.
//! - The overrides of the runner are built in the mojom form directly, with the
//!   DNS-over-HTTPS config converted with
//!   `services_network_s12::host_resolver_mojom_traits::dns_over_https_config_to_mojom`.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    DnsConfigOverrides, OptionalSecureDnsMode,
};
use components_prefs_s1::country_codes::CountryId;
use net_dns_s2::dns_over_https_config::DnsOverHttpsConfig;
use net_dns_s2::doh_provider_entry::DohProviderEntry;
use services_network_s12::host_resolver_mojom_traits::dns_over_https_config_to_mojom;

use crate::dns_probe_runner::{CreateHostResolver, DnsProbeRunner, NetworkContextGetter};

#[cfg(test)]
mod tests;

/// `EntryIsForCountry`.
fn entry_is_for_country(entry: &DohProviderEntry, country_id: CountryId) -> bool {
    if entry.display_globally {
        return true;
    }
    let matches = entry
        .display_countries
        .iter()
        .any(|country_code| CountryId::new(country_code) == country_id);
    if matches {
        assert!(!entry.ui_name.is_empty(), "a listed provider needs a name");
        assert!(
            !entry.privacy_policy.is_empty(),
            "a listed provider needs a privacy policy"
        );
    }
    matches
}

/// `ProvidersForCountry`: the providers that are shown in `country_id`, in the
/// order of `providers`.
pub fn providers_for_country<'a>(
    providers: &[&'a DohProviderEntry],
    country_id: CountryId,
) -> Vec<&'a DohProviderEntry> {
    providers
        .iter()
        .copied()
        .filter(|entry| entry_is_for_country(entry, country_id))
        .collect()
}

/// `SelectEnabledProviders`: the providers whose feature is enabled in
/// `features`, in the order of `providers`.
pub fn select_enabled_providers<'a>(
    providers: &[&'a DohProviderEntry],
    features: &FeatureList,
) -> Vec<&'a DohProviderEntry> {
    providers
        .iter()
        .copied()
        .filter(|entry| features.is_enabled(&entry.feature))
        .collect()
}

/// `UpdateValidationHistogram`.
pub fn update_validation_histogram(histograms: &Histograms, valid: bool) {
    histograms.record("Net.DNS.UI.ValidationAttemptSuccess", i64::from(valid));
}

/// `UpdateProbeHistogram`.
pub fn update_probe_histogram(histograms: &Histograms, success: bool) {
    histograms.record("Net.DNS.UI.ProbeAttemptSuccess", i64::from(success));
}

/// `MakeProbeRunner`: a runner that probes the DNS-over-HTTPS server
/// `doh_config`, with one attempt, no search list and Secure DNS mode.
pub fn make_probe_runner<N: ?Sized + CreateHostResolver + 'static>(
    doh_config: DnsOverHttpsConfig,
    network_context_getter: NetworkContextGetter<N>,
    queue: TaskQueue,
) -> DnsProbeRunner<N> {
    let overrides = DnsConfigOverrides {
        search: Some(Vec::new()),
        attempts: 1,
        secure_dns_mode: OptionalSecureDnsMode::SECURE,
        dns_over_https_config: Some(dns_over_https_config_to_mojom(&doh_config)),
        ..Default::default()
    };
    DnsProbeRunner::new(overrides, network_context_getter, queue)
}
