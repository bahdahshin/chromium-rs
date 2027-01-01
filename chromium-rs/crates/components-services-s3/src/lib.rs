// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of parts of Chromium's `components/services/app_service`,
//! `components/services/storage` and `storage/browser/quota`, with the
//! service worker disk cache and the background fetch job details.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/services/app_service/public/cpp/app_service_registry.{h,cc}`: [`app_service_registry`].
//! - `components/services/app_service/public/cpp/icon_info.{h,cc}`: [`icon_info`].
//! - `components/services/app_service/public/cpp/icon_types.{h,cc}`: [`icon_types`].
//! - `components/services/app_service/public/cpp/icon_loader.{h,cc}`: [`icon_loader`].
//! - `components/services/app_service/public/cpp/menu.{h,cc}`: [`menu`].
//! - `components/services/app_service/public/cpp/package_id.{h,cc}`: [`package_id`].
//! - `components/services/app_service/public/cpp/permission.{h,cc}`: [`permission`].
//! - `components/services/app_service/public/cpp/preferred_app.{h,cc}`: [`preferred_app`].
//! - `components/services/app_service/public/cpp/run_on_os_login_types.{h,cc}`: [`run_on_os_login_types`].
//! - `components/services/font/fontconfig_matching.{h,cc}`: [`fontconfig_matching`].
//! - `components/services/storage/public/cpp/constants.{h,cc}`: [`storage_constants`].
//! - `components/services/storage/public/cpp/inactivity_timer.{h,cc}`: [`inactivity_timer`].
//! - `components/services/storage/public/cpp/quota_client_callback_wrapper.{h,cc}`: [`quota_client_callback_wrapper`].
//! - `components/services/storage/service_worker/service_worker_disk_cache.{h,cc}`: [`service_worker_disk_cache`].
//! - `components/persistent_cache/pending_backend.{h,cc}`: [`pending_backend`].
//! - `components/background_fetch/job_details.{h,cc}`: [`job_details`].
//!
//! ## Not ported
//!
//! - `components/services/storage/public/cpp/constants.h`,
//!   `kMediaLicenseDatabaseFileName`: declared, but defined in no file of the
//!   tree, so it has no value to port. The other constants are in
//!   [`storage_constants`](storage_constants). `PORTED.tsv` marks this row as
//!   missing.
//! - Thread and sequence checks (`SEQUENCE_CHECKER`, `THREAD_CHECKER`) in the
//!   timer, the quota wrapper and the disk cache. The Rust types are
//!   single-threaded (`Rc`, `RefCell`), so the check is not needed here.
//! - `friend` declarations. They only gave test code access to private state,
//!   and the tests here live in the same module.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` and `TEST_F` of the six unit test files has a Rust test
//! with the same behavior:
//!
//! - `icon_types_unittest.cc`: 4 tests, in [`icon_types`](icon_types).
//! - `package_id_unittest.cc`: 12 tests, in [`package_id`](package_id).
//! - `permission_unittest.cc`: 2 tests, in [`permission`](permission).
//! - `run_on_os_login_types_unittest.cc`: 1 test, in
//!   [`run_on_os_login_types`](run_on_os_login_types).
//! - `inactivity_timer_unittest.cc`: 5 tests, in
//!   [`inactivity_timer`](inactivity_timer).
//! - `service_worker_disk_cache_unittest.cc`: 4 tests, in
//!   [`service_worker_disk_cache`](service_worker_disk_cache). They run
//!   against a fake `DiskCacheEnv` defined in that module, because no disk
//!   backend is implemented in this tree.
//!
//! ## Differences from the C++
//!
//! - Callbacks are `Box<dyn FnOnce(..)>`, or `Rc<dyn Fn()>` when they run more
//!   than once. Shared objects are `Rc` with `Weak` back references.
//! - `DCHECK` becomes `debug_assert!`. `CHECK` becomes `assert!`, and the
//!   function documents it in a `# Panics` section. Nothing panics on caller
//!   data apart from those checks.
//! - FontConfig is not linked. [`fontconfig_matching`](fontconfig_matching)
//!   takes a `FontConfigApi` trait, and the FC constants are the
//!   `FontConfigParameter` enum.
//! - The disk cache environment (task runner, clock, backend creator) is
//!   passed to the constructor. C++ reaches it through globals.
//! - The inactivity timer posts to a `TaskQueue`. Dropping it cancels the
//!   pending task.
//! - `AppServiceRegistry::get()` is the C++ `AppServiceRegistry::Get()`. The
//!   instance is kept per thread, while the C++ keeps it per process. It
//!   returns an [`AppServiceRegistryHandle`](app_service_registry::AppServiceRegistryHandle),
//!   which refers to the entries of the registry, not to the registry itself.
//!   `AppServiceRegistry::new()` and `Default` need `S: 'static`, because the
//!   instance is type-erased in the thread-local slot. The C++ constructor
//!   registers `this` with no such bound.
//! - `PendingBackend::new` is public here. The C++ constructor
//!   `PendingBackend(PendingFileSet)` is private, and only its friends can call
//!   it.
//! - `RunOnOsLogin::default()` is `Unknown` and `false`. The C++ fields are
//!   uninitialized until set.
//! - `base::ByteSize` is a plain byte count (`u64`). `get_total_bytes()`
//!   returns `u64::MAX` where the C++ returns `-1`.
//! - `AccountId` has no `Ord`, so the registry keeps a `Vec` of
//!   `(AccountId, Weak<S>)` pairs instead of a `std::map`.
//! - `PackageId::from_string` returns `Option`. The C++ returns an empty
//!   optional on a bad string.

pub mod app_service_registry;
pub mod fontconfig_matching;
pub mod icon_info;
pub mod icon_loader;
pub mod icon_types;
pub mod inactivity_timer;
pub mod job_details;
pub mod menu;
pub mod package_id;
pub mod pending_backend;
pub mod permission;
pub mod preferred_app;
pub mod quota_client_callback_wrapper;
pub mod run_on_os_login_types;
pub mod service_worker_disk_cache;
pub mod storage_constants;
