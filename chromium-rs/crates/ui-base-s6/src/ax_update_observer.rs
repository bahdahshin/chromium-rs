// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `views::AXUpdateObserver`: the interface of the observers of accessibility
//! updates. Port of `ui/views/accessibility/ax_update_observer.{h,cc}`.
//!
//! The types of the views are associated types, because the views are not in
//! this crate.

use chromium_mojom::ui::accessibility::ax_enums::Event;

/// Observer of the accessibility updates of views.
pub trait AXUpdateObserver {
    /// `views::View`.
    type View;
    /// `views::AXVirtualView`.
    type AXVirtualView;
    /// `views::ViewAccessibility`.
    type ViewAccessibility;

    /// Called when a view raises an accessibility event.
    fn on_view_event(&mut self, view: &Self::View, event_type: Event);

    /// Called when a virtual view raises an accessibility event.
    fn on_virtual_view_event(&mut self, _virtual_view: &Self::AXVirtualView, _event_type: Event) {}

    /// Called when the accessibility data of a view changes.
    fn on_data_changed(&mut self, _view: &Self::View) {}

    /// Called when the accessibility data of a virtual view changes.
    fn on_virtual_view_data_changed(&mut self, _virtual_view: &Self::AXVirtualView) {}

    /// Called when a child is added to the accessibility tree of `parent`.
    fn on_child_added(
        &mut self,
        _child: &Self::ViewAccessibility,
        _parent: &Self::ViewAccessibility,
    ) {
    }

    /// Called when a child is removed from the accessibility tree of `parent`.
    fn on_child_removed(
        &mut self,
        _child: &Self::ViewAccessibility,
        _parent: &Self::ViewAccessibility,
    ) {
    }
}
