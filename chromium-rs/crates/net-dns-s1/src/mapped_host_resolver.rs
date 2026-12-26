// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/mapped_host_resolver.h and mapped_host_resolver.cc.
//!
//! `HostMappingRules` (net/dns/host_mapping_rules.h) is not in this crate. The
//! rules are taken through the `HostMappingRules` trait below.

use net_base_s2::host_port_pair::HostPortPair;
use net_base_s2::net_error_list::ERR_NAME_NOT_RESOLVED;
use net_base_s3::network_handle::NetworkHandle;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::dns_query_type::DnsQueryType;
use crate::host_resolver::{
    create_failing_mdns_listener, create_failing_request, create_failing_service_endpoint_request,
    Host, HostCache, HostResolver, HostResolverManager, MdnsListener, ProbeRequest,
    ResolveHostParameters, ResolveHostRequest, ServiceEndpointRequest, UrlRequestContext,
};

/// The result of `HostMappingRules::RewriteSchemeHostPort`, as in
/// `HostMappingRules::RewriteResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewriteResult {
    /// The host was rewritten.
    Rewritten,
    /// The mapping is invalid. It is treated as a mapping to ^NOTFOUND.
    InvalidRewrite,
    /// No rule matched. The host is unchanged.
    NoMatchingRule,
}

/// The rules of `net::HostMappingRules`, as used by MappedHostResolver. The
/// rules are in the format of "MAP <pattern> <replacement>" and
/// "EXCLUDE <pattern>", separated by commas.
pub trait HostMappingRules {
    /// `AddRuleFromString()`: true iff the rule was parsed and added.
    fn add_rule_from_string(&mut self, rule_string: &str) -> bool;
    /// `SetRulesFromString()`: replaces the rules with a comma separated list.
    fn set_rules_from_string(&mut self, rules_string: &str);
    /// `RewriteSchemeHostPort()`: rewrites `host` in place when a rule
    /// matches.
    fn rewrite_scheme_host_port(&self, host: &mut SchemeHostPort) -> RewriteResult;
    /// `RewriteHost()`: rewrites `host` in place when a rule matches.
    fn rewrite_host(&self, host: &mut HostPortPair);
}

/// `MappedHostResolver`: wraps a HostResolver and rewrites each request before
/// passing it to the wrapped resolver. Unlike MockHostResolver, the rewriting
/// happens before the cache, so the cache stays effective.
pub struct MappedHostResolver {
    impl_: Box<dyn HostResolver>,
    rules: Box<dyn HostMappingRules>,
}

impl MappedHostResolver {
    /// Creates a MappedHostResolver that forwards its requests to `impl_`.
    /// `rules` starts empty; the C++ class default-constructs HostMappingRules.
    pub fn new(impl_: Box<dyn HostResolver>, rules: Box<dyn HostMappingRules>) -> Self {
        Self { impl_, rules }
    }

    /// `AddRuleFromString()`.
    pub fn add_rule_from_string(&mut self, rule_string: &str) -> bool {
        self.rules.add_rule_from_string(rule_string)
    }

    /// `SetRulesFromString()`.
    pub fn set_rules_from_string(&mut self, rules_string: &str) {
        self.rules.set_rules_from_string(rules_string);
    }
}

impl HostResolver for MappedHostResolver {
    fn on_shutdown(&mut self) {
        self.impl_.on_shutdown();
    }

    fn create_request(
        &self,
        mut host: SchemeHostPort,
        network_anonymization_key: NetworkAnonymizationKey,
        target_network: NetworkHandle,
        net_log: NetLogWithSource<'_>,
        optional_parameters: Option<ResolveHostParameters>,
    ) -> Box<dyn ResolveHostRequest> {
        match self.rules.rewrite_scheme_host_port(&mut host) {
            RewriteResult::Rewritten => self.impl_.create_request(
                host,
                network_anonymization_key,
                target_network,
                net_log,
                optional_parameters,
            ),
            // Any invalid mapping is treated as ^NOTFOUND.
            RewriteResult::InvalidRewrite => create_failing_request(ERR_NAME_NOT_RESOLVED),
            RewriteResult::NoMatchingRule => self.impl_.create_request(
                host,
                network_anonymization_key,
                target_network,
                net_log,
                optional_parameters,
            ),
        }
    }

    fn create_request_for_host_port(
        &self,
        host: &HostPortPair,
        network_anonymization_key: &NetworkAnonymizationKey,
        target_network: NetworkHandle,
        net_log: &NetLogWithSource<'_>,
        optional_parameters: &Option<ResolveHostParameters>,
    ) -> Box<dyn ResolveHostRequest> {
        let mut rewritten = host.clone();
        self.rules.rewrite_host(&mut rewritten);
        if rewritten.host() == "^NOTFOUND" {
            return create_failing_request(ERR_NAME_NOT_RESOLVED);
        }
        self.impl_.create_request_for_host_port(
            &rewritten,
            network_anonymization_key,
            target_network,
            net_log,
            optional_parameters,
        )
    }

