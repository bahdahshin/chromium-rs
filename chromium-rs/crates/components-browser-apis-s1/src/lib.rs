// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of the `components/browser_apis` slice.
//!
//! The crate covers these C++ files:
//!
//! - `components/browser_apis/bookmarks/bookmark_event_translator.{h,cc}`
//! - `components/browser_apis/bookmarks/bookmark_uuid_mapper.{h,cc}`
//! - `components/browser_apis/bookmarks/bookmarks_view.h`
//! - `components/browser_apis/tab_strip/tab_strip_service.h`
//! - `components/browser_apis/tab_strip/types/split_tab_visual_data_mojom_traits.{h,cc}`
//! - `components/browser_apis/tab_strip/utilities/event_filters.{h,cc}`
//! - `components/browser_apis/ui_controllers/bookmark_bar/adapters/action_adapter.h`
//! - `components/device_reauth/device_authenticator_common.{h,cc}`
//! - `components/device_signals/core/browser/user_delegate.h`
//! - `components/device_signals/core/common/platform_wrapper.{h,cc}`
//! - `components/drive/chromeos/search_metadata.{h,cc}`
//! - `components/facilitated_payments/core/validation/payment_link_validator.{h,cc}`
//! - `components/gcm_driver/gcm_app_handler.{h,cc}`
//! - `components/gcm_driver/gcm_registration_manager.h`
//! - `components/history/core/browser/top_sites.{h,cc}`
//! - `components/login_detection/login_detection_util.{h,cc}`
//! - `components/notebooks/public/features.{h,cc}`
//! - `components/notebooks/public/notebooks_network_service.{h,cc}`
//! - `components/omnibox/browser/location_bar_model.{h,cc}`
//! - `components/webauthn/core/browser/cmtg_device_key_provider.h`
//! - `components/webauthn/core/browser/device_authorization/device_authorization_types.h`
//! - `device/vr/util/fps_meter.{h,cc}`
//! - `device/vr/util/transform_utils.{h,cc}`
//!
//! The unit tests of the slice are in the `#[cfg(test)]` modules, next to the
//! code they test.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The bodies that need `BookmarkModel`, `BookmarkClient` and the default
//!   bookmarks view of `components/bookmarks`. No crate has them, so the
//!   bookmark event translator works on the [`bookmarks_view::BookmarksView`]
//!   trait, and no Rust type implements that trait in this crate.
//! - The implementations of the interfaces. [`tab_strip_service::TabStripService`],
//!   [`action_adapter::ActionAdapter`], [`gcm_app_handler::GcmAppHandler`],
//!   [`gcm_registration_manager::GcmRegistrationManager`],
//!   [`top_sites::TopSites`], [`notebooks_network_service::NotebooksNetworkService`],
//!   [`location_bar_model::LocationBarModel`], [`cmtg_device_key_provider::CmtgDeviceKeyProvider`],
//!   and [`user_delegate::UserDelegate`] are ported as traits. Their C++ owners
//!   live in other components, so this crate has no implementation of them.
//! - `device_authorization_types.h` names protobuf messages from the sync
//!   service, which no crate has. The port is generic over those messages.
//! - The code that is compiled only on ChromeOS, Android, Windows or Apple
//!   platforms. The ChromeOS and Android methods of the user delegate are in
//!   [`user_delegate::ChromeOsUserDelegate`] and [`user_delegate::AndroidUserDelegate`].
//!
//! ## Tests not ported
//!
//! `components/browser_apis/bookmarks/bookmark_event_translator_unittest.cc`
//! has 15 `TEST_F`s. None is ported, because each one builds a real
//! `bookmarks::BookmarkModel` with `bookmarks::TestBookmarkClient`, and the
//! fixture uses `DefaultBookmarksView`. The implementation file
//! `components/bookmarks/browser/bookmark_model.cc` (1889 lines) is in no slice,
//! and neither are `components/bookmarks/test/test_bookmark_client.cc` or
//! `components/browser_apis/bookmarks/testing/default_bookmarks_view.cc`, which
//! is the view that turns model changes into events. No Rust test covers the
//! event translation end to end. The 15 names are:
//!
//! - `DefaultBookmarksViewEventTest.AddBookmark`
//! - `DefaultBookmarksViewEventTest.RemoveBookmark`
//! - `DefaultBookmarksViewEventTest.MoveBookmark`
//! - `DefaultBookmarksViewEventTest.ChangeBookmark`
//! - `DefaultBookmarksViewEventTest.ReorderChildren`
//! - `DefaultBookmarksViewEventTest.ReorderNestedFolderChildren`
//! - `DefaultBookmarksViewEventTest.ReorderAfterMoveBetweenFolders`
//! - `DefaultBookmarksViewEventTest.ReorderAfterSameParentMove`
//! - `DefaultBookmarksViewEventTest.ReorderDuringExtensiveChanges`
//! - `DefaultBookmarksViewEventTest.RemoveAllUserBookmarks`
//! - `DefaultBookmarksViewEventTest.RestoreRemovedFolderDoesNotDuplicateChildrenInFolderAddedEvent`
//! - `DefaultBookmarksViewEventTest.ConvertNodeAndFolderIncludeDescendants`
//! - `DefaultBookmarksViewEventAccountTest.RemoveAllUserBookmarksIncludesAccountFolders`
//! - `DefaultBookmarksViewEventAccountTest.SharedNativeUuidsGetDistinctStableApiUuids`
//! - `DefaultBookmarksViewEventAccountTest.ReorderAfterCrossStorageFolderMoveWithUuidReassignment`
//!
//! The other C++ unit tests of the slice are ported: `bookmark_uuid_mapper_unittest.cc`
//! (14), `event_filters_unittest.cc` (1), `device_authenticator_common_unittest.cc` (2),
//! `payment_link_validator_unittest.cc` (6), and `fps_meter_unittest.cc` (3).
//!
//! ## Differences from the C++
//!
//! - Mojo and generated types have no Rust form in any crate. The mojom
//!   messages are plain data in [`bookmarks_api_mojom`] and
//!   [`split_tab_visual_data_mojom_traits`], and the tab strip union is a trait
//!   in [`event_filters`].
//! - Raw pointers and `WeakPtr`s are `Rc`, `Weak` and ids. The parent of a
//!   bookmark is passed as an argument instead of being read through a pointer.
//! - Histograms go through [`device_authenticator_common::HistogramSink`], and
//!   the platform command runner of [`platform_wrapper`] uses `std::process`
//!   instead of `base::GetAppOutput`.
//! - Features are read from an explicit `FeatureList` value, not from a global.
//! - `base::Location` is a small struct, [`bookmarks_view::Location`].
//! - The colors of `SkColor` are `u32` in `third_party_api`.

pub mod action_adapter;
pub mod bookmark_event_translator;
pub mod bookmark_uuid_mapper;
pub mod bookmarks_api_mojom;
pub mod bookmarks_view;
pub mod cmtg_device_key_provider;
pub mod device_authenticator_common;
pub mod device_authorization_types;
pub mod event_filters;
pub mod features;
pub mod fps_meter;
pub mod gcm_app_handler;
pub mod gcm_registration_manager;
pub mod location_bar_model;
pub mod login_detection_util;
pub mod notebooks_network_service;
pub mod payment_link_validator;
pub mod platform_wrapper;
pub mod search_metadata;
pub mod split_tab_visual_data_mojom_traits;
pub mod tab_strip_service;
pub mod top_sites;
pub mod transform_utils;
pub mod user_delegate;
