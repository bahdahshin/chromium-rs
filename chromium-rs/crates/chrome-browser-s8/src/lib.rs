// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `chrome/browser`: the sync file system,
//! the TTC audio envelope, and the UI files for the browser window, the
//! autofill bubbles, the element identifiers, the Safety Hub and the side panel.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `chrome/browser/sync_file_system/drive_backend/metadata_database_index_interface.h`,
//!   in [`sync_file_system::drive_backend::metadata_database_index_interface`].
//! - `chrome/browser/sync_file_system/drive_backend/tracker_id_set.{h,cc}`, in
//!   [`sync_file_system::drive_backend::tracker_id_set`].
//! - `chrome/browser/sync_file_system/sync_status_code.{h,cc}`, in
//!   [`sync_file_system::sync_status_code`].
//! - `chrome/browser/sync_file_system/task_logger.{h,cc}`, in
//!   [`sync_file_system::task_logger`].
//! - `chrome/browser/ttc/app/public/audio_envelope.{h,cc}`, in
//!   [`ttc::app::public::audio_envelope`].
//! - `chrome/browser/ui/autofill/autofill_bubble_handler.{h,cc}`, in
//!   [`ui::autofill::autofill_bubble_handler`].
//! - `chrome/browser/ui/browser_element_identifiers.{h,cc}`, in
//!   [`ui::browser_element_identifiers`].
//! - `chrome/browser/ui/browser_window/public/browser_window_interface.h`, in
//!   [`ui::browser_window::public::browser_window_interface`].
//! - `chrome/browser/ui/safety_hub/safety_hub_constants.{h,cc}`, in
//!   [`ui::safety_hub::safety_hub_constants`].
//! - `chrome/browser/ui/side_panel/side_panel_enums.h`, in
//!   [`ui::side_panel::side_panel_enums`].
//!
//! ## Not ported
//!
//! - `chrome/browser/ui/browser_window/public/browser_window_interface.h`: the
//!   Android-only `TYPE_CUSTOM_TAB` is left out.
//! - `chrome/browser/ui/safety_hub/safety_hub_constants.h`: the Android-only key
//!   `kSafetyHubCompromiedPasswordOriginsCount`.
//! - `chrome/browser/ui/side_panel/side_panel_enums.h`: the Android-only
//!   `kWindowResized` values of `SidePanelOpenTrigger` and
//!   `SidePanelEntryHideReason`.
//! - `chrome/browser/ui/browser_window/public/browser_window_interface.h`: the
//!   `base::PassKey` argument of `SetIsTabModalPopup`, which is not modelled.
//!   The other files of this crate leave `PassKey` arguments out in the same way.
//! - `chrome/browser/sync_file_system/drive_backend/metadata_database_index_interface.h`:
//!   the types `FileMetadata` and `FileTracker` are messages of
//!   `metadata_database.proto`, which no crate has. They are associated types
//!   of the trait, and `TrackerIDSet::insert` takes the trait `FileTrackerInfo`.
//!
//! ## Tests not ported
//!
//! No unit test file of the source tree is named for these files. Three test
//! files of the same folder test classes of these files through other classes,
//! and they are not ported here. `metadata_database_index_unittest.cc` (3
//! tests) and `metadata_database_index_on_disk_unittest.cc` (12 tests) test
//! `MetadataDatabaseIndex`, whose implementation `metadata_database_index.cc` is
//! in no slice. `browser_window_interface_iterator_browsertest.cc` (7 browser
//! tests, Linux only) tests the iterator of
//! `browser_window/internal/browser_window_interface_iterator.cc`, which is in
//! no slice. The tests in this crate were written from the C++ code of each
//! file. The Android-only code has no tests here.
//!
//! ## Differences from the C++
//!
//! - `sync_status_code`: `SyncStatusCode` and `FileErrorCode` keep any `i32`,
//!   because the C++ conversions return unknown values unchanged. Their
//!   `FILE_ERROR_MAX` case is a panic, as `NOTREACHED()` is.
//! - `tracker_id_set`: the set is a `BTreeSet`, in the order of `std::set`.
//!   Each CHECK is an `assert!`.
//! - `task_logger`: the logs are `Rc<TaskLog>` in a `VecDeque`. The weak pointer
//!   is `WeakTaskLogger`, which gives the logger back with `upgrade`. Observers
//!   are held weakly and are called after the borrow of the log list has
//!   ended, so an observer may read the log. `record_log` takes an
//!   `Option<TaskLog>`, and `None` is a null `unique_ptr`.
//! - `audio_envelope`: the slices are taken with `chunks`, which gives the same
//!   20 ms slices as the C++ loop. Sums and products of sample counts and
//!   sample times use wrapping arithmetic.
//! - `metadata_database_index_interface`: each `GetFileMetadata` and
//!   `GetFileTracker` returns an `Option` of a copy. The C++ returns a `bool`
//!   and copies into an out parameter that may be null.
//! - `browser_window_interface`: the static `FromSessionID` is the free function
//!   `from_session_id`. It takes the windows from the caller, in order of
//!   activation, because the C++ iterator that walks them is not in this slice.
//! - `browser_window_interface`: the C++ `const` and non-`const` overloads are
//!   separate methods, with a `_mut` suffix for the non-`const` one. The
//!   callbacks are `Rc<dyn Fn(&Self)>`, and the returned `base::CallbackListSubscription`
//!   is `chromium_base::observers::Subscription`. The C++ `BrowserWindowInterface*`
//!   arguments of the callbacks are `&Self`. The `PageNavigator` base is a
//!   supertrait. The other classes are associated types.
//! - `autofill_bubble_handler`: `DEFINE_USER_DATA` is `AutofillBubbleHandlerUserData`,
//!   a type-erased holder. Its `get` is the C++ `Get`, and its `with` gives the
//!   handler back as its concrete type, or `None` when it is of another type.
//! - `autofill_bubble_handler`: each `Show...` method returns
//!   `Option<Self::Bubble>`, where the implementation chooses the handle type.
//!   A `unique_ptr` argument is a `Box`.
//! - `browser_element_identifiers`: each identifier is a
//!   `unique_identifier_value!` constant. Its name is the C++ name in upper
//!   snake case, without the `k`. `DEFINE_CUSTOM_ELEMENT_EVENT_TYPE` entries are
//!   `CustomElementEventType` constants.
//! - `safety_hub_constants`: the string keys are `&str` constants. The enums are
//!   `#[repr(i32)]` with the C++ values, and `kMaxValue` is `MAX_VALUE`.
//! - `side_panel_enums`: `SidePanelTypes` is a `BTreeSet<SidePanelType>`, in
//!   place of `base::EnumSet`.

pub mod sync_file_system;
pub mod ttc;
pub mod ui;
