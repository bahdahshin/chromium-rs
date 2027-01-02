// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of content/browser/renderer_host/screen_state.h and screen_state.cc.

use chromium_mojom::ui::display::mojom::screen_orientation::ScreenOrientation;
use components_viz_s2::local_surface_id::LocalSurfaceId;
use ui_gfx_s1::geometry::size::Size;

/// Contains a subset of `blink::VisualProperties` that each contribute to
/// define the state of the screen. Each is updated through different
/// paths and timings. This type is used to determine once all of them are in
/// sync, so that SurfaceSync can begin with the renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenState {
    /// Visual properties of the screen.
    pub visible_viewport_size: Size,
    pub physical_backing_size: Size,
    pub screen_info_size: Size,
    pub orientation_type: ScreenOrientation,
    pub is_fullscreen: bool,
    /// True when the orientation has been unlocked, which may occur in the
    /// middle of a rotation.
    pub has_unlocked_orientation_lock: bool,
    /// True when the screen is locked to an orientation that requires a
    /// rotation.
    pub is_expecting_fullscreen_rotation: bool,
    /// True when these are the visual properties for Picture-in-Picture. Not
    /// used in comparisons, as before/after equality is what is identified.
    pub is_picture_in_picture: bool,
    /// Once the first update has been processed, these are not looked at on
    /// later updates, since rapid changes to `visible_viewport_size` can
    /// cause re-processing.
    pub on_physical_backing_changed_received: bool,
    pub on_sync_display_properties_changed_received: bool,
    /// When entering fullscreen, updates are throttled until there is any
    /// non-rotation update.
    pub any_non_rotation_size_changed: bool,
    /// The id allocated after the visual properties above have been synced.
    pub local_surface_id: LocalSurfaceId,
}

impl Default for ScreenState {
    fn default() -> Self {
        ScreenState {
            visible_viewport_size: Size::default(),
            physical_backing_size: Size::default(),
            screen_info_size: Size::default(),
            orientation_type: ScreenOrientation::kUndefined,
            is_fullscreen: false,
            has_unlocked_orientation_lock: false,
            is_expecting_fullscreen_rotation: false,
            is_picture_in_picture: false,
            on_physical_backing_changed_received: false,
            on_sync_display_properties_changed_received: false,
            any_non_rotation_size_changed: false,
            local_surface_id: LocalSurfaceId::default(),
        }
    }
}

impl ScreenState {
    /// Creates a state with every value at its default.
    pub fn new() -> Self {
        Self::default()
    }

    /// Copies all values of `other` that are valid, as defined by their class.
    pub fn copy_defined_attributes(&mut self, other: &ScreenState) {
        if !other.visible_viewport_size.is_empty() {
            self.visible_viewport_size = other.visible_viewport_size;
        }
        if !other.physical_backing_size.is_empty() {
            self.physical_backing_size = other.physical_backing_size;
        }
        if !other.screen_info_size.is_empty() {
            self.screen_info_size = other.screen_info_size;
        }
        if other.orientation_type != ScreenOrientation::kUndefined {
            self.orientation_type = other.orientation_type;
        }
        self.has_unlocked_orientation_lock = other.has_unlocked_orientation_lock;
        self.is_expecting_fullscreen_rotation = other.is_expecting_fullscreen_rotation;
        self.is_fullscreen = other.is_fullscreen;
        self.is_picture_in_picture = other.is_picture_in_picture;
        self.on_physical_backing_changed_received = other.on_physical_backing_changed_received;
        self.on_sync_display_properties_changed_received =
            other.on_sync_display_properties_changed_received;
        self.any_non_rotation_size_changed = other.any_non_rotation_size_changed;
        if other.local_surface_id.is_valid() {
            self.local_surface_id = other.local_surface_id;
        }
    }

    /// Returns true if `visible_viewport_size`, `physical_backing_size` and
    /// `orientation_type` have matching orientations to `other`.
    pub fn equal_orientations(&self, other: &ScreenState) -> bool {
        !Self::is_rotation(self.visible_viewport_size, other.visible_viewport_size)
            && !Self::is_rotation(self.physical_backing_size, other.physical_backing_size)
            && !Self::expects_resize_for_orientation_change(
                self.orientation_type,
                other.orientation_type,
            )
    }

