// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `components/sync` in this slice: the
//! engine, the model, the protocol helper, the invalidations service header and
//! the service headers and sources.
//!
//! ## C++ files covered
//!
//! - `components/sync/engine/*.h` and `*.cc` of this slice, in [`engine`]
//! - `components/sync/invalidations/sync_invalidations_service.h`, in
//!   [`invalidations`]
//! - `components/sync/model/*.h` and `*.cc` of this slice, in [`model`]
//! - `components/sync/protocol/data_type_state_helper.*`, in [`protocol`]
//! - `components/sync/service/*.h` and `*.cc` of this slice, in [`service`]
//!
//! ## Not ported
//!
//! - The `LOG`, `DLOG` and `DVLOG` calls, and the `operator<<` streams.
//! - `ModelError` and `SyncerError` have a `ToString` in C++. The Rust names
//!   are `ModelError::to_string_for_log` and [`engine::syncer_error::SyncerError::describe`].
//!   The `SyncerError` text is the same as the C++. The `ModelError` text
//!   writes the location as `file:line`, not as `base::Location::ToString`
//!   does.
//! - Several classes that the headers name are not in any crate of the tree:
//!   `SyncCycleSnapshot`, `StatusController`, `SyncAccessTokenFetcher`,
//!   `ExtensionsActivity`, `DataTypeSyncBridge`, `DataTypeActivationResponse`,
//!   `EntityData`, `SyncService`, `InvalidationsListener`,
//!   `FCMRegistrationTokenObserver` and `InterestedDataTypesHandler`. The port
//!   takes each one as an associated type of the trait that names it, as
//!   `sync-s1` does for the components it does not port. The caller chooses the
//!   type.
//! - `Nigori` is only forward declared in `sync_user_settings.h`. It is not
//!   used by any declaration in the slice, so nothing is ported for it.
//! - The unit tests of the slice: none. The slice lists no `*_unittest.cc` file
//!   for these headers.
//!
//! ## Tests not ported
//!
//! - None of the slice. The slice has no unit tests of its own.
//!
//! ## Differences from the C++
//!
//! - Callbacks are `Box<dyn FnOnce(..)>` for `base::OnceCallback`, and
//!   `Rc<dyn Fn(..)>` for `base::RepeatingCallback`. A null `RepeatingCallback`
//!   is `None`.
//! - Raw non-owning pointers that the C++ keeps are `Rc`, `Weak`, `&` or
//!   `Option` of these, depending on who owns the object. The C++ comment that
//!   says the object must outlive the holder is kept as documentation.
//! - Observers are called through `&self`, because the observer list of
//!   `chromium_base::observers` hands out shared references.
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`] that
//!   the caller passes in. The current time comes from a
//!   [`chromium_base::time::Clock`] that the caller passes in.
//! - `base::FROM_HERE` is the Rust file and line of the call. The text of a
//!   [`model::model_error::ModelError`] therefore names the Rust file.
//! - `SyncMetadataStoreChangeList` reports its first error to the callback at
//!   once, as the C++ code does. Its header comment says the callback runs
//!   during destruction. The code does not do that, so the port follows the
//!   code.
//! - `SyncMetadataStoreChangeList` holds its store as an `Option<&mut S>`. A
//!   `None` store is the C++ null store, and it reports the error in the
//!   constructor.
//! - `DataTypeLocalChangeProcessor::on_model_starting` takes the bridge as a
//!   `Weak` pointer, not as a raw pointer. Raw pointers cannot be dereferenced
//!   without `unsafe`, which the crate forbids.
//! - The Linux and ChromeOS methods of `SyncUserSettings` are all in one trait.
//!   The C++ compiles one of the two sets on each platform.
//! - The `NOTREACHED()` calls of the C++ are `panic!` calls, with a
//!   `# Panics` note.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod engine;
pub mod invalidations;
pub mod model;
pub mod protocol;
pub mod service;
