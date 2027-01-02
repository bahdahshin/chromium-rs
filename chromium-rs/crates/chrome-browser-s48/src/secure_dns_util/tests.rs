// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/net/secure_dns_util_unittest.cc`.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::network::public::mojom::host_resolver::{
    DnsConfigOverrides, HostResolver, OptionalSecureDnsMode,
};
use components_prefs_s1::country_codes::CountryId;
use net_dns_s2::dns_over_https_config::DnsOverHttpsConfig;
use net_dns_s2::dns_over_https_server_config::{DnsOverHttpsServerConfig, Endpoints};
use net_dns_s2::doh_provider_entry::DohProviderEntry;
use net_dns_s2::uri_template::UriTemplateExpander;
use services_network_s12::host_resolver_mojom_traits::dns_over_https_config_to_mojom;

use super::{make_probe_runner, providers_for_country, select_enabled_providers};
use crate::dns_probe_runner::{CreateHostResolver, NetworkContextGetter};

/// A stand-in for the URI template library, for these tests only. The
/// templates used here are literal text with no spaces, and the form-style
/// variable `{?dns}`. Any other brace, or a space, makes a template invalid.
struct DnsTemplateExpander;

impl UriTemplateExpander for DnsTemplateExpander {
    fn expand(
        &self,
        template: &str,
        _params: &BTreeMap<String, String>,
    ) -> (bool, String, BTreeSet<String>) {
        let invalid = (false, String::new(), BTreeSet::new());
        if template.contains(' ') {
            return invalid;
        }
        if let Some(base) = template.strip_suffix("{?dns}") {
            if base.contains(['{', '}']) {
                return invalid;
            }
            return (true, base.to_string(), BTreeSet::from(["dns".to_string()]));
        }
        if template.contains(['{', '}']) {
            return invalid;
        }
        (true, template.to_string(), BTreeSet::new())
    }
}

/// A network context that accepts the host resolver request and drops it. The
/// probe is not run in the tests that use it.
struct IgnoringNetworkContext;

impl CreateHostResolver for IgnoringNetworkContext {
    fn create_host_resolver(
        &self,
        _config_overrides: Option<DnsConfigOverrides>,
        _host_resolver: PendingReceiver<dyn HostResolver>,
    ) {
    }
}

#[test]
fn make_probe_runner_test() {
    let queue = TaskQueue::default();
    let doh_config =
        DnsOverHttpsConfig::from_string(&DnsTemplateExpander, "https://valid https://valid/{?dns}")
            .expect("the test config is valid");

    let context = Rc::new(IgnoringNetworkContext);
    let getter: NetworkContextGetter<IgnoringNetworkContext> =
        Rc::new(move || Some(Rc::clone(&context)));
    let prober = make_probe_runner(doh_config.clone(), getter, queue);

    let overrides = prober.get_config_overrides_for_testing();
    assert_eq!(1, overrides.attempts);
    assert_eq!(Some(Vec::new()), overrides.search);
    assert_eq!(OptionalSecureDnsMode::SECURE, overrides.secure_dns_mode);
    assert_eq!(
        Some(dns_over_https_config_to_mojom(&doh_config)),
        overrides.dns_over_https_config
    );
}

/// `DohProviderEntry::ConstructForTesting`: a provider with the given URL and
/// fields. The entries of the test have no insecure or DoT addresses.
fn construct_for_testing(
    provider: &'static str,
    feature: Feature,
    doh_template: &str,
    ui_name: &'static str,
    privacy_policy: &'static str,
    display_globally: bool,
    display_countries: &[&str],
) -> DohProviderEntry {
    let doh_server_config = DnsOverHttpsServerConfig::from_string(
        &DnsTemplateExpander,
        doh_template.to_string(),
        Endpoints::default(),
    )
    .expect("the test template is valid");
    DohProviderEntry {
        provider,
        feature,
        ip_addresses: BTreeSet::new(),
        dns_over_tls_hostnames: BTreeSet::new(),
        doh_server_config,
        ui_name,
        privacy_policy,
        display_globally,
        display_countries: display_countries
            .iter()
            .map(|country| country.to_string())
            .collect(),
    }
}

