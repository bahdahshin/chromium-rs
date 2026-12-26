// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/base`: the feature flags, the network
//! isolation key, the exponential back-off, the network handles, the load
//! states, the idempotency enum and the completion callbacks.
//!
//! C++ files covered:
//!
//! - `net/base/features.h` and `net/base/features.cc` as [`features`], for the
//!   Linux and ChromeOS build. See "Not ported" for what is left out.
//! - `net/base/network_isolation_key.h` and `net/base/network_isolation_key.cc`
//!   as [`network_isolation_key`]
//! - `net/base/backoff_entry.h` and `net/base/backoff_entry.cc` as
//!   [`backoff_entry`]
//! - `net/base/network_handle.h` and `net/base/network_handle.cc` as
//!   [`network_handle`]
//! - `net/base/idempotency.h` as [`idempotency`]
//! - `net/base/load_states_list.h` and `net/base/load_states.h` as
//!   [`load_states`]
//! - `net/base/completion_once_callback.h` as [`completion_once_callback`]
//!
//! ## Not ported
//!
//! - The Windows, macOS, Apple, Android and iOS features and parameters of
//!   `features.h` and `features.cc`. They are inside `#if` branches for those
//!   systems, and they are not in this crate. The branches that the Linux and
//!   ChromeOS build takes are ported.
//! - The defaults of three parameters, `QuicHandshakeTimeout`,
//!   `MaxIdleTimeBeforeCryptoHandshake` and `mtu`, come from quiche:
//!   `quic::kMaxTimeForCryptoHandshakeSecs`, `quic::kInitialIdleTimeoutSecs`
//!   and `quic::kDefaultMaxPacketSize`. Quiche is not in this tree, so they are
//!   the fields of [`features::QuicDefaults`], which the caller supplies.
//! - `base::FeatureParam`'s cache of parsed values, which is for speed only.
//!   Each `get` reads the feature list again.
//! - The pass keys of `NetworkIsolationKey`, which limit who may call the
//!   accessors for serialization, cookies and network anonymization keys. The
//!   accessors are open here.
//! - The thread checker of `BackoffEntry`. Its check is commented out in C++.
//! - `CHECK_IS_TEST()` in `MaybeTranslateEmulatedNetworkAddressForTesting`.
//!   There is no test-only check in this crate.
//! - The `DCHECK`s, the `LOG`s, the tracing and the `operator<<` of
//!   `LoadStateWithParam`, which the C++ does not have either.
//!
//! ## Tests not ported
//!
//! - `net/base/backoff_entry_unittest.cc` is ported in full in the
//!   `backoff_entry` module, with the same inputs and expected values.
//! - `net/base/network_isolation_key_unittest.cc` is not ported line by line.
//!   Almost all of its cases make sites from URLs with `GURL` and
//!   `SchemefulSite`, which need the URL parser and the registry of public
//!   suffixes. Those cases are not here. The tests of `network_isolation_key`
//!   cover the empty key, its partitions, its debug and cache strings, its
//!   invariants, its nonce and the copy with a new frame site.
//! - `features.cc` has no unit test in this slice. The tests of `features`
//!   check the default states, the parameter defaults and overrides, the
//!   enum options, the time delta strings and the accessors.
//!
//! ## Differences from the C++
//!
//! - A `CHECK` that aborts in C++ gives `None` here, or an empty value, and the
//!   function says which. `NetworkIsolationKey::new` gives `None` for an empty
//!   nonce. The accessors of a key that is empty give `None` where C++ checks
//!   that the key is not empty. `MaybeTranslateEmulatedNetworkAddressForTesting`
//!   gives the address unchanged for a target network out of range.
//! - `NetworkIsolationKey::create_transient_for_testing` uses the default
//!   `SchemefulSite`, an opaque origin. Each call makes its own nonce, so two
//!   keys differ, as they do in C++.
//! - `ToCacheKeyString` and `ToDebugString` return `String`. The site
//!   serializations are converted with `from_utf8_lossy`. Canonical sites are
//!   ASCII, so the text is the same as in C++.
//! - `NetworkIsolationKey` shares its data with `Rc` instead of `scoped_refptr`,
//!   because the `Origin` in a site is not `Sync`. The empty data is shared per
//!   thread.
//! - `BackoffEntry` reads its time from `Clock` when one is given. Without a
//!   clock it uses the time since the first call in the process, because
//!   `chromium-base` has no `TimeTicks::Now()`. It draws its jitter from
//!   `SystemRandom`.
//! - `NetworkHandle` is an `i64`. The emulation flag is an atomic.
//! - `LoadStateWithParam::param` is a `Vec<u16>`, for the `std::u16string`.
//! - The completion callbacks are `Box<dyn FnOnce(i32)>` and
//!   `Box<dyn FnOnce(i64)>`.
//! - Build flags: the Linux and ChromeOS side is on, and the other systems are
//!   off. `CRONET_BUILD` is off. `ENABLE_DISK_CACHE_SQL_BACKEND` is not in this
//!   tree. It is assumed on, so [`features::DiskCacheBackend::Sql`] exists and
//!   the SQL features are defined.
//! - `base::TaskPriority` is [`features::TaskPriority`], with the three values
//!   that the parameter options use.

pub mod backoff_entry;
pub mod completion_once_callback;
pub mod features;
pub mod idempotency;
pub mod load_states;
pub mod network_handle;
pub mod network_isolation_key;
