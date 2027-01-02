// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of `components/user_education`, `components/feedback`,
//! `components/translate`, `components/local_state`, `components/gcm_driver`,
//! `components/permissions`, `components/stream_transport`, `components/actor`
//! and the autofill payments UI headers that are in the slice
//! `components-user-education-s3`. The C++ files are listed in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Other systems
//!
//! These methods exist only on other systems, so they are not ported for Linux
//! and ChromeOS. They are the iOS-only `CardUnmaskPromptController::GetNavigationTitle`
//! and the Android-only methods of `CardUnmaskPromptController` (`GetCardIcon`,
//! `GetCardName`, `GetCardLastFourDigits`, `GetCardExpiration`,
//! `GetCardArtUrl`, `GetGooglePayImageRid`, `ShouldOfferWebauthn`,
//! `GetWebauthnOfferStartState`, `GetCvcImageAnnouncement`).
//!
//! ## Tests
//!
//! Every test of the eight C++ unit test files is ported, in the unit test module
//! of its Rust file. Two of them use a stand-in for a class that is not ported:
//!
//! - `permission_prompt_observer_unittest.cc`:
//!   `PermissionPromptObserverTest.EmbeddedPermissionPromptFlowModelScopeIsIdempotentAndReleasedOnDestroy`
//!   is ported against `FlowModelScope` in `permission_prompt_observer_unittest.rs`.
//!   That stand-in mirrors only the scope member and `EnsurePromptShowingScope()`
//!   of `EmbeddedPermissionPromptFlowModel`, declared in
//!   `components/permissions/embedded_permission_prompt_flow_model.h`. The rest of
//!   that class (`embedded_permission_prompt_flow_model.cc`, 347 lines) is not
//!   ported.
//! - `anchor_element_provider_unittest.cc`:
//!   `AnchorElementProviderTest.AnchorElementProviderCommonRetrievesSingleElement`
//!   is ported with `FakeElement`, which is shown through the framework delegate of
//!   the element tracker.
//!
//! ## Differences from the C++
//!
//! - Typed data is kept as `Rc<RefCell<dyn TypedDataBase>>`. Lookups return
//!   `Ref` or `RefMut` guards. The unowned collection keeps `Rc` clones of the
//!   data, so the data lives as long as the collection that holds it.
//! - `ScopedTypedData` is test-only. Its value is restored by an explicit `end`
//!   call, not by `Drop`, because a `Drop` would need to hold the collection
//!   borrow.
//! - `PermissionPromptObserver` holds its observers as `Rc<RefCell<dyn Observer>>`
//!   and compares them with `Rc::ptr_eq`. An observer removed during a
//!   notification is not notified, and one added during it is, as with the
//!   default policy of the C++ `ObserverList`. A `PromptShowingScope` holds a `Weak`
//!   reference and ends when it is dropped or when `run_and_reset` is called.
//! - `local_state_utils` has its own pretty JSON writer, because `chromium-base`
//!   only writes compact JSON. It also takes the preferences as a list of
//!   `PreferenceValueAndStore`, so that the tests do not need a pref service fixture.
//! - `GcmDelayedTaskController` uses `std::time::Instant` and a `VecDeque`.
//! - `TransportMessageObserver` uses associated types for the downstream and
//!   upstream messages, because the browser actuator protos are in no crate.
//! - `TransportService` uses associated types for the channel, the session, the
//!   recorders and the message. Session IDs are `&[u8]`.
//! - `ActorInternalsHandler` takes the Mojo page as a generic `Page` trait, and
//!   the delegate as `&mut dyn Delegate`.
//! - `KeyValueTable` keys are `Vec<u8>`, because SQLite TEXT keys are bytes here.
//!   The tests run on a scripted database that understands only the SQL of the
//!   table, so that `GetAllDataFailsWithoutTable` can fail on a missing table.
//! - `AutofillProgressDialogController::get_weak_ptr` is a provided method with
//!   the receiver `&Rc<Self>` and `where Self: Sized`, so existing implementations
//!   keep compiling.
//! - `translate_metrics` converts times in milliseconds to whole milliseconds
//!   through microseconds, as the C++ does.

pub mod actor_internals_handler;
pub mod anchor_element_provider;
pub mod autofill_image_fetcher_base;
pub mod autofill_progress_dialog_controller;
pub mod card_unmask_prompt_controller;
pub mod feature_promo_precondition;
pub mod feedback_features;
pub mod gcm_delayed_task_controller;
pub mod gcm_internals_constants;
pub mod key_value_table;
pub mod local_state_utils;
pub mod page_stability_metrics_common;
pub mod permission_prompt_observer;
pub mod pii_types;
pub mod redaction_tool_metrics_recorder;
pub mod translate_metrics;
pub mod transport_message_observer;
pub mod transport_service;
pub mod typed_data;
pub mod typed_data_collection;
