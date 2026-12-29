// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of Chromium's `services/network/public/cpp` and
//! `services/network/devtools_durable_msg`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `public/cpp/basic_data_buffer_factory.h` and `.cc`: [`basic_data_buffer_factory`].
//!   Its unit tests are ported, except for one (see below).
//! - `public/cpp/ct_policy_status_mojom_traits.h` and `.cc`:
//!   [`ct_policy_status_mojom_traits`].
//! - `public/cpp/url_request_param_mojom_traits.h` and `.cc`:
//!   [`url_request_param_mojom_traits`].
//! - `public/cpp/reporting_api_report_mojom_traits.h` and `.cc`:
//!   [`reporting_api_report_mojom_traits`].
//! - `public/cpp/mole/mole_configuration.h` and `.cc`: [`mole_configuration`].
//!   Its five unit tests are ported, except one assertion: the C++ test
//!   refuses a ciphersuite that contains the byte `0xFF`. The ciphersuite is a
//!   Rust `String`, which cannot hold that byte, so the port checks `0x7F`
//!   instead (see below).
//! - `public/cpp/connection_allowlist_parser.h` and `.cc`:
//!   [`connection_allowlist_parser`]. The 15 tests of
//!   `connection_allowlist_unittest.cc` are ported, with the test engine of
//!   `components-sync-device-info-s1` for URL patterns.
//! - `public/cpp/host_resolver_mojom_traits.h` and `.cc`:
//!   [`host_resolver_mojom_traits`]. Five of its six unit tests are ported.
//! - `devtools_durable_msg.h` and `.cc`: [`devtools_durable_msg`]. The C++
//!   tests of the collector, `devtools_durable_msg_collector_unittest.cc`, use
//!   this class through the collector. That file is in no crate, and it is not
//!   ported here. The tests in the module are the port's own.
//!
//! ## Not ported
//!
//! Nothing. Every function of the files above is ported. The C++ IP address
//! and IP endpoint mojom traits are in no crate. The read of an endpoint in
//! [`host_resolver_mojom_traits`] uses the IP address read of
//! `services_network_s10`, and writes the same fields.
//!
//! ## Tests not ported
//!
//! - `basic_data_buffer_factory_unittest.cc`: `AppendNullBuffer`
//!   (`EXPECT_CHECK_DEATH(buffers->Append(nullptr))`). A Rust `Box` cannot be
//!   null, so the call cannot be written.
//! - `host_resolver_mojom_traits_unittest.cc`: `ResolveErrorInfo`. It round
//!   trips a `net::ResolveErrorInfo` through the mojom struct. Its traits are
//!   `StructTraits<network::mojom::ResolveErrorInfoDataView, net::ResolveErrorInfo>`
//!   in `services/network/public/cpp/network_param_mojom_traits.h`, which no
//!   crate has. No code of this crate runs in the test.
//! - `mole_configuration_unittest.cc`: in `ValidatedFactoriesEnforceInvariants`,
//!   the ciphersuite `"P256-\xFF"` is refused. A Rust `String` cannot hold the
//!   byte `0xFF`, so that case cannot be written. The port checks
//!   `"P256-\u{7f}"` in its place, which the C++ test does not check.
//! - `connection_allowlist_unittest.cc`: `ConnectionAllowlistFuzz` is a fuzz
//!   test, which needs the FuzzTest library.
//!
//! ## Differences from the C++
//!
//! - `BasicDataBuffer` and `BasicDataBufferList` are created only through
//!   [`basic_data_buffer_factory::BasicDataBufferFactory`]. The C++
//!   `base::PassKey` is replaced by private constructors.
//! - The C++ `CHECK` calls are `assert!`s with a `# Panics` note.
//! - Class identifiers are the addresses of private statics.
//! - `mole_configuration`: the C++ `base::flat_map` of moderators is a sorted
//!   `Vec` with a binary search. The C++ constructors that are private are
//!   private here too, and the `create` functions are the only way in.
//! - `reporting_api_report_mojom_traits::report_from_mojom` changes its output
//!   only when the whole read succeeds. The C++ `Read` writes each field as it
//!   reads it, so a failed read can leave earlier fields changed.
//! - `connection_allowlist_parser`: the URL pattern parser is `liburlpattern`
//!   in C++, so the functions that check patterns take the engine as the
//!   first argument (see [`components_sync_device_info_s1`]). The header
//!   value is bytes, as the C++ `std::string` is. The origin of a mojom
//!   `Origin` is made as the C++ `StructTraits::Read` makes it, and a read
//!   that would fail gives no match.
//! - Mojom structs are converted as whole values (`report_to_mojom` and
//!   `report_from_mojom`). The C++ `StructTraits` getters are not separate
//!   functions.
//! - `host_resolver_mojom_traits`: the C++ `StructTraits::Read` functions
//!   return `false`, and here they return `None`. The C++ writes each field to
//!   the out parameter as it reads it, so a failed read can leave earlier
//!   fields changed. Here the value is not written at all on failure.
//! - The C++ `DnsOverHttpsServerConfig::FromString` uses the built-in URI
//!   template library, which this crate does not have. The functions that
//!   read a DoH template take a `UriTemplateExpander` as their first argument.
//!   The mojom `int8` `ndots` is cut to 8 bits when it is written, as the C++
//!   implicit conversion does.
//! - The C++ round trip `mojo::test::SerializeAndDeserialize` is the
//!   conversion to the mojom struct and back. The wire encoding is not part of
//!   this crate.
//! - `SecureDnsPolicy::Bootstrap` panics in `secure_dns_policy_to_mojom`, as
//!   the C++ `NOTREACHED()` does.
//! - `devtools_durable_msg`: [`devtools_durable_msg::DevtoolsDurableMessage::new`]
//!   returns the `Rc<RefCell<..>>` that owns the message. The others hold the
//!   `Weak` of `get_weak_ptr`, and `add_bytes` takes that `Weak`. The owner
//!   must hold the only strong reference. When the accounting delegate drops
//!   it, `add_bytes` sees that the message was evicted, and the bytes are not
//!   added.
//! - `devtools_durable_msg::DevtoolsDurableMessage::retrieve` takes the
//!   decoders as a `DecodingSourceStreamFactory`, since the C++ uses the
//!   built-in brotli, gzip and zstd decoders. It panics if a decoding stream
//!   cannot be made. The decoded bytes are copied from a
//!   `FillOnceIOBuffer` into the growable buffer.
//! - The source stream of the encoded bytes owns a copy of them, since a boxed
//!   `SourceStream` cannot borrow. If the destination buffer cannot take the
//!   bytes, the read returns `ERR_FAILED`.

pub mod basic_data_buffer_factory;
pub mod connection_allowlist_parser;
pub mod ct_policy_status_mojom_traits;
pub mod devtools_durable_msg;
pub mod host_resolver_mojom_traits;
pub mod mole_configuration;
pub mod reporting_api_report_mojom_traits;
pub mod url_request_param_mojom_traits;