    /// Returns true if `visible_viewport_size`, `physical_backing_size` and
    /// `orientation_type` are rotations of those of `other`.
    pub fn is_rotated(&self, other: &ScreenState) -> bool {
        Self::is_rotation(self.visible_viewport_size, other.visible_viewport_size)
            && Self::is_rotation(self.physical_backing_size, other.physical_backing_size)
            && Self::expects_resize_for_orientation_change(
                self.orientation_type,
                other.orientation_type,
            )
    }

    /// Returns true if `visible_viewport_size`, `physical_backing_size`,
    /// `screen_info_size` and `orientation_type` are all valid.
    pub fn is_valid(&self) -> bool {
        !self.visible_viewport_size.is_empty()
            && !self.physical_backing_size.is_empty()
            && !self.screen_info_size.is_empty()
            && self.orientation_type != ScreenOrientation::kUndefined
    }

    /// Compares only the visual properties, not the transitional bookkeeping.
    pub fn equal_visual_properties(&self, other: &ScreenState) -> bool {
        self.visible_viewport_size == other.visible_viewport_size
            && self.physical_backing_size == other.physical_backing_size
            && self.screen_info_size == other.screen_info_size
            && self.orientation_type == other.orientation_type
            && self.is_fullscreen == other.is_fullscreen
    }

    /// Determines the orientation of the two sizes, then returns true if they
    /// are a rotation of each other.
    ///
    /// The size change can include both a rotation and top-controls
    /// adjustments at the same time, so it is not required to be a direct
    /// swap.
    pub fn is_rotation(old_size: Size, new_size: Size) -> bool {
        (old_size.width() > old_size.height() && new_size.width() < new_size.height())
            || (old_size.width() < old_size.height() && new_size.width() > new_size.height())
    }

    /// Only for use with sizes that have the same scale factor. Returns true
    /// if there was a resize along one of the axes.
    pub fn is_single_axis_resize(old_size: Size, new_size: Size) -> bool {
        (old_size.width() == new_size.width() && old_size.height() != new_size.height())
            || (old_size.height() == new_size.height() && old_size.width() != new_size.width())
    }

