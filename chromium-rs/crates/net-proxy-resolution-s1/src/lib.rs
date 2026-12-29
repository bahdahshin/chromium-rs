// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/proxy_resolution`.
//!
//! C++ files covered:
//!
//! - `net/proxy_resolution/proxy_host_matching_rules.h` and
//!   `proxy_host_matching_rules.cc` as [`proxy_host_matching_rules`]
//! - `net/proxy_resolution/proxy_retry_info.h` as [`proxy_retry_info`]
//! - `net/proxy_resolution/proxy_list.h` and `proxy_list.cc` as [`proxy_list`]
//! - `net/proxy_resolution/proxy_config.h` and `proxy_config.cc` as
//!   [`proxy_config`]
//! - `net/proxy_resolution/proxy_info.h` and `proxy_info.cc` as [`proxy_info`]
//! - `net/proxy_resolution/pac_retry_throttler.h` and `pac_retry_throttler.cc`
//!   as [`pac_retry_throttler`]
//! - `net/proxy_resolution/proxy_config_with_annotation.h` and
//!   `proxy_config_with_annotation.cc` as [`proxy_config_with_annotation`]
//! - `net/proxy_resolution/proxy_config_service.h` and
//!   `proxy_config_service.cc` as [`proxy_config_service`]
//! - `net/proxy_resolution/proxy_resolution_request.h` as
//!   [`proxy_resolution_request`]
//! - `net/proxy_resolution/proxy_resolver.h` as [`proxy_resolver`]
//! - `net/proxy_resolution/pac_file_data.h` and `pac_file_data.cc` as
//!   [`pac_file_data`]
//! - `net/proxy_resolution/resolve_host_request.h` and
//!   `resolve_host_request.cc` as [`resolve_host_request`]
//!
//! ## Not ported
//!
//! - `net/proxy_resolution/proxy_config_service.cc`:
//!   `ProxyConfigService::CreateSystemProxyConfigService`. Its Linux and ChromeOS
//!   branches are [`proxy_config_service::create_system_proxy_config_service`].
//!   The platform parts, `ProxyConfigServiceLinux` and the task runners, are the
//!   caller's [`proxy_config_service::SystemProxyConfigPlatform`]. The other
//!   platforms are other systems. The direct service and the ChromeOS unset
//!   service are ported. The `LOG(ERROR)` of the ChromeOS branch is not.
//! - `net/proxy_resolution/proxy_host_matching_rules.cc`: the general rule
//!   parser, `SchemeHostPortMatcherRule::FromUntrimmedRawString`, is in
//!   `net-base-s4`. The caller passes it in as a
//!   [`proxy_host_matching_rules::RuleParser`].
//! - `net/proxy_resolution/proxy_host_matching_rules.cc`: the IP checks use
//!   `std::net`, not `net::IPAddress`, because `net-base-s1` is not a
//!   dependency of this crate. `net::IsLocalhost` is a private helper here
//!   with the same rules.
//! - The `DCHECK`, `CHECK` and `NOTREACHED` messages, the logs and the tracing
//!   are left out. `DCHECK`s are `debug_assert!`.
//! - The build flags that the C++ `CHECK`s test. `ENABLE_BRACKETED_PROXY_URIS`
//!   and `ENABLE_QUIC_PROXY_SUPPORT` are on, so the checks cannot fail.
//!
//! ## Tests ported
//!
//! - `proxy_config_unittest.cc` as `proxy_config_unittest`, except the
//!   `EXPECT_CHECK_DEATH` cases, which need the builds where the flags are off.
//! - `proxy_host_matching_rules_unittest.cc` as `proxy_host_matching_rules_unittest`.
//! - `proxy_info_unittest.cc` as `proxy_info_unittest`.
//! - `proxy_list_unittest.cc` as `proxy_list_unittest`, except the
//!   `EXPECT_DEATH_IF_SUPPORTED` case of `MultiProxyChainToPacString`, which is
//!   checked as `None` instead.
//! - `tests.rs` holds further tests of this crate, with the helpers in `test_deps`.
//!
//! ## Tests not ported
//!
//! - `proxy_config_unittest.cc`: `ParseProxyRulesDisallowQuicProxySupportIfBuildFlagDisabled`
//!   and `ParseProxyRulesDisallowMultiProxyChainsInReleaseBuilds`. They check
//!   for a crash in builds where the flags are off, and these builds are not
//!   ported.
//! - `proxy_list_unittest.cc`: none.
//!
//! ## Differences from the C++
//!
//! - The C++ copy constructors and copy assignments of the rule holders
//!   re-parse the rules. The rule parser is supplied by the caller, so
//!   [`proxy_host_matching_rules::ProxyHostMatchingRules`] has no `Clone`.
//!   It has `copy_from`, which takes the parser. The types that hold it,
//!   [`proxy_config::ProxyRules`], [`proxy_config::ProxyConfig`] and their
//!   rules, are not `Clone` for the same reason.
//! - `kBypassProxyForUnspecifiedIpAddresses` is read as its default value. The
//!   C++ checks the live `FeatureList` state, which a test can override. The
//!   public `matches_implicit_rules` has no feature list parameter, so an
//!   override does not change the result here.
//! - The traffic annotation of `DIRECT_PROXY_TRAFFIC_ANNOTATION` has no text.
//!   The `sender`, `description` and `policy` text of the C++ annotation is
//!   not kept, because `define_network_traffic_annotation` in `net-log-s1`
//!   ignores it.
//! - `TimeTicks::Now()` is not in `chromium-base`. Methods that need the
//!   current time take `now: TimeTicks`.
//! - `NetLogWithSource` is in `net-extras-s1`, which is not a dependency. The
//!   net log calls are made through [`proxy_list::ProxyListNetLog`].
//! - The `OneShotTimer` of the PAC retry throttler is the
//!   [`pac_retry_throttler::OneShotTimer`] trait. The owner calls
//!   `on_retry_schedule_timer_fired` when the timer fires.
//! - `ProxyChain` and `ProxyServer` are the types of `net-base-s2`.
//!   `ProxyList::ToDebugString` and `ProxyInfo::ToDebugString` return `None`
//!   where the C++ would CHECK, for a chain with no valid proxy.
//! - `ResolveHostResult` takes the bool that the caller computes from the
//!   completed request, since `HostResolver` is in `net/dns`.

pub mod pac_file_data;
pub mod pac_retry_throttler;
pub mod proxy_config;
pub mod proxy_config_service;
pub mod proxy_config_with_annotation;
pub mod proxy_host_matching_rules;
pub mod proxy_info;
pub mod proxy_list;
pub mod proxy_resolution_request;
pub mod proxy_resolver;
pub mod proxy_retry_info;
pub mod resolve_host_request;

#[cfg(test)]
mod proxy_config_unittest;
#[cfg(test)]
mod proxy_host_matching_rules_unittest;
#[cfg(test)]
mod proxy_info_unittest;
#[cfg(test)]
mod proxy_list_unittest;
#[cfg(test)]
mod test_deps;
#[cfg(test)]
mod tests;
