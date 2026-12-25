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
//!   parser, `SchemeHostPortMatcherRule::FromUntrimmedRawString`, is in no
//!   slice. The caller passes it in as a [`proxy_host_matching_rules::RuleParser`].
//! - `net/proxy_resolution/proxy_host_matching_rules.cc`: the IP checks use
//!   `std::net`, not `net::IPAddress`, because `net-base-s1` is not a
//!   dependency of this crate. `net::IsLocalhost` is a private helper here
//!   with the same rules.
//! - The `DCHECK`, `CHECK` and `NOTREACHED` messages, the logs and the tracing
//!   are left out. `DCHECK`s are `debug_assert!`.
//! - The build flags that the C++ `CHECK`s test. `ENABLE_BRACKETED_PROXY_URIS`
//!   and `ENABLE_QUIC_PROXY_SUPPORT` are on, so the checks cannot fail.
//!
//! ## Tests not ported
//!
//! The tests in `tests.rs` cover the parts that need no `GURL` and no PAC
//! parser. These C++ tests are not ported, because they need a `GURL` or the
//! URI and PAC parsers, which need the `url` parser deps: `proxy_config_unittest.cc`,
//! `proxy_host_matching_rules_unittest.cc`, `proxy_info_unittest.cc` (the
//! parsing cases), and `proxy_list_unittest.cc` (the `SetFromPacString`,
//! `RemoveProxiesWithoutScheme` and `Fallback` cases that parse PAC strings).
//!
//! ## Differences from the C++
//!
//! - The C++ copy constructors and copy assignments of the rule holders
//!   re-parse the rules. The rule parser is supplied by the caller, so
//!   [`proxy_host_matching_rules::ProxyHostMatchingRules`] has no `Clone`.
//!   It has `copy_from`, which takes the parser. The types that hold it,
//!   [`proxy_config::ProxyRules`], [`proxy_config::ProxyConfig`] and their
//!   rules, are not `Clone` for the same reason.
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
mod tests;
