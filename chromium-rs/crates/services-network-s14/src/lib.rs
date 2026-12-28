// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `services/network`.
//!
//! ## State
//!
//! This crate has not been accepted, because the mDNS responder and the
//! content decoding interceptor are not ported, with 46 of their C++ tests.
//!
//! ## Files ported
//!
//! - `services/network/conditional_cache_deletion_helper.{h,cc}`:
//!   [`conditional_cache_deletion_helper`].
//! - `services/network/disk_cache/mojo_shared_http_cache_client_remote.{h,cc}`:
//!   [`disk_cache::mojo_shared_http_cache_client_remote`].
//! - `services/network/public/cpp/alternate_protocol_usage_mojom_traits.{h,cc}`:
//!   [`alternate_protocol_usage_mojom_traits`].
//! - `services/network/public/cpp/auth_mojom_traits.{h,cc}`: [`auth_mojom_traits`].
//!   The `url::SchemeHostPort` read from `url/mojom/scheme_host_port_mojom_traits.cc`
//!   is in the same module, because only this file uses it.
//!
//! ## Not ported
//!
//! - `services/network/mdns_responder.{h,cc}`: not started.
//! - `services/network/public/cpp/content_decoding_interceptor.{h,cc}`: not started.
//!
//! ## Tests not ported
//!
//! - `services/network/mdns_responder_unittest.cc`: all 32 `TEST` cases, because
//!   `mdns_responder` is not ported.
//! - `services/network/public/cpp/content_decoding_interceptor_unittest.cc`: all
//!   14 `TEST` cases, because `content_decoding_interceptor` is not ported.
//!
//! The tests of the files that are ported are in their modules. There are two
//! in `mojo_shared_http_cache_client_remote_unittest.cc`, and they are ported.
//! `conditional_cache_deletion_helper` has no C++ test. Its tests here are
//! written from the C++ source.
//!
//! ## Differences from the C++
//!
//! - `conditional_cache_deletion_helper`: the completion task is posted with a
//!   `PostTask` that the caller passes. C++ uses the current default task runner.
//!   A cache key that is not UTF-8 gives an invalid URL, because `GURL` in Rust
//!   takes a `&str`. A pending entry that is dropped with the helper is dropped
//!   by Rust, and is not closed as C++ leaves it.
//! - `mojo_shared_http_cache_client_remote`: the `CHECK` that the factory pipe
//!   is valid is not reproduced, because chromium-mojom has no validity query.
//!   The remote's disconnect handler is replaced by a no-op where C++ sets a
//!   null callback. Posted tasks go to the `TaskQueue` given to `new`.
//!   `SharedCacheClientRemote::PendingFileSet` is the mojom `PendingReadOnlyFileSet`:
//!   the conversion from `sqlite_vfs::PendingFileSet`, which the C++ mojom type
//!   map does, is up to the caller.
//! - `alternate_protocol_usage_mojom_traits`: `from_mojom` maps the mojom
//!   `kUnspecifiedReason` to `UnspecifiedReason` (7). C++ maps it to
//!   `ALTERNATE_PROTOCOL_USAGE_MAX` (8), because `kMaxValue` has the same number
//!   and that is the `case` that matches. Rust cannot hold 8 in this enum.
//! - `auth_mojom_traits`: the `Read` functions return `Option` instead of `bool`
//!   and take an `Idna` for the `SchemeHostPort` constructor. The credentials
//!   are read from the mojom `String` into UTF-16 units, which never fails.
//!   chromium-mojom maps the mojom `String16` to a UTF-8 `String`, so a lone
//!   UTF-16 surrogate in the C++ credentials cannot arrive here.

pub mod alternate_protocol_usage_mojom_traits;
pub mod auth_mojom_traits;
pub mod conditional_cache_deletion_helper;
pub mod disk_cache;
