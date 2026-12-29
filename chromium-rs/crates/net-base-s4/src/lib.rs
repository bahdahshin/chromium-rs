// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base`: the address list, the auth
//! types, the I/O buffers, the cache and ECH enums, the upload stream and its
//! element readers, the scheme-host-port matcher, the network anonymization key
//! and the isolation info.
//!
//! ## C++ files covered
//!
//! - `net/base/address_list.h` and `net/base/address_list.cc` as
//!   [`address_list`]
//! - `net/base/auth.h` and `net/base/auth.cc` as [`auth`]
//! - `net/base/cache_type.h` as [`cache_type`]
//! - `net/base/ech_mode.h` as [`ech_mode`]
//! - `net/base/http_user_agent_settings.h` as [`http_user_agent_settings`]
//! - `net/base/io_buffer.h` and `net/base/io_buffer.cc` as [`io_buffer`], in
//!   part
//! - `net/base/isolation_info.h` and `net/base/isolation_info.cc` as
//!   [`isolation_info`]
//! - `net/base/load_timing_internal_info.h` and
//!   `net/base/load_timing_internal_info.cc` as [`load_timing_internal_info`]
//! - `net/base/network_anonymization_key.h` and
//!   `net/base/network_anonymization_key.cc` as [`network_anonymization_key`]
//! - `net/base/scheme_host_port_matcher.h` and
//!   `net/base/scheme_host_port_matcher.cc` as [`scheme_host_port_matcher`], in
//!   part: `EstimateMemoryUsage` is not ported
//! - `net/base/scheme_host_port_matcher_result.h` as
//!   [`scheme_host_port_matcher_result`]
//! - `net/base/scheme_host_port_matcher_rule.h` and
//!   `net/base/scheme_host_port_matcher_rule.cc` as
//!   [`scheme_host_port_matcher_rule`], in part: `EstimateMemoryUsage` is not
//!   ported
//! - `net/base/trace_constants.h` as [`trace_constants`]
//! - `net/base/upload_data_stream.h` and `net/base/upload_data_stream.cc` as
//!   [`upload_data_stream`]
//! - `net/base/upload_element_reader.h` and
//!   `net/base/upload_element_reader.cc` as [`upload_element_reader`]
//! - `net/base/upload_progress.h` as [`upload_progress`]
//!
//! ## Not ported
//!
//! - `net/base/io_buffer.cc`, `IOBuffer::SetSpan` and `IOBuffer::ClearSpan`. The
//!   C++ base class keeps a raw span to storage that the subclass owns. Here the
//!   view is the [`io_buffer::IOBuffer::span`] method of each buffer type, and
//!   the storage is owned by the type itself, so there is no pointer to set or
//!   clear.
//! - `EstimateMemoryUsage` of `SchemeHostPortMatcher`, of
//!   `SchemeHostPortMatcherRule` and of its four rule classes. It is only for
//!   tracing, which is left out.
//! - The `DCHECK`s of the C++ code, such as the consistency check in the
//!   `IsolationInfo` constructor, the `DCHECK`s of `CreateForRedirect`, and the
//!   `DCHECK` that a hostname pattern is not an IP address. Where the C++ would
//!   abort, this port does not. See the differences below.
//!
//! ## Tests not ported
//!
//! - `net/base/address_list_unittest.cc` and `net/base/io_buffer_unittest.cc`
//!   are ported as the tests of [`address_list`] and [`io_buffer`].
//! - `net/base/isolation_info_unittest.cc` is ported as the tests of
//!   [`isolation_info`], all of its cases.
//! - `net/base/scheme_host_port_matcher_rule_unittest.cc` is ported as the
//!   tests of [`scheme_host_port_matcher_rule`]. The case with the Unicode host
//!   `www.谷歌.cn` is checked with the punycode host instead, since no IDNA
//!   implementation is set up in this crate.
//! - `net/base/scheme_host_port_matcher_unittest.cc` is ported as the tests of
//!   [`scheme_host_port_matcher`].
//! - `net/base/network_anonymization_key_unittest.cc` is not ported here.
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
//! - The rule parser [`scheme_host_port_matcher_rule::from_untrimmed_raw_string`]
//!   takes the feature list and the URL authority parser as arguments, since
//!   the C++ reads a global feature list and the authority is a URL function.
//!   The IP block rules capture `IPBlockRuleSchemeFixes` when they are made,
//!   where the C++ `ToString` reads the feature again.
//! - The rule `Evaluate` takes the URL only. The effective port is computed from
//!   the canonical URL with the default port of its standard scheme, which is
//!   what `GURL::EffectiveIntPort` does with the URL functions.
//! - `isolation_info` takes the site for cookies of `net-cookies-s2`, not the
//!   mojom struct, since only the former has the methods of the C++ class.
//!   `IsolationInfo` has no `PartialEq`, as the C++ class has no `operator==`:
//!   use `is_equal_for_testing`.
//! - `isolation_info` serializes with the messages of `chromium-proto`. A
//!   frame ancestor relation whose value is not listed is read as no relation.
//! - `upload_data_stream` takes `UploadElementReader`s as trait objects, and
//!   `GetElementReaders` returns them as a slice.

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
pub mod upload_element_reader;
pub mod upload_progress;
