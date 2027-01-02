// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync_sessions/session_sync_service.{h,cc}`.
//!
//! `SessionSyncService` is the keyed service of session sync (tab sync). The
//! history UI reads the tabs of other devices through it, and it uploads the
//! local tabs for other devices to see.
//!
//! The C++ class has an empty constructor and destructor, and no state, so
//! the port is the trait alone. The types of the interface that are not
//! ported yet are associated types: [`SessionSyncService::GlobalIdMapper`]
//! (`syncer::GlobalIdMapper`) and [`SessionSyncService::OpenTabsUiDelegate`]
//! (`sync_sessions::OpenTabsUIDelegate`). The C++ data type controller
//! delegate is the bound of [`SessionSyncService::ControllerDelegate`].

use std::cell::RefCell;
use std::rc::Weak;

use chromium_base::observers::Subscription;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;

/// `SessionSyncService`: the keyed service of session sync.
///
/// Methods take `&self`, except `get_open_tabs_ui_delegate`, which takes
/// `&mut self`, as the C++ method is not `const`. The other methods are not
/// `const` in C++ either, but they take `&self` here.
pub trait SessionSyncService: KeyedService {
    /// `syncer::GlobalIdMapper`. Not ported yet.
    type GlobalIdMapper: ?Sized;

    /// `OpenTabsUIDelegate`. Not ported yet.
    type OpenTabsUiDelegate: ?Sized;

    /// `syncer::DataTypeControllerDelegate`, which the service owns.
    type ControllerDelegate: DataTypeControllerDelegate + ?Sized;

    /// `GetGlobalIdMapper`. C++ returns a raw pointer, so this returns `None`
    /// where the C++ returns `nullptr`.
    fn get_global_id_mapper(&self) -> Option<&Self::GlobalIdMapper>;

    /// `GetOpenTabsUIDelegate`: the active delegate. Returns `None` when
    /// `UserSelectableType::kTabs` is not enabled, or when sync is not running.
    fn get_open_tabs_ui_delegate(&mut self) -> Option<&mut Self::OpenTabsUiDelegate>;

    /// `SubscribeToForeignSessionsChanged`: `cb` runs when the foreign sessions
    /// change, until the returned subscription is dropped.
    fn subscribe_to_foreign_sessions_changed(&self, cb: Box<dyn Fn()>) -> Subscription;

    /// `GetControllerDelegate`: a weak pointer to the controller delegate.
    fn get_controller_delegate(&self) -> Weak<RefCell<Self::ControllerDelegate>>;
}