    fn create_service_endpoint_request(
        &self,
        host: Host,
        network_anonymization_key: NetworkAnonymizationKey,
        target_network: NetworkHandle,
        net_log: NetLogWithSource<'_>,
        parameters: ResolveHostParameters,
    ) -> Box<dyn ServiceEndpointRequest> {
        match host {
            Host::SchemeHostPort(mut rewritten) => {
                match self.rules.rewrite_scheme_host_port(&mut rewritten) {
                    RewriteResult::Rewritten => self.impl_.create_service_endpoint_request(
                        Host::SchemeHostPort(rewritten),
                        network_anonymization_key,
                        target_network,
                        net_log,
                        parameters,
                    ),
                    // Any invalid mapping is treated as ^NOTFOUND.
                    RewriteResult::InvalidRewrite => {
                        create_failing_service_endpoint_request(ERR_NAME_NOT_RESOLVED)
                    }
                    RewriteResult::NoMatchingRule => self.impl_.create_service_endpoint_request(
                        Host::SchemeHostPort(rewritten),
                        network_anonymization_key,
                        target_network,
                        net_log,
                        parameters,
                    ),
                }
            }
            Host::HostPortPair(mut rewritten) => {
                self.rules.rewrite_host(&mut rewritten);
                if rewritten.host() == "^NOTFOUND" {
                    return create_failing_service_endpoint_request(ERR_NAME_NOT_RESOLVED);
                }
                self.impl_.create_service_endpoint_request(
                    Host::HostPortPair(rewritten),
                    network_anonymization_key,
                    target_network,
                    net_log,
                    parameters,
                )
            }
        }
    }

    fn create_doh_probe_request(&self) -> Box<dyn ProbeRequest> {
        self.impl_.create_doh_probe_request()
    }

    fn create_mdns_listener(
        &self,
        host: &HostPortPair,
        query_type: DnsQueryType,
    ) -> Box<dyn MdnsListener> {
        let mut rewritten = host.clone();
        self.rules.rewrite_host(&mut rewritten);
        if rewritten.host() == "^NOTFOUND" {
            return create_failing_mdns_listener(ERR_NAME_NOT_RESOLVED);
        }
        self.impl_.create_mdns_listener(&rewritten, query_type)
    }

    fn get_host_cache(&mut self) -> Option<&mut dyn HostCache> {
        self.impl_.get_host_cache()
    }

    fn get_dns_config_as_value(&self) -> chromium_base::value::Dict {
        self.impl_.get_dns_config_as_value()
    }

    fn set_request_context(&mut self, request_context: Option<&dyn UrlRequestContext>) {
        self.impl_.set_request_context(request_context);
    }

    fn is_happy_eyeballs_v3_enabled(&self) -> bool {
        self.impl_.is_happy_eyeballs_v3_enabled()
    }

    fn get_manager_for_testing(&mut self) -> Option<&mut dyn HostResolverManager> {
        self.impl_.get_manager_for_testing()
    }

    fn get_context_for_testing(&self) -> Option<&dyn UrlRequestContext> {
        self.impl_.get_context_for_testing()
    }

