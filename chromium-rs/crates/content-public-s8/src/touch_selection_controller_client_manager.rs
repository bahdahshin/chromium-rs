// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/touch_selection_controller_client_manager.h`:
//! the manager of the touch selection clients of a view.
//!
//! The `ui::` and `gfx::` types are in other slices, so they are associated
//! types of the trait.

/// `TouchSelectionControllerClientManager::Observer`.
pub trait TouchSelectionControllerClientManagerObserver {
    /// The manager type that `on_manager_will_destroy` receives.
    type Manager: ?Sized;

    /// `OnManagerWillDestroy`.
    fn on_manager_will_destroy(&self, manager: &Self::Manager);
}

/// `content::TouchSelectionControllerClientManager`.
pub trait TouchSelectionControllerClientManager {
    /// `ui::TouchSelectionControllerClient`.
    type Client: ?Sized;
    /// `ui::TouchSelectionMenuClient`.
    type MenuClient: ?Sized;
    /// `ui::TouchSelectionController`.
    type Controller: ?Sized;
    /// `gfx::SelectionBound`.
    type SelectionBound;
    /// `gfx::Point`.
    type Point;
    /// `TouchSelectionControllerClientManager::Observer`, as a handle to it.
    type Observer: ?Sized;

    /// `DidStopFlinging`.
    fn did_stop_flinging(&self);

    /// `OnSwipeToMoveCursorBegin`.
    fn on_swipe_to_move_cursor_begin(&self);

    /// `OnSwipeToMoveCursorEnd`.
    fn on_swipe_to_move_cursor_end(&self);

    /// `OnClientHitTestRegionUpdated`.
    fn on_client_hit_test_region_updated(&self, client: &Self::Client);

    /// `UpdateClientSelectionBounds`.
    fn update_client_selection_bounds(
        &self,
        start: &Self::SelectionBound,
        end: &Self::SelectionBound,
        client: &Self::Client,
        menu_client: &Self::MenuClient,
    );

    /// `InvalidateClient`.
    fn invalidate_client(&self, client: &Self::Client);

    /// `GetTouchSelectionController`. `None` where the C++ returns a null
    /// pointer, which its callers check for.
    fn get_touch_selection_controller(&self) -> Option<&Self::Controller>;

    /// `AddObserver`.
    fn add_observer(&self, observer: &Self::Observer);

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Self::Observer);

    /// `ShowContextMenu`: does nothing by default.
    fn show_context_menu(&self, _location: &Self::Point) {}
}
