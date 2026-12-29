// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `services/network`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `services/network/conditional_cache_deletion_helper.{h,cc}`:
//!   [`conditional_cache_deletion_helper`].
//! - `services/network/public/cpp/content_decoding_interceptor.{h,cc}`:
//!   [`content_decoding_interceptor`]. Its tests are in
//!   `content_decoding_interceptor_tests.rs`.
//! - `services/network/disk_cache/mojo_shared_http_cache_client_remote.{h,cc}`:
//!   [`disk_cache::mojo_shared_http_cache_client_remote`].
//! - `services/network/mdns_responder.{h,cc}`: [`mdns_responder`]. The `.cc`
//!   is split into `mdns_responder/mod.rs`, `helper.rs` and `socket_handler.rs`.
//! - `services/network/public/cpp/alternate_protocol_usage_mojom_traits.{h,cc}`:
//!   [`alternate_protocol_usage_mojom_traits`].
//! - `services/network/public/cpp/auth_mojom_traits.{h,cc}`: [`auth_mojom_traits`].
//!   The `url::SchemeHostPort` read from `url/mojom/scheme_host_port_mojom_traits.cc`
//!   is in the same module, because only this file uses it.
//!
//! ## Not ported
//!
//! None.
//!
//! ## Tests not ported
//!
//! - `services/network/public/cpp/content_decoding_interceptor_unittest.cc`: 3 of
//!   the 14 `TEST` cases, `SimpleGzip`, `SimpleGzipBrotli` and `WrongContentType`,
//!   because they read `google.gz` or `google.gz.br`. Those fixtures
//!   (`services/test/data/decoder/`) are not in this checkout. The other 11 are
//!   ported in `content_decoding_interceptor_tests.rs`.
//!
//! The tests of the files that are ported are in their modules. The 32 `TEST`
//! cases of `mdns_responder_unittest.cc` are in `mdns_responder/tests.rs`, with
//! the byte-exact `CreateMdnsResponseTest` cases. The fake socket factory there
//! is a port of `net::MockMDnsSocketFactory`, with gmock expectations written as
//! a small `Expectation` list. There are two tests in
//! `mojo_shared_http_cache_client_remote_unittest.cc`, and they are ported.
//! `conditional_cache_deletion_helper` has no C++ test. Its tests here are
//! written from the C++ source.
//!
//! ## Differences from the C++
//!
//! - `mdns_responder`: names are `String`, so a wire name that is not UTF-8
//!   never matches a name of this responder. The timers and the tick clock are
//!   one `TaskQueue`, and `set_tick_clock_for_testing` replaces it. C++
//!   `base::Time::Now()` is the queue's clock. The name generator is
//!   `RandomUuidNameGenerator`, using `SystemRandom`. The manager does not have
//!   a default platform socket factory, so the caller passes one. A mojom IP
//!   address of the wrong size closes the pipe.
//! - `content_decoding_interceptor`: the brotli and zstd decoders are fakes
//!   from `DecodingSourceStreamFactory`. Each accepts only the bytes of its
//!   fixture and writes the plain text. The tests check the pipes and the
//!   completion of the interceptor, not the codecs. The fixtures are copied
//!   from `net/data/filter_unittests` to `tests/data/decoder/`. There is no
//!   gzip fixture, so no gzip decoder is made. The network service is not
//!   ported, and `ContentDecodingNetworkService` is its trait.
//! - `conditional_cache_deletion_helper`: the completion task is posted with a
//!   `PostTask` that the caller passes. C++ uses the current default task runner.
//!   A cache key that is not UTF-8 gives an invalid URL, because `GURL` in Rust
//!   takes a `&str`. A pending entry that is dropped with the helper is closed
//!   by the drop of its `EntryResult`, which closes the entry.
//! - `mojo_shared_http_cache_client_remote`: the `CHECK` that the factory pipe
//!   is valid is not reproduced, because chromium-mojom has no validity query.
//!   The remote's disconnect handler is replaced by a no-op where C++ sets a
//!   null callback. Posted tasks go to the `TaskQueue` given to `new`.
//!   `SharedCacheClientRemote::PendingFileSet` is the mojom `PendingReadOnlyFileSet`:
//!   the conversion from `sqlite_vfs::PendingFileSet`, which the C++ mojom type
//!   map does, is up to the caller.
//! - `alternate_protocol_usage_mojom_traits`: `from_mojom` maps the mojom
//!   `kUnspecifiedReason` to `UnspecifiedReason` (7). The C++ switch gives
//!   `ALTERNATE_PROTOCOL_USAGE_MAX` (8) for that value. `from_mojom_value`
//!   returns the C++ number 8 as an `i32`, for callers that need it. Rust cannot
//!   hold 8 in the enum.
//! - `auth_mojom_traits`: the `Read` functions return `Option` instead of `bool`
//!   and take an `Idna` for the `SchemeHostPort` constructor. The credentials
//!   are read from the mojom `String` into UTF-16 units, which never fails.
//!   chromium-mojom maps the mojom `String16` to a UTF-8 `String`, so a lone
//!   UTF-16 surrogate in the C++ credentials cannot arrive here.

pub mod alternate_protocol_usage_mojom_traits;
pub mod auth_mojom_traits;
pub mod conditional_cache_deletion_helper;
pub mod content_decoding_interceptor;
pub mod disk_cache;
pub mod mdns_responder;

#[cfg(test)]
mod content_decoding_interceptor_tests;
