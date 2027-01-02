// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these Chromium files:
//!
//! - `chrome/browser/ui/webui/launchpad/launchpad_deadline_formatter.{h,cc}`
//! - `chrome/browser/ui/webui/top_chrome/preload_context.{h,cc}`
//! - `chrome/browser/upgrade_detector/get_installed_version.{h,cc}`
//! - `chrome/browser/usb/usb_blocklist.{h,cc}`
//! - `chrome/browser/user_education/tutorial_identifiers.h`
//! - `chrome/browser/vr/elements/draw_phase.{h,cc}`
//! - `chrome/browser/vr/elements/ui_element_type.{h,cc}`
//! - `chrome/browser/vr/frame_lifecycle.{h,cc}`
//! - `chrome/browser/vr/model/capturing_state_model.h`
//! - `chrome/browser/web_applications/commands/computed_app_size.{h,cc}`
//! - `chrome/browser/web_applications/commands/fetch_manifest_and_update_result.{h,cc}`
//! - `chrome/browser/web_applications/jobs/migration_target_install_job_result.{h,cc}`
//! - `chrome/browser/web_applications/locks/partitioned_lock_id.{h,cc}`
//! - `chrome/browser/web_applications/locks/partitioned_lock.{h,cc}`
//! - `chrome/browser/web_applications/locks/partitioned_lock_holder.{h,cc}`
//! - `chrome/browser/web_applications/locks/partitioned_lock_manager.{h,cc}`
//! - `chrome/browser/web_applications/model/app_installed_by.{h,cc}`
//! - `chrome/browser/web_applications/model/localized_text.{h,cc}`
//! - `chrome/browser/web_applications/policy/web_app_policy_constants.{h,cc}`
//! - `chrome/browser/web_applications/scheduler/apply_pending_manifest_update_result.{h,cc}`
//! - `chrome/browser/web_applications/scheduler/web_app_install_from_migrate_from_field_result.{h,cc}`
//! - `chrome/browser/web_applications/web_app_chromeos_data.{h,cc}`
//!
//! `base::Location` and `FROM_HERE` are in [`location`], because no crate
//! provides them. The tests of `usb_blocklist_unittest.cc`,
//! `launchpad_deadline_formatter_unittest.cc` and
//! `partitioned_lock_manager_unittest.cc` are in the files of their classes.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Logging (`DLOG`, `VLOG`) is not ported. Messages are not written.
//! - `STACK_ALLOCATED()`, `VR_BASE_EXPORT`, `VR_UI_EXPORT` and the other
//!   export macros have no Rust counterpart.
//! - The default argument `base::Time now = base::Time::Now()` of the
//!   launchpad functions is a parameter here: every function takes `now`.
//! - `GetInstalledVersion()` is declared in this slice's header and defined in
//!   `get_installed_version_linux.cc`, which is not in the slice. It is ported
//!   here, because it is short. Its `base::Version` is the type parameter
//!   [`get_installed_version::BaseVersion`], and the `base::GetAppOutput` call is
//!   the trait [`get_installed_version::ProductVersionOutput`].
//! - The WebUSB blocklist singleton is a thread-local: [`usb_blocklist::with_singleton`].
//!   The feature list it reads is passed in.
//! - The move assignment `PartitionedLock::operator=` is
//!   [`partitioned_lock::PartitionedLock::move_assign`]. A moved lock keeps
//!   its lock. The callback that the target held before is discarded without
//!   running, as in the C++. The `DCHECK` that the target holds no lock is a
//!   `debug_assert!`.
//! - `CompareEntry()` is [`usb_blocklist::compare_entry`]. `Entry` also derives
//!   `Ord`, in the same field order.
//! - `CallIfHolderIsAlive()` is `call_if_holder_is_alive` in
//!   `partitioned_lock_manager`. It checks the holder with `Weak::upgrade`.
//! - `LockRequest::LockRequest(type, holder, callback, location)` is
//!   `LockRequest::new`, and `LockRequest()` is its `Default` implementation,
//!   with an empty location.
//! - `PartitionedLockManager::GetQueuedRequests()` returns the identity of each
//!   holder (the address of its state), where the C++ returns the pointers of the
//!   holders.
//! - The `PartitionedLockManager` does not check that it runs on its sequence:
//!   it is not `Send`, so it stays on the thread that created it.
//! - `PreloadContext` is generic over the browser window and the profile types,
//!   because no crate of this slice provides them.
//! - `AppInstalledBy::parse` takes an [`app_installed_by::InstalledBy`], which
//!   stands for the `proto::InstalledBy` message. `chromium-proto` has no module
//!   for `web_app.proto`.
//! - `FormatTaskDeadline()`, `GetNextDeadlineLabelUpdateTime()` and the text of
//!   the dates take a [`launchpad_deadline_formatter::DeadlineLocale`]. Its
//!   English implementation, [`launchpad_deadline_formatter::EnUsDeadlineLocale`],
//!   writes the text that the C++ tests expect. It stands in for ICU.
//! - `base::ToString(Time)` is written as `YYYY-MM-DD HH:MM:SS.uuuuuu UTC`, the
//!   form of `operator<<(std::ostream&, Time)`.
//! - The `operator<<` functions of the enums are `Display` implementations with
//!   the same names.
//!
//! ## Tests not ported
//!
//! None. Every TEST of the three unit test files is ported:
//! `launchpad_deadline_formatter_unittest.cc` (4 tests, in
//! `launchpad_deadline_formatter::tests`), `usb_blocklist_unittest.cc` (5 tests,
//! in `usb_blocklist::tests`), and `partitioned_lock_manager_unittest.cc` (12
//! tests, in `partitioned_lock_manager::tests`). The DST test uses a test-only
//! zone with the United States daylight saving rules in place of
//! `ScopedLibcTimezoneOverride`, because the crate has no time zone database.
//!
//! ## Differences from the C++
//!
//! - The three-line license header, the `#ifndef` guards and the `#include`s are
//!   not ported.
//! - The deadline label text comes from the locale, not from `l10n_util`: the
//!   strings are not in the `IDS_` resources.
//! - Enum values keep their numbers where the C++ has them. `UpdatePhase::kClean`
//!   is the constant [`frame_lifecycle::UpdatePhase::CLEAN`].
//! - `PartitionedLockManager` runs its callbacks on a [`chromium_base::task::TaskQueue`]
//!   that it is given. A callback whose manager is destroyed does nothing.
//! - `PartitionedLockHolder::release()` invalidates its weak references before it
//!   releases its locks. A lock that is released then cannot grant a request to
//!   the holder that releases it.
//! - A `PartitionedLockRequest` field is called `lock_type`, as `type` is a keyword.
//! - `AppInstalledBy::parse` returns `None` for a null time, as its comment says.
//! - `PartitionedLockId::key` and the requesting URL of `InstalledBy` keep their
//!   bytes. `LocalizedText` keeps UTF-16 code units in a `Vec<u16>`, so that
//!   unpaired surrogates are not lost; the debug value replaces them.

pub mod app_installed_by;
pub mod apply_pending_manifest_update_result;
pub mod capturing_state_model;
pub mod computed_app_size;
pub mod draw_phase;
pub mod fetch_manifest_and_update_result;
pub mod frame_lifecycle;
pub mod get_installed_version;
pub mod launchpad_deadline_formatter;
pub mod localized_text;
pub mod location;
pub mod migration_target_install_job_result;
pub mod partitioned_lock;
pub mod partitioned_lock_holder;
pub mod partitioned_lock_id;
pub mod partitioned_lock_manager;
pub mod preload_context;
pub mod tutorial_identifiers;
pub mod ui_element_type;
pub mod usb_blocklist;
pub mod web_app_chromeos_data;
pub mod web_app_install_from_migrate_from_field_result;
pub mod web_app_policy_constants;
