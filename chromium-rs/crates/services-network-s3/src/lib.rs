// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `services/network`, slice 3.
//!
//! C++ files covered, all of their functions:
//! - `services/network/public/cpp/cors/cors_error_status.{h,cc}`
//! - `services/network/public/cpp/cross_origin_embedder_policy.{h,cc}`
//! - `services/network/public/cpp/renderer_process_id.h`
//! - `services/network/public/cpp/originating_process_id.{h,cc}`
//! - `services/network/public/cpp/record_ontransfersizeupdate_utils.h`
//! - `services/network/public/cpp/request_mode.{h,cc}`
//! - `services/network/public/cpp/resolve_host_client_base.{h,cc}`
//! - `services/network/public/cpp/simple_host_resolver.{h,cc}`
//! - `services/network/public/cpp/simple_url_loader_stream_consumer.h`
//! - `services/network/public/cpp/transferable_directory.{h,cc}`
//! - `services/network/public/cpp/transferable_directory_mojom_traits.{h,cc}`
//! - `services/network/public/cpp/trust_token_http_headers.{h,cc}`
//! - `services/network/resolve_host_request.{h,cc}`
//! - `services/network/shared_dictionary/shared_dictionary_constants.{h,cc}`
//! - `services/network/ssl_config_type_converter.{h,cc}`
//! - `services/network/ssl_config_service_mojo.{h,cc}`
//! - `services/network/throttling/network_conditions.{h,cc}`
//! - `services/network/throttling/throttling_network_interceptor.{h,cc}`
//! - `services/network/trust_tokens/trust_token_parameterization.{h,cc}`
//! - `services/network/trust_tokens/trust_token_request_helper.h`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every file of the slice is ported, with all its functions. Nothing is
//! missing in PORTED.tsv.
//!
//! The parts below depend on other crates, and are ported as traits or as
//! parameters where the C++ takes a global or a class of another slice:
//! - `RendererProcessId` is the `IdType` of `content-public-s1`. Its ID
//!   generator is not ported.
//! - `ResolveHostRequest` takes the `net` types, and the mojom typemaps that
//!   convert the requests from mojom are not in this slice.
//! - `SimpleHostResolver` takes and gives mojom types.
//! - `ThrottlingNetworkInterceptor` runs its timer on a `TaskQueue`, which the
//!   caller gives.
//! - `CanonicalizeHost` needs an IDNA object, which the caller gives.
//! - The handles of a transferable directory are sent through the trait
//!   `HandleTransfer`, which the caller gives. The Rust mojom `Handle` is a
//!   number that the caller assigns, and nothing in this crate creates it.
//!
//! ## Tests not ported
//!
//! - `transferable_directory_unittest.cc`: `OpenMountAndUnmount`,
//!   `SupportsMoveAsHandle` and `MojoTraitsWithHandle`. They are compiled only
//!   where `IS_DIRECTORY_TRANSFER_REQUIRED` is set. Its definition is in a build
//!   file that is not in the source tree, so the setting cannot be read here.
//!
//! The other tests of the slice are ported. The ones of
//! `transferable_directory_unittest.cc` are `TransferableDirectoryTest.ManipulatePathOnly`,
//! `TransferableDirectoryTest.OpenAndMountNotSupportedForPlatform` and
//! `TransferableDirectoryTest.MojoTraitsWithPath`. The last one calls the traits
//! directly, without serializing a Mojo message.
//!
//! `simple_host_resolver_unittest.cc`: `SimpleHostResolverTest.ResolveFourAddresses`
//! is ported against `test_network_context`, a fake `NetworkContext` in the
//! tests of this crate. Its `resolve_host` gives the two rules of the test: a
//! host in the mapping resolves to its address, and any other host fails with
//! `ERR_NAME_NOT_RESOLVED`. The C++ test instead uses
//! `TestNetworkContextWithHostResolver` in `services/network/test`, which is
//! not ported. A real resolver would come from `net-dns-s1`'s
//! `create_standalone_resolver`, but that needs a `HostResolverConstructors`,
//! and none is implemented in the tree. The test also does not set the mapping
//! rules of the C++ test. So this test checks only the conversion that
//! `SimpleHostResolver` does, not the resolver.
//!
//! `ssl_config_service_mojo_unittest.cc`: all tests are ported. The platform ECH
//! policy part of `NetworkServiceSSLConfigServiceTest.GetEchMode` is
//! `get_ech_mode_platform_policy`. It gives a getter in place of the platform
//! policy, which `NetworkContext` reads when `use_platform_ech_policy` is set and
//! which is not in this slice. The other tests build `SSLConfigServiceMojo`
//! directly, without a `NetworkService` and `NetworkContext`.
//!
//! ## Differences from the C++
//!
//! - `NetworkConditions` keeps its fields private, with the getters of C++.
//! - `OriginatingProcessId` writes its traced value through the trait
//!   `TracedValue`, which has only `write_int64`. The C++ writes the renderer
//!   process ID as an integer too, so the trace has the same data.
//! - `CorsErrorStatus` prints its enums with their Rust names, such as
//!   `kDisallowedByMode`. The mojom generator of C++ gives its own names, and the
//!   Rust bindings do not have them.
//! - `OriginatingProcessId::renderer_process_id` panics for the browser process.
//!   The C++ has a `CHECK` there.
//! - `ResolveHostClientBase` is a set of associated functions, not a base
//!   class. Its `NOTREACHED` defaults are debug assertions.
//! - `TransferableDirectory` holds an `OwnedFd` as its platform handle. Its
//!   `OpenForTransfer` and `Mount` are `NOTREACHED` on Linux in C++; here they
//!   assert in debug builds, and `mount` returns a closure that does nothing.
//! - The shared dictionary size limit is a thread-local value. A
//!   `ScopedDictionarySizeLimit` guard resets it, as the `ScopedClosureRunner`
//!   of C++ does.
//! - `TrustTokenRequestHelper` is a trait; its methods take `&mut self`.
//! - `SSLConfigServiceMojo` keeps the cert verifier as a `Weak` pointer, and
//!   notifies the observers synchronously, as C++ does. The tests check the
//!   config after each update, not during it.
//! - `SSL_GROUP_MLKEM1024` is not in `net-cert-s1`. The constant here is the IANA
//!   codepoint 0x0202. It is not checked against BoringSSL, whose headers are not
//!   in the source tree, and not against the IANA registry, which could not be
//!   reached when this was written.
//! - `base::TaskPriority` is a local enum with the one value that the file uses,
//!   since `chromium-base` has no task priorities.
//! - `ThrottlingNetworkInterceptor`: when the rotation shift is negative, nothing
//!   is rotated.
//! - The mojom `FilePath` of the Rust bindings holds a string. `to_mojom` in
//!   `transferable_directory_mojom_traits` returns `None` for a path that is not
//!   valid UTF-8, where the C++ sends the bytes.
//! - The arithmetic of the throttling code wraps, and does not panic.
//! - `SimpleHostResolver` takes its network context as an `Rc`, which it keeps.
//!   If the factory gives no context, or `create` gets none, the callback runs
//!   at once with `ERR_FAILED`.

#![allow(non_upper_case_globals, non_camel_case_types, non_snake_case)]

pub mod cors_error_status;
pub mod cross_origin_embedder_policy;
pub mod network_conditions;
pub mod originating_process_id;
pub mod record_ontransfersizeupdate_utils;
pub mod renderer_process_id;
pub mod request_mode;
pub mod resolve_host_client_base;
pub mod resolve_host_request;
pub mod shared_dictionary_constants;
pub mod simple_host_resolver;
pub mod simple_url_loader_stream_consumer;
pub mod ssl_config_service_mojo;
pub mod ssl_config_type_converter;
#[cfg(test)]
mod test_network_context;
pub mod throttling_network_interceptor;
pub mod transferable_directory;
pub mod transferable_directory_mojom_traits;
pub mod trust_token_http_headers;
pub mod trust_token_parameterization;
pub mod trust_token_request_helper;