/// The providers of the tests, in the order of the C++ test.
fn providers_for_testing() -> Vec<DohProviderEntry> {
    const GLOBAL1: Feature = Feature {
        name: "DohProviderFeatureForProvider_Global1",
        enabled_by_default: true,
    };
    const NO_DISPLAY: Feature = Feature {
        name: "DohProviderFeatureForProvider_NoDisplay",
        enabled_by_default: true,
    };
    const EE_FR: Feature = Feature {
        name: "DohProviderFeatureForProvider_EE_FR",
        enabled_by_default: false,
    };
    const FR: Feature = Feature {
        name: "DohProviderFeatureForProvider_FR",
        enabled_by_default: true,
    };
    const GLOBAL2: Feature = Feature {
        name: "DohProviderFeatureForProvider_Global2",
        enabled_by_default: true,
    };
    const GLOBAL3: Feature = Feature {
        name: "DohProviderFeatureForProvider_Global3",
        enabled_by_default: false,
    };
    vec![
        construct_for_testing(
            "Provider_Global1",
            GLOBAL1,
            "https://global1.provider/dns-query{?dns}",
            "Global Provider 1",
            "https://global1.provider/privacy_policy/",
            true,
            &[],
        ),
        construct_for_testing(
            "Provider_NoDisplay",
            NO_DISPLAY,
            "https://nodisplay.provider/dns-query{?dns}",
            "No Display Provider",
            "https://nodisplay.provider/privacy_policy/",
            false,
            &[],
        ),
        construct_for_testing(
            "Provider_EE_FR",
            EE_FR,
            "https://ee.fr.provider/dns-query{?dns}",
            "EE/FR Provider",
            "https://ee.fr.provider/privacy_policy/",
            false,
            &["EE", "FR"],
        ),
        construct_for_testing(
            "provider_FR",
            FR,
            "https://fr.provider/dns-query{?dns}",
            "FR Provider",
            "https://fr.provider/privacy_policy/",
            false,
            &["FR"],
        ),
        construct_for_testing(
            "Provider_Global2",
            GLOBAL2,
            "https://global2.provider/dns-query{?dns}",
            "Global Provider 2",
            "https://global2.provider/privacy_policy/",
            true,
            &[],
        ),
        construct_for_testing(
            "Provider_Global3",
            GLOBAL3,
            "https://global3.provider/dns-query{?dns}",
            "Global Provider 3",
            "https://global3.provider/privacy_policy/",
            true,
            &[],
        ),
    ]
}

/// The names of the providers, in order, for comparing lists.
fn names(providers: &[&DohProviderEntry]) -> Vec<&'static str> {
    providers.iter().map(|entry| entry.provider).collect()
}

#[test]
fn local_providers() {
    let providers = providers_for_testing();
    let refs: Vec<&DohProviderEntry> = providers.iter().collect();

    let fr_providers = providers_for_country(&refs, CountryId::new("FR"));
    assert_eq!(
        vec![
            "Provider_Global1",
            "Provider_EE_FR",
            "provider_FR",
            "Provider_Global2",
            "Provider_Global3",
        ],
        names(&fr_providers)
    );

    let ee_providers = providers_for_country(&refs, CountryId::new("EE"));
    assert_eq!(
        vec![
            "Provider_Global1",
            "Provider_EE_FR",
            "Provider_Global2",
            "Provider_Global3",
        ],
        names(&ee_providers)
    );

    let us_providers = providers_for_country(&refs, CountryId::new("US"));
    assert_eq!(
        vec!["Provider_Global1", "Provider_Global2", "Provider_Global3"],
        names(&us_providers)
    );

    let unknown_providers = providers_for_country(&refs, CountryId::default());
    assert_eq!(
        vec!["Provider_Global1", "Provider_Global2", "Provider_Global3"],
        names(&unknown_providers)
    );
}

#[test]
fn select_enabled_providers_test() {
    let providers = providers_for_testing();
    let refs: Vec<&DohProviderEntry> = providers.iter().collect();
    let features = FeatureList::default();

    assert!(select_enabled_providers(&[], &features).is_empty());

    let one_enabled = [&providers[0]];
    assert_eq!(
        vec!["Provider_Global1"],
        names(&select_enabled_providers(&one_enabled, &features))
    );

    // Global3 and EE/FR are disabled by default.
    let two_disabled = [&providers[5], &providers[2]];
    assert!(select_enabled_providers(&two_disabled, &features).is_empty());

    assert_eq!(
        vec![
            "Provider_Global1",
            "Provider_NoDisplay",
            "provider_FR",
            "Provider_Global2",
        ],
        names(&select_enabled_providers(&refs, &features))
    );
}