    fn get_target_network_for_testing(&self) -> NetworkHandle {
        self.impl_.get_target_network_for_testing()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::value::Dict;
    use net_base_s2::net_error_list::ERR_INTERNET_DISCONNECTED;
    use net_base_s3::network_handle::INVALID_NETWORK_HANDLE;
    use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
    use net_extras_s1::net_log_with_source::NetLogWithSource;
    use third_party_api::icu::Idna;

    use crate::host_resolver::{
        create_failing_service_endpoint_request, EntryStaleness, ResolveHostParameters,
        ServiceEndpointRequest,
    };

    /// The IDNA of an ASCII host is the host itself.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    /// Maps host.test to mapped.test, and bad.test to ^NOTFOUND.
    struct TestRules;

    impl HostMappingRules for TestRules {
        fn add_rule_from_string(&mut self, _rule_string: &str) -> bool {
            false
        }
        fn set_rules_from_string(&mut self, _rules_string: &str) {}
        fn rewrite_scheme_host_port(&self, host: &mut SchemeHostPort) -> RewriteResult {
            match host.host() {
                b"host.test" => {
                    *host =
                        SchemeHostPort::new(&AsciiIdna, host.scheme(), b"mapped.test", host.port());
                    RewriteResult::Rewritten
                }
                b"bad.test" => RewriteResult::InvalidRewrite,
                _ => RewriteResult::NoMatchingRule,
            }
        }
        fn rewrite_host(&self, host: &mut HostPortPair) {
            if host.host() == "host.test" {
                host.set_host("mapped.test");
            } else if host.host() == "bad.test" {
                host.set_host("^NOTFOUND");
            }
        }
    }

    /// Records the host names it is asked to resolve, and fails every request
    /// with ERR_INTERNET_DISCONNECTED.
    struct RecordingResolver {
        seen: Rc<RefCell<Vec<String>>>,
    }

    impl HostResolver for RecordingResolver {
        fn on_shutdown(&mut self) {}

        fn create_request(
            &self,
            host: SchemeHostPort,
            _network_anonymization_key: NetworkAnonymizationKey,
            _target_network: NetworkHandle,
            _net_log: NetLogWithSource<'_>,
            _optional_parameters: Option<ResolveHostParameters>,
        ) -> Box<dyn ResolveHostRequest> {
            self.seen
                .borrow_mut()
                .push(String::from_utf8_lossy(host.host()).into_owned());
            create_failing_request(ERR_INTERNET_DISCONNECTED)
        }

        fn create_request_for_host_port(
            &self,
            host: &HostPortPair,
            _network_anonymization_key: &NetworkAnonymizationKey,
            _target_network: NetworkHandle,
            _net_log: &NetLogWithSource<'_>,
            _optional_parameters: &Option<ResolveHostParameters>,
        ) -> Box<dyn ResolveHostRequest> {
            self.seen.borrow_mut().push(host.host().to_string());
            create_failing_request(ERR_INTERNET_DISCONNECTED)
        }

        fn create_service_endpoint_request(
            &self,
            _host: Host,
            _network_anonymization_key: NetworkAnonymizationKey,
            _target_network: NetworkHandle,
            _net_log: NetLogWithSource<'_>,
            _parameters: ResolveHostParameters,
        ) -> Box<dyn ServiceEndpointRequest> {
            create_failing_service_endpoint_request(ERR_INTERNET_DISCONNECTED)
        }

        fn is_happy_eyeballs_v3_enabled(&self) -> bool {
            false
        }
    }

    fn mapped(seen: &Rc<RefCell<Vec<String>>>) -> MappedHostResolver {
        MappedHostResolver::new(
            Box::new(RecordingResolver {
                seen: Rc::clone(seen),
            }),
            Box::new(TestRules),
        )
    }

    fn start(request: &mut Box<dyn ResolveHostRequest>) -> i32 {
        request.start(Box::new(|_| {}))
    }

    #[test]
    fn scheme_host_is_rewritten() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let resolver = mapped(&seen);
        let host = SchemeHostPort::new(&AsciiIdna, b"https", b"host.test", 443);
        let mut request = resolver.create_request(
            host,
            NetworkAnonymizationKey::new(),
            INVALID_NETWORK_HANDLE,
            NetLogWithSource::default(),
            None,
        );
        assert_eq!(start(&mut request), ERR_INTERNET_DISCONNECTED);
        assert_eq!(*seen.borrow(), vec!["mapped.test".to_string()]);
    }

    #[test]
    fn invalid_rewrite_fails_without_reaching_the_impl() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let resolver = mapped(&seen);
        let host = SchemeHostPort::new(&AsciiIdna, b"https", b"bad.test", 443);
        let mut request = resolver.create_request(
            host,
            NetworkAnonymizationKey::new(),
            INVALID_NETWORK_HANDLE,
            NetLogWithSource::default(),
            None,
        );
        assert_eq!(start(&mut request), ERR_NAME_NOT_RESOLVED);
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn unmatched_host_port_passes_through() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let resolver = mapped(&seen);
        let host = HostPortPair::new("other.test", 80);
        let mut request = resolver.create_request_for_host_port(
            &host,
            &NetworkAnonymizationKey::new(),
            INVALID_NETWORK_HANDLE,
            &NetLogWithSource::default(),
            &None,
        );
        assert_eq!(start(&mut request), ERR_INTERNET_DISCONNECTED);
        assert_eq!(*seen.borrow(), vec!["other.test".to_string()]);
    }

    #[test]
    fn notfound_host_port_fails() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let resolver = mapped(&seen);
        let host = HostPortPair::new("bad.test", 80);
        let mut request = resolver.create_request_for_host_port(
            &host,
            &NetworkAnonymizationKey::new(),
            INVALID_NETWORK_HANDLE,
            &NetLogWithSource::default(),
            &None,
        );
        assert_eq!(start(&mut request), ERR_NAME_NOT_RESOLVED);
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn defaults_are_forwarded() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let resolver = mapped(&seen);
        assert!(!resolver.is_happy_eyeballs_v3_enabled());
        assert_eq!(
            resolver.get_target_network_for_testing(),
            INVALID_NETWORK_HANDLE
        );
        assert_eq!(resolver.get_dns_config_as_value(), Dict::new());
        let _ = EntryStaleness::default();
    }
}