    /// Compares the orientations to determine whether a resize is expected,
    /// for example going from landscape to portrait. A change from
    /// portrait-primary to portrait-secondary expects no resize.
    pub fn expects_resize_for_orientation_change(
        current: ScreenOrientation,
        pending: ScreenOrientation,
    ) -> bool {
        match current {
            ScreenOrientation::kUndefined => false,
            ScreenOrientation::kPortraitPrimary | ScreenOrientation::kPortraitSecondary => {
                pending == ScreenOrientation::kLandscapePrimary
                    || pending == ScreenOrientation::kLandscapeSecondary
            }
            ScreenOrientation::kLandscapePrimary | ScreenOrientation::kLandscapeSecondary => {
                pending == ScreenOrientation::kPortraitPrimary
                    || pending == ScreenOrientation::kPortraitSecondary
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn landscape() -> Size {
        Size::new(800, 600)
    }

    fn portrait() -> Size {
        Size::new(600, 800)
    }

    #[test]
    fn default_is_not_valid() {
        let state = ScreenState::new();
        assert!(!state.is_valid());
        assert_eq!(state.orientation_type, ScreenOrientation::kUndefined);
        assert!(!state.local_surface_id.is_valid());
    }

    #[test]
    fn copy_defined_attributes_skips_empty_and_undefined_values() {
        let mut target = ScreenState {
            visible_viewport_size: landscape(),
            orientation_type: ScreenOrientation::kLandscapePrimary,
            ..ScreenState::default()
        };
        let source = ScreenState {
            is_fullscreen: true,
            any_non_rotation_size_changed: true,
            ..ScreenState::default()
        };
        target.copy_defined_attributes(&source);
        assert_eq!(target.visible_viewport_size, landscape());
        assert_eq!(
            target.orientation_type,
            ScreenOrientation::kLandscapePrimary
        );
        assert!(target.is_fullscreen);
        assert!(target.any_non_rotation_size_changed);
    }

    #[test]
    fn copy_defined_attributes_copies_sizes_and_orientation_when_set() {
        let mut target = ScreenState::default();
        let source = ScreenState {
            visible_viewport_size: portrait(),
            physical_backing_size: portrait(),
            screen_info_size: portrait(),
            orientation_type: ScreenOrientation::kPortraitPrimary,
            ..ScreenState::default()
        };
        target.copy_defined_attributes(&source);
        assert_eq!(target.visible_viewport_size, portrait());
        assert_eq!(target.physical_backing_size, portrait());
        assert_eq!(target.screen_info_size, portrait());
        assert_eq!(target.orientation_type, ScreenOrientation::kPortraitPrimary);
        assert!(target.is_valid());
    }

    #[test]
    fn is_rotation_detects_swapped_aspect() {
        assert!(ScreenState::is_rotation(landscape(), portrait()));
        assert!(ScreenState::is_rotation(portrait(), landscape()));
        assert!(!ScreenState::is_rotation(landscape(), landscape()));
        assert!(!ScreenState::is_rotation(landscape(), Size::new(900, 600)));
        // A square size has no orientation, so it is never a rotation.
        assert!(!ScreenState::is_rotation(Size::new(5, 5), portrait()));
    }

    #[test]
    fn single_axis_resize() {
        assert!(ScreenState::is_single_axis_resize(
            landscape(),
            Size::new(800, 500)
        ));
        assert!(ScreenState::is_single_axis_resize(
            landscape(),
            Size::new(700, 600)
        ));
        assert!(!ScreenState::is_single_axis_resize(
            landscape(),
            landscape()
        ));
        assert!(!ScreenState::is_single_axis_resize(
            landscape(),
            Size::new(700, 500)
        ));
    }

    #[test]
    fn expects_resize_for_orientation_change_table() {
        use ScreenOrientation::*;
        let cases = [
            (kUndefined, kLandscapePrimary, false),
            (kPortraitPrimary, kLandscapePrimary, true),
            (kPortraitPrimary, kLandscapeSecondary, true),
            (kPortraitPrimary, kPortraitSecondary, false),
            (kPortraitSecondary, kLandscapePrimary, true),
            (kLandscapePrimary, kPortraitSecondary, true),
            (kLandscapeSecondary, kPortraitPrimary, true),
            (kLandscapePrimary, kLandscapeSecondary, false),
            (kLandscapePrimary, kUndefined, false),
        ];
        for (current, pending, expected) in cases {
            assert_eq!(
                ScreenState::expects_resize_for_orientation_change(current, pending),
                expected,
                "current {current:?}, pending {pending:?}"
            );
        }
    }

    #[test]
    fn equal_orientations_and_rotated() {
        let before = ScreenState {
            visible_viewport_size: landscape(),
            physical_backing_size: landscape(),
            orientation_type: ScreenOrientation::kLandscapePrimary,
            ..ScreenState::default()
        };
        let after = ScreenState {
            visible_viewport_size: portrait(),
            physical_backing_size: portrait(),
            orientation_type: ScreenOrientation::kPortraitPrimary,
            ..ScreenState::default()
        };
        assert!(before.is_rotated(&after));
        assert!(!before.equal_orientations(&after));
        assert!(before.equal_orientations(&before));
        assert!(!before.is_rotated(&before));
    }

    #[test]
    fn equal_visual_properties_ignores_bookkeeping() {
        let a = ScreenState {
            visible_viewport_size: landscape(),
            physical_backing_size: landscape(),
            screen_info_size: landscape(),
            orientation_type: ScreenOrientation::kLandscapePrimary,
            ..ScreenState::default()
        };
        let mut b = a.clone();
        b.is_picture_in_picture = true;
        b.any_non_rotation_size_changed = true;
        assert!(a.equal_visual_properties(&b));
        b.is_fullscreen = true;
        assert!(!a.equal_visual_properties(&b));
    }
}
