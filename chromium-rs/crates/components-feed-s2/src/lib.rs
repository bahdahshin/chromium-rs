// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/feed/core/v2/feed_store.{h,cc}`: [`feed_store`].
//! - `components/feed/core/v2/scheduling.{h,cc}`: [`scheduling`].
//! - `components/feed/core/v2/prefs.{h,cc}`: [`prefs`].
//! - `components/feed/core/v2/stream_surface_set.{h,cc}`:
//!   [`stream_surface_set`].
//! - `components/trusted_vault/gpm_pin_recovery_factor.{h,cc}`:
//!   [`gpm_pin_recovery_factor`].
//! - `components/trusted_vault/security_domain_service_client.h`:
//!   [`security_domain_service_client`].
//! - `components/signin/core/browser/dice_response_params.{h,cc}`:
//!   [`dice_response_params`].
//!
//! The unit tests are in the `*_tests.rs` files next to each module. They are
//! compiled only for `cargo test`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `FeedStore::ReadStreamData`, which `feed_store.h` declares. Its definition
//!   is not in `feed_store.cc`, so there is nothing to port.
//! - The C++ test support in `components/feed/core/v2/test/` and the
//!   `leveldb_proto` fake database. Only the parts that
//!   `feed_store_unittest.cc` uses are ported, as private helpers in
//!   [`feed_store_tests`]. The text proto printer is not ported: the tests
//!   compare the stored records with the expected structs instead.
//! - The histogram sample that `DiceResponseParams::SigninInfo::AddAccount`
//!   records through `base::UmaHistogram`. The Rust code takes a
//!   [`chromium_base::metrics::Histograms`] argument instead, so the caller
//!   decides where the sample goes.
//!
//! ## Tests not ported
//!
//! Every test in `feed_store_unittest.cc`, `scheduling_unittest.cc` and
//! `dice_response_params_unittest.cc` is ported. Tests that compare protocol
//! buffer text dumps compare structs instead. No C++ unit test is for the
//! interfaces `gpm_pin_recovery_factor.h` and `security_domain_service_client.h`
//! themselves. `security_domain_service_client_impl_unittest.cc` tests an
//! implementation class, which is not in this crate.
//!
//! ## Differences from the C++
//!
//! - Callbacks are `Box<dyn FnOnce(...)>`. The C++ `base::OnceCallback` and the
//!   `base::BindOnce` binding are not used.
//! - `FeedStore` is a handle around an `Rc` to the store. The database
//!   callbacks hold a `Weak` reference, so a callback that arrives after the
//!   store is dropped does nothing, as `base::WeakPtr` does in C++.
//! - Database keys are `Vec<u8>`. The key filters are `Rc<dyn Fn(&[u8]) -> bool>`.
//! - `SortActions` uses a stable sort.
//! - The client instance ID in `prefs::get_client_instance_id` is an
//!   `UnguessableToken`, which is never zero, where C++ uses `base::Token`.
//! - The `base::flat_set` of keys in `FilterByKey` is a `BTreeSet` in the
//!   Rust code, which gives the same lookups.
//! - [`stream_surface_set::StreamSurfaceSet`] is generic over the renderer
//!   type. Its observers are `Rc<dyn StreamSurfaceSetObserver>` values held by
//!   an `ObserverList`, which keeps them weakly.
//! - [`security_domain_service_client::SecurityDomainServiceClient`] is a trait
//!   with no implementation in this crate.
//! - The `base::Time` and `base::TimeDelta` values use the `chromium_base`
//!   crate. `Time` has no `+=`, so the code writes `x = x + d`.

pub mod dice_response_params;
pub mod feed_store;
pub mod gpm_pin_recovery_factor;
pub mod prefs;
pub mod scheduling;
pub mod security_domain_service_client;
pub mod stream_surface_set;
