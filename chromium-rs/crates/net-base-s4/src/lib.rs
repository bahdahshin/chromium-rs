// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base`: the address list, the auth
//! types, the I/O buffers, the cache and ECH enums, the upload stream base, the
//! scheme-host-port matcher, the network anonymization key and the isolation
//! info.
//!
//! ## C++ files covered
//!
//! - `net/base/address_list.h` and `net/base/address_list.cc` as
//!   [`address_list`]
//! - `net/base/auth.h` and `net/base/auth.cc` as [`auth`]
//! - `net/base/cache_type.h` as [`cache_type`]
//! - `net/base/ech_mode.h` as [`ech_mode`]
//! - `net/base/http_user_agent_settings.h` as [`http_user_agent_settings`]
//! - `net/base/io_buffer.h` and `net/base/io_buffer.cc` as [`io_buffer`]
//! - `net/base/isolation_info.h` as [`isolation_info`], and the parts of
//!   `net/base/isolation_info.cc` listed below
//! - `net/base/load_timing_internal_info.h` and
//!   `net/base/load_timing_internal_info.cc` as [`load_timing_internal_info`]
//! - `net/base/network_anonymization_key.h` and
//!   `net/base/network_anonymization_key.cc` as [`network_anonymization_key`]
//! - `net/base/scheme_host_port_matcher.h` and
//!   `net/base/scheme_host_port_matcher.cc` as [`scheme_host_port_matcher`]
//! - `net/base/scheme_host_port_matcher_result.h` as
//!   [`scheme_host_port_matcher_result`]
//! - `net/base/scheme_host_port_matcher_rule.h` as
//!   [`scheme_host_port_matcher_rule`], which is the rule trait only
//! - `net/base/trace_constants.h` as [`trace_constants`]
//! - `net/base/upload_data_stream.h` and `net/base/upload_data_stream.cc` as
//!   [`upload_data_stream`], in part
//! - `net/base/upload_progress.h` as [`upload_progress`]
//!
//! ## Not ported
//!
//! - `net/base/scheme_host_port_matcher_rule.cc` is in no slice. Its four rule
//!   classes (`SchemeHostPortMatcherHostnamePatternRule`,
//!   `SchemeHostPortMatcherIPHostRule`, `SchemeHostPortMatcherIPBlockRule`, and
//!   the rule parser `FromUntrimmedRawString`) are therefore not ported. The
//!   matcher takes any [`scheme_host_port_matcher_rule::SchemeHostPortMatcherRule`]
//!   and a parser function from the caller.
//! - `net/base/upload_data_stream.cc`, `GetElementReaders`: it returns the
//!   `UploadElementReader`s of the subclass, and those readers are in no slice.
//! - `net/base/isolation_info.cc`: `ValidateSameSite`, `IsConsistent`,
//!   `CreateForInternalRequest`, `CreateIfConsistent`, `CreateForRedirect`,
//!   `IsEqualForTesting`, `DebugString`, `Serialize`, `Deserialize`,
//!   `SerializeFrameAncestorRelation` and `DeserializeFrameAncestorRelation`.
//!   They need `SiteForCookies` methods from `net/cookies/site_for_cookies.cc`,
//!   which no slice ports, or the messages of `net/base/isolation_info.proto`,
//!   which `chromium-proto` does not have. The `DCHECK` in the constructor that
//!   checks consistency is left out for the same reason.
//! - `EstimateMemoryUsage` of `SchemeHostPortMatcher`. It is only for tracing,
//!   which is left out.
//! - The `CHECK`s of the C++ code. Where the C++ would abort, this port does
//!   not. See the differences below.
//!
//! ## Tests not ported
//!
//! - `net/base/address_list_unittest.cc` and `net/base/io_buffer_unittest.cc`
//!   are ported as the tests of [`address_list`] and [`io_buffer`].
//! - `net/base/network_anonymization_key_unittest.cc` and
//!   `net/base/isolation_info_unittest.cc` need sites made from origins, and so
//!   a `UrlFunctions` implementation with the URL parser, which no slice ports.
//! - `net/base/scheme_host_port_matcher_rule_unittest.cc` and
//!   `net/base/scheme_host_port_matcher_unittest.cc` test the concrete rule
//!   classes, which are not ported.
//!
//! ## Differences from the C++
//!
//! - The feature list is passed to the functions that read it, as
//!   `chromium-base` does not keep a global one. The partition-by-default
//!   flag is a static atomic. `PartitionByDefault` takes whether the feature was
//!   overridden, since `FeatureList` does not say so.
//! - The C++ shared pointers to data (`scoped_refptr`) are plain values, or
//!   `Rc` where a buffer is shared.
//! - `IOBuffer` is the trait [`io_buffer::IOBuffer`] over owned storage. A
//!   `WrappedIOBuffer` copies its data, since safe Rust cannot keep the
//!   caller's memory. `IOBufferWithSize` is zeroed where the C++ is not.
//! - A `CHECK` that the C++ makes is not kept as an abort. Sizes that do not
//!   fit in an `int` are reported as `i32::MAX`, and offsets outside a buffer
//!   are clamped into it. `NetworkAnonymizationKey::from_value` and the other
//!   parsers return `None` where the C++ returns `false`.
//! - `NetworkAnonymizationKey` and `IsolationInfo` take the URL functions and
//!   the suffix set as arguments, where the C++ reads them from globals.
//! - `AddressList` takes an [`address_list::AddrInfo`] for each `addrinfo`
//!   entry, with the canonical name and the socket address bytes.
//! - `AuthCredentials` keeps the username and password as `Vec<u16>`.
//! - `load_timing_internal_info` re-exports the types generated in
//!   `chromium-mojom`, which have the defaults and equality of the C++.
//! - `isolation_info` builds a zero-nonce network isolation key as an empty key,
//!   where the key refuses a zero nonce.

pub mod address_list;
pub mod auth;
pub mod cache_type;
pub mod ech_mode;
pub mod http_user_agent_settings;
pub mod io_buffer;
pub mod isolation_info;
pub mod load_timing_internal_info;
pub mod network_anonymization_key;
pub mod scheme_host_port_matcher;
pub mod scheme_host_port_matcher_result;
pub mod scheme_host_port_matcher_rule;
pub mod trace_constants;
pub mod upload_data_stream;
pub mod upload_progress;
