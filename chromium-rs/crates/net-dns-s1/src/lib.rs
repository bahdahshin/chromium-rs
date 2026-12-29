// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the shared net/dns files: HostResolver and its public types.
//!
//! Files covered:
//! - net/dns/host_resolver.h and host_resolver.cc
//! - net/dns/dns_alias_utility.h and dns_alias_utility.cc
//! - net/dns/dns_platform_attempt_factory.h
//! - net/dns/mapped_host_resolver.h and mapped_host_resolver.cc
//! - net/base/net_info_source_list.h
//! - net/dns/public/dns_config_overrides.h and dns_config_overrides.cc
//! - net/dns/public/dns_query_type.h and dns_query_type.cc
//! - net/dns/public/host_resolver_results.h and host_resolver_results.cc
//! - net/dns/public/host_resolver_source.h and host_resolver_source.cc
//! - net/dns/public/insecure_dns_mode.h
//! - net/dns/public/mdns_listener_update_type.h
//! - net/dns/public/resolve_error_info.h and resolve_error_info.cc
//!
//! ## Not ported
//! - net::HostResolverManager, net::HostCache, net::ContextHostResolver,
//!   net::ResolveContext, net::StaleHostResolver. The factory functions take
//!   the `HostResolverConstructors` trait instead, and the marker traits
//!   `HostCache`, `HostResolverManager` and `UrlRequestContext` stand in for
//!   the classes. Their methods come with their own ports.
//! - net::DnsConfig, net::DnsOverHttpsConfig and net::SecureDnsMode. The
//!   overrides use the `DnsConfig` trait, which gives the fields of DnsConfig.
//! - net::HostMappingRules. MappedHostResolver uses the `HostMappingRules`
//!   trait.
//! - net::DnsAttempt. The platform attempt factory returns the associated
//!   type `Attempt`.
//! - dns_names_util::IsValidDnsRecordName. FixUpDnsAliases takes it as a
//!   parameter.
//! - The ICU IDNA object. FixUpDnsAliases takes it as a parameter.
//! - net::HostResolverSystemTask. Only its default retry count is used.
//! - The net task scheduler. get_task_runner takes the task runner choice
//!   through the `TaskRunnerSource` trait.
//! - The Android branch of CreateStandaloneNetworkBoundResolver. On Linux and
//!   ChromeOS the C++ returns nullptr, and so does this port.
//!
//! ## Tests not ported
//! - net/dns/dns_alias_utility_unittest.cc: the test of FixUpDnsAliases is
//!   partly ported. The expectations that depend on IsValidDnsRecordName, and
//!   the long alias case, need that function. They are not ported yet.
//! - net/dns/mapped_host_resolver_unittest.cc: not ported. It needs
//!   MockHostResolver, the real HostMappingRules and the ICU IDNA object. The
//!   tests here check the rewrites and the forwarding with test rules.
//!
//! ## Differences from the C++
//! - C++ DCHECKs are not checked. The code behaves as the release build does.
//! - C++ NOTREACHED() defaults do not crash. The default for CreateDohProbeRequest
//!   and CreateMdnsListener is a request that fails with ERR_NOT_IMPLEMENTED.
//!   The default for SetRequestContext does nothing. The default for the
//!   testing getters returns None.
//! - The C++ overloads of CreateRequest have different names here:
//!   create_request takes a SchemeHostPort, and create_request_for_host_port
//!   takes a HostPortPair.
//! - Delegates are passed as Rc<dyn ...> and their methods take &self. The
//!   requests keep them, so they cannot be borrowed for the call only.
//! - Host::as_scheme_host_port and Host::as_host_port_pair return Option, where
//!   C++ asserts. Host::get_scheme returns an empty slice for a host pair.
//! - The host names of a SchemeHostPort are canonical ASCII, so the conversion
//!   to String does not replace any bytes. In FixUpDnsAliases, a canonical
//!   output that is not valid UTF-8 is dropped.
//! - HttpsSvcbOptions::from_features takes the FeatureList, and get_task_runner
//!   takes the value of the net task scheduler feature. The C++ reads the
//!   global feature state.
//! - DnsConfigOverrides, ManagerOptions and the factories are generic over the
//!   DnsConfig type, since DnsConfig is not in this crate.
//! - EntryStaleness is only the data of HostCache::EntryStaleness. Its methods
//!   are not here.
//! - Set and map types of base::flat_set are BTreeSet, as in chromium-base.

pub mod dns_alias_utility;
pub mod dns_config_overrides;
pub mod dns_platform_attempt_factory;
pub mod dns_query_type;
pub mod host_resolver;
pub mod host_resolver_results;
pub mod host_resolver_source;
pub mod insecure_dns_mode;
pub mod mapped_host_resolver;
pub mod mdns_listener_update_type;
pub mod net_info_source_list;
pub mod resolve_error_info;
