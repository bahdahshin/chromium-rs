// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/tabs/dragging/tab_drag_target.h`.
//!
//! The header is an interface only. The types that it names belong to the
//! views layer, which is not in this tree, so they are associated types here.
//! `TabDragContext` is a handle chosen by the implementer (`ContextId`), since
//! a pointer into the window system cannot be named in this crate. `base::
//! CallbackListSubscription` is the `Subscription` type.

use ui_gfx_s1::geometry::Point;

/// `TabDragTarget::DragController`: the interface that the drag session gives
/// to the target.
pub trait TabDragController {
    /// `tabs::TabModel`.
    type TabModel;
    /// `DragSessionData`.
    type DragSession;
    /// Handle of a `TabDragContext`.
    type ContextId: Copy;

    /// `DetachTabAtForInsertion(int drag_idx)`: detaches the tab at `drag_idx`
    /// of the current session. If it is the last tab, the browser closes.
    /// Only valid once dragging has stopped.
    fn detach_tab_at_for_insertion(&mut self, drag_idx: i32) -> Box<Self::TabModel>;

    /// `GetSessionData()`.
    fn get_session_data(&self) -> &Self::DragSession;

    /// `GetAttachedContext()`: the context the tabs are attached to, if any.
    fn get_attached_context(&self) -> Option<Self::ContextId>;
}

/// `TabDragTarget`: a window that the tabs can be dragged onto.
pub trait TabDragTarget {
    /// The controller of the drag session.
    type Controller: TabDragController;
    /// `base::CallbackListSubscription`.
    type Subscription;

    /// `OnTabDragEntered()`: this target is now the delegate of the controller.
    fn on_tab_drag_entered(&mut self);

    /// `OnTabDragUpdated(controller, point_in_screen)`: returns the context to
    /// attach to, or `None` if the tabs should be dragged in their own window.
    fn on_tab_drag_updated(
        &mut self,
        controller: &mut Self::Controller,
        point_in_screen: Point,
    ) -> Option<<Self::Controller as TabDragController>::ContextId>;

    /// `OnTabDragExited(point_in_screen)`: this target is no longer targeted.
    fn on_tab_drag_exited(&mut self, point_in_screen: Point);

    /// `OnTabDragEnded()`: the drag ended, for any reason.
    fn on_tab_drag_ended(&mut self);

    /// `CanDropTab()`: whether this target handles a dropped tab.
    fn can_drop_tab(&mut self) -> bool;

    /// `HandleTabDrop(controller)`: handles a drop. Only called when
    /// `can_drop_tab` returned true.
    fn handle_tab_drop(&mut self, controller: &mut Self::Controller);

    /// `RegisterWillDestroyCallback(callback)`: `callback` runs when this
    /// target is destroyed. The subscription removes the callback.
    fn register_will_destroy_callback(&mut self, callback: Box<dyn FnOnce()>)
        -> Self::Subscription;
}
