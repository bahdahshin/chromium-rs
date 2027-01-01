// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `chrome/browser` (slice 42).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `chrome/browser/finds/core/finds_metrics.{h,cc}`: [`finds_metrics`]
//! - `chrome/browser/ash/login/local_build_stamp.{h,cc}`: [`local_build_stamp`]
//! - `chrome/browser/ash/smb_client/smb_service_helper.{h,cc}`: [`smb_service_helper`]
//! - `chrome/browser/ash/locale/startup_settings_cache.{h,cc}`: [`startup_settings_cache`]
//! - `chrome/browser/ash/policy/handlers/device_name_policy_handler_name_generator.{h,cc}`:
//!   [`device_name_policy_handler_name_generator`]
//! - `chrome/browser/ash/guest_os/infra/cached_callback.h`: [`cached_callback`]
//! - `chrome/browser/ash/input_method/editor_config_factory.{h,cc}`: [`editor_config_factory`]
//! - `chrome/browser/ash/input_method/editor_event_proxy.{h,cc}`: [`editor_event_proxy`]
//! - `chrome/browser/ash/platform_keys/key_permissions/key_permissions_service.{h,cc}`:
//!   [`key_permissions_service`]
//! - `chrome/browser/contextual_tasks/contextual_tasks_ui_service_delegate.h`:
//!   [`contextual_tasks_ui_service_delegate`]
//! - `chrome/browser/context_hub/auto_todos/auto_todos_store.h`: [`auto_todos_store`]
//! - `chrome/browser/context_hub/auto_todos/in_memory_auto_todos_store.{h,cc}`:
//!   [`in_memory_auto_todos_store`], with [`lru_cache`] for `base::LRUCache`
//! - `chrome/browser/context_hub/memory_bank/database_memory_bank.{h,cc}`:
//!   [`database_memory_bank`]
//! - `chrome/browser/ash/printing/history/print_job_history_cleaner.{h,cc}`:
//!   [`print_job_history_cleaner`]
//! - `chrome/browser/ash/login/oobe_quick_start/connectivity/fast_pair_advertiser.{h,cc}`:
//!   [`fast_pair_advertiser`]
//! - `chrome/browser/ash/floating_sso/floating_sso_sync_bridge.{h,cc}`:
//!   [`floating_sso_sync_bridge`]
//!
//! ## Not ported
//!
//! Every file of this slice is ported.
//!
//! ## Tests not ported
//!
//! No test is left out. The test cases of `floating_sso_sync_bridge_unittest.cc`
//! are in the tests of [`floating_sso_sync_bridge`], and those of
//! `fast_pair_advertiser_unittest.cc` are in the tests of [`fast_pair_advertiser`].
//!
//! ## Differences from the C++
//!
//! - The histograms are not global. `finds_metrics` records to a
//!   [`chromium_base::metrics::Histograms`] that the caller passes in.
//! - `local_build_stamp` finds the binary with `std::env::current_exe`. Its
//!   link time is the modification time of that file. The unit test for the
//!   formatted date uses the time in seconds rather than a date string.
//! - `smb_service_helper` returns `None` where the C++ returns `false`. It
//!   returns the user name and the workgroup together, and the plain-name
//!   case has no workgroup. Several C++ tests of one parser are ported as one
//!   Rust test with the same inputs and expected values.
//! - `startup_settings_cache` takes the user data directory as a parameter.
//!   A cached value that is not a dictionary reads as the empty string.
//! - `device_name_policy_handler_name_generator::format_hostname` returns
//!   `None` where the C++ returns an empty string.
//! - `cached_callback` hands out `Rc<T>` where the C++ hands out `T*`, and
//!   `invalidate` returns `Rc<T>` where the C++ returns a `unique_ptr<T>`. The
//!   builder runs on the calling thread, and the test that waits for a thread
//!   pool builds with a callback that the test runs later. The cache is not
//!   `Send`.
//! - `cached_callback` runs the queued callbacks from the last queued to the
//!   first, as the C++ does. A callback that is queued while another one runs
//!   is then dropped without running, as the C++ pops the last entry after the
//!   callback returns.
//! - `editor_config_factory` takes the locale as its tag string, and the orca
//!   mojom types are written in this crate, as no crate has them.
//! - `editor_event_proxy` and `key_permissions_service` take the context type
//!   and the platform keys status as parameters or associated types, because
//!   the mojom and the keyed service are not in any crate.
//! - `editor_event_proxy` holds a plain `Remote`. `chromium_mojom::bindings` has
//!   no associated interfaces, so the C++ `AssociatedRemote` is not modelled:
//!   its messages are not ordered with those of the pipe that owns it.
//! - `floating_sso_sync_bridge` takes its cookie conversion dependencies, and a
//!   clock for the `now` of the conversions, in a [`floating_sso_sync_bridge::CookieConversionEnv`]. The
//!   store is the `UnderlyingDataTypeStore` trait, and the tests use a store
//!   whose callbacks wait until the test runs them. The test helpers of
//!   `cookie_sync_test_util` are copied into the tests.
//! - `fast_pair_advertiser` takes the Bluetooth adapter and advertisement as
//!   traits whose methods take `&self`, so that the advertiser can share the
//!   advertisement. The device type is a parameter, and its enum is the one of
//!   `chromeos-printing-s1`; `chromeos::GetDeviceType` reads it from the command
//!   line, which the caller does here. The test for the model IDs is one Rust
//!   test for the five cases. The C++ `base::WeakPtr` callbacks are `Weak`
//!   references.
//! - `contextual_tasks_ui_service_delegate` takes the browser, navigation and
//!   web contents types as associated types.
//! - `base::LRUCache` is [`lru_cache::LruCache`], a deque with a linear search.
//!   It has the same order and the same eviction as the C++ class.
//! - `base::Time::Now()` is a [`chromium_base::time::Clock`] that the caller
//!   passes in: to [`in_memory_auto_todos_store::InMemoryAutoTodosStore::new`],
//!   [`database_memory_bank::DatabaseMemoryBank::new`] and
//!   [`print_job_history_cleaner::PrintJobHistoryCleaner::new`]. The feature
//!   parameter of the TTL is read from the [`chromium_base::feature::FeatureList`]
//!   that the caller passes in, once, in the constructor.
//! - `auto_todos_store` callbacks are `Box<dyn FnOnce>`. The C++ null callbacks
//!   cannot occur, so the `if (callback)` checks are not needed.
//! - `database_memory_bank` borrows the backend through a `RefCell`. A backend
//!   callback runs while that borrow is held, so an observer that calls the bank
//!   from such a callback panics. The observers of this crate do not do that.
//! - `print_job_history_cleaner` posts the results of the database callbacks to
//!   the [`chromium_base::task::TaskQueue`] that it is given, so that the
//!   database is not borrowed when the cleaner uses it again. The C++ callbacks
//!   run at the same point in the sequence.
//! - The tests of `print_job_history_cleaner` register the expiration pref
//!   with the default of 90 days, as `PrintJobHistoryService::RegisterProfilePrefs`
//!   does, and they use an in-memory user pref store that is a copy of
//!   `MemoryPrefStore` of `components-prefs-s2`, which is private there.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod auto_todos_store;
pub mod cached_callback;
pub mod contextual_tasks_ui_service_delegate;
pub mod database_memory_bank;
pub mod device_name_policy_handler_name_generator;
pub mod editor_config_factory;
pub mod editor_event_proxy;
pub mod fast_pair_advertiser;
pub mod finds_metrics;
pub mod floating_sso_sync_bridge;
pub mod in_memory_auto_todos_store;
pub mod key_permissions_service;
pub mod local_build_stamp;
pub mod lru_cache;
pub mod print_job_history_cleaner;
pub mod smb_service_helper;
pub mod startup_settings_cache;
