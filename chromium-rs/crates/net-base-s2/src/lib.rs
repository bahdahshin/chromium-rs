// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base`.
//!
//! C++ files covered:
//!
//! - `net/base/net_error_list.h` as [`net_error_list`]
//! - `net/base/net_errors.h` and `net/base/net_errors.cc` as [`net_errors`]
//! - `net/base/hash_value.h` and `net/base/hash_value.cc` as [`hash_value`]
//! - `net/base/address_family.h` and `net/base/address_family.cc` as
//!   [`address_family`]
//! - `net/base/ip_endpoint.h` and `net/base/ip_endpoint.cc` as [`ip_endpoint`]
//! - `net/base/host_port_pair.h` and `net/base/host_port_pair.cc` as
//!   [`host_port_pair`]
//! - `net/base/request_priority.h` and `net/base/request_priority.cc` as
//!   [`request_priority`]
//! - `net/base/network_isolation_partition.h` and
//!   `net/base/network_isolation_partition.cc` as
//!   [`network_isolation_partition`]
//! - `net/base/load_flags_list.h` and `net/base/load_flags.h` as [`load_flags`]
//! - `net/base/load_timing_info.h` and `net/base/load_timing_info.cc` as
//!   [`load_timing_info`]
//! - `net/base/address_map_linux.h` and `net/base/address_map_linux.cc` as
//!   [`address_map_linux`]
//! - `net/base/completion_repeating_callback.h` as
//!   [`completion_repeating_callback`]
//! - `net/base/proxy_server.h` and `net/base/proxy_server.cc` as
//!   [`proxy_server`]
//! - `net/base/proxy_chain.h` and `net/base/proxy_chain.cc` as [`proxy_chain`]
//! - `net/base/proxy_string_util.h` and `net/base/proxy_string_util.cc` as
//!   [`proxy_string_util`]
//!
//! ## Not ported
//!
//! - `net/base/address_map_linux.cc`: `AddressMapOwnerLinux::GetAddressTrackerLinux`
//!   and `GetAddressMapCacheLinux`. They return the classes `AddressTrackerLinux`
//!   and `AddressMapCacheLinux`, which are not ported yet.
//! - `net/base/ip_endpoint.cc`: the test hooks are kept per thread, as
//!   [`ip_endpoint::set_name_to_index_func_for_testing`] and
//!   [`ip_endpoint::set_index_to_name_func_for_testing`]. The default, which
//!   calls the operating system's `if_nametoindex` and `if_indextoname`, is the
//!   caller's [`ip_endpoint::InterfaceNames`].
//! - `net/base/net_errors.h`: `MapSystemError`, which is defined in
//!   `net/base/net_errors_posix.cc` and not in this slice.
//! - `net/base/hash_value.cc`, `net/base/ip_endpoint.cc` and the other `CHECK`
//!   and `DCHECK` messages, the logs and the tracing: they are left out.
//!   `DCHECK`s are `debug_assert!`.
//! - The Windows parts (Bluetooth socket addresses, `AF_BTH`, `winsock`) and
//!   the `absl` hashing. The Linux side is ported, and `IPEndPoint` derives
//!   `Hash`.
//! - `net/base/proxy_server.cc`, `proxy_chain.cc` and `proxy_string_util.cc`:
//!   the `base::Pickle` calls are the [`proxy_server::PickleWriter`] and
//!   [`proxy_server::PickleReader`] traits, and the URL parser is the caller's:
//!   `url::ParseAuthority` is needed by [`host_port_pair::UrlAuthority`], and
//!   `url::CanonicalizeHost` needs an IDNA mapping, which is
//!   [`third_party_api::icu::Idna`].
//! - `net/base/host_port_pair.cc`: `FromString` and `ParseHostAndPort` need
//!   `url::ParseAuthority` through [`host_port_pair::UrlAuthority`].
//!
//! ## Tests not ported
//!
//! - `net/base/proxy_string_util_unittest.cc` is not ported. Its cases parse
//!   proxy URIs and PAC strings, which need `url::ParseAuthority`.
//! - `net/base/proxy_server_unittest.cc`: the comparison test is not ported,
//!   because it parses proxy URIs. The other tests are ported with the same
//!   inputs and expected values, except the IDNA case (`f\u00fcpy`), which needs
//!   an IDNA mapping.
//! - `net/base/proxy_chain_unittest.cc`: the tests that parse proxy URIs, or
//!   that read a pickle that `base::Pickle` wrote, are not ported. Proxies are
//!   built with `ProxyServer::from_scheme_host_and_port` in place of
//!   `ProxyUriToProxyServer`, which gives the same proxies. The multi-proxy
//!   tests for the disabled build flag are not ported, since the flag is on.
//!   `Unequal` is ported as an ordering check of the same chains.
//! - `net/base/host_port_pair_unittest.cc`: `Parsing`, `ParsingIpv6` and
//!   `BadString` are not ported, since they need `url::ParseAuthority`.
//!   `ParsesFromUrl` and `ParsesFromUrlWithIpv6Brackets` need the URL parser,
//!   and `HostForURL` with a NUL character needs the logging. The other tests
//!   are ported.
//! - `net/base/ip_endpoint_unittest.cc`: ported, except the Windows Bluetooth
//!   tests and the `absl` hash test. The fake interface functions are an
//!   [`ip_endpoint::InterfaceNames`] of the test.
//! - `net/base/net_errors_unittest.cc`, `net/base/address_family_unittest.cc`
//!   and `net/base/hash_value_unittest.cc` are ported in the modules, with the
//!   same inputs and expected values.
//!
//! ## Differences from the C++
//!
//! - `CHECK`s that abort in C++ return `None` or an empty value here, and the
//!   function documents which. `NOTREACHED()` in a function that returns a
//!   value gives `None`.
//! - The `ipv6` and socket address code uses the Linux layouts of
//!   `sockaddr_in` and `sockaddr_in6` as byte buffers, with no `unsafe`.
//! - The build flags `ENABLE_QUIC_PROXY_SUPPORT` and
//!   `ENABLE_BRACKETED_PROXY_URIS` are constants in [`proxy_chain`], both on.
//!   Their values are not in this tree.
//! - `Pickle` is written as the [`proxy_server::PickleWriter`] and
//!   [`proxy_server::PickleReader`] traits. The byte format is the caller's.
//! - `FileErrorToNetError` takes the Mojo `FileError`, which has the values of
//!   `base::File::Error`.

pub mod address_family;
pub mod address_map_linux;
pub mod completion_repeating_callback;
pub mod hash_value;
pub mod host_port_pair;
pub mod ip_endpoint;
pub mod load_flags;
pub mod load_timing_info;
pub mod net_error_list;
pub mod net_errors;
pub mod network_isolation_partition;
pub mod proxy_chain;
pub mod proxy_server;
pub mod proxy_string_util;
pub mod request_priority;
