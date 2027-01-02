// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Observes changes to a view, `views::ViewObserver`
//! (`ui/views/view_observer.h`).
//!
//! `View` and `ViewHierarchyChangedDetails` are classes of other slices,
//! so they are associated types. Every method has an empty default, as in
//! the C++.

/// Receives changes to a view. The first argument of every method is the
/// view the observer was added to.
pub trait ViewObserver {
    /// The view type, `views::View` in C++.
    type View: ?Sized;
    /// The details of a hierarchy change, `views::ViewHierarchyChangedDetails`.
    type HierarchyChangedDetails: ?Sized;

    /// Called when `child` is added as a child to `observed_view`.
    fn on_child_view_added(&mut self, _observed_view: &Self::View, _child: &Self::View) {}

    /// Called when `child` is removed as a child of `observed_view`.
    fn on_child_view_removed(&mut self, _observed_view: &Self::View, _child: &Self::View) {}

    /// Called when `observed_view`, an ancestor, or its widget has its
    /// visibility changed. `starting_view` is the view on which `SetVisible()`
    /// was called, or `None` when the widget was shown or hidden.
    fn on_view_visibility_changed(
        &mut self,
        _observed_view: &Self::View,
        _starting_view: Option<&Self::View>,
        _visible: bool,
    ) {
    }

    /// Called from `View::PreferredSizeChanged()`.
    fn on_view_preferred_size_changed(&mut self, _observed_view: &Self::View) {}

    /// Called when the bounds of `observed_view` change.
    fn on_view_bounds_changed(&mut self, _observed_view: &Self::View) {}

    /// Called when the bounds of `observed_view` change relative to the root
    /// view. Only called when visible bounds change notifications are on.
    fn on_view_visible_bounds_changed(&mut self, _observed_view: &Self::View) {}

    /// Called when the view layer's bounds are set, whether or not they
    /// changed.
    fn on_view_layer_bounds_set(&mut self, _observed_view: &Self::View) {}

    /// Called when the layer transform of `observed_view` changes.
    fn on_view_layer_transformed(&mut self, _observed_view: &Self::View) {}

    /// Called when the layer clip rect of `observed_view` changes.
    fn on_view_layer_clip_rect_changed(&mut self, _observed_view: &Self::View) {}

    /// Called from `View::ViewHierarchyChanged()`.
    fn on_view_hierarchy_changed(
        &mut self,
        _observed_view: &Self::View,
        _details: &Self::HierarchyChangedDetails,
    ) {
    }

    /// Called from `View::AddedToWidget()`.
    fn on_view_added_to_widget(&mut self, _observed_view: &Self::View) {}

    /// Called from `View::RemovedFromWidget()`.
    fn on_view_removed_from_widget(&mut self, _observed_view: &Self::View) {}

    /// Called when `child` is reordered among its siblings.
    fn on_child_view_reordered(&mut self, _observed_view: &Self::View, _child: &Self::View) {}

    /// Called when the active UI theme or native theme changes for
    /// `observed_view`.
    fn on_view_theme_changed(&mut self, _observed_view: &Self::View) {}

    /// Called from the destructor of the view.
    fn on_view_is_deleting(&mut self, _observed_view: &Self::View) {}

    /// Called at the start of the destruction of the hierarchy owned by
    /// `observed_view`, before child views are deleted.
    fn on_view_hierarchy_will_be_deleted(&mut self, _observed_view: &Self::View) {}

    /// Called immediately after `observed_view` gains focus.
    fn on_view_focused(&mut self, _observed_view: &Self::View) {}

    /// Called immediately after `observed_view` loses focus.
    fn on_view_blurred(&mut self, _observed_view: &Self::View) {}

    /// Called immediately after the property with `key` changed on
    /// `observed_view`. `key` is an identity, and `old_value` is the old value
    /// as an integer, as the C++ passes it.
    fn on_view_property_changed(
        &mut self,
        _observed_view: &Self::View,
        _key: *const (),
        _old_value: i64,
    ) {
    }

    /// Called when the layout of `observed_view` is invalidated.
    fn on_view_layout_invalidated(&mut self, _observed_view: &Self::View) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Counter {
        added: u32,
        focused: u32,
    }

    impl ViewObserver for Counter {
        type View = str;
        type HierarchyChangedDetails = ();

        fn on_child_view_added(&mut self, _observed_view: &str, _child: &str) {
            self.added += 1;
        }

        fn on_view_focused(&mut self, _observed_view: &str) {
            self.focused += 1;
        }
    }

    #[test]
    fn overridden_methods_run_and_the_rest_are_no_ops() {
        let mut counter = Counter {
            added: 0,
            focused: 0,
        };
        counter.on_child_view_added("parent", "child");
        counter.on_view_focused("parent");
        counter.on_view_blurred("parent");
        counter.on_view_hierarchy_changed("parent", &());
        assert_eq!(counter.added, 1);
        assert_eq!(counter.focused, 1);
    }
}
