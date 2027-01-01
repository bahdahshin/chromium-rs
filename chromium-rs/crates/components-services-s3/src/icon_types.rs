// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/icon_types.h` and
//! `icon_types.cc`.

use ui_gfx_s1::image_skia::ImageSkia;

/// `IconKey::UpdateVersion`: a bool when the publisher sends the key, and an
/// int when App Service keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateVersion {
    Bool(bool),
    Int(i32),
}

/// Identifies an icon. Not copyable: use `clone_key`.
#[derive(Debug, PartialEq)]
pub struct IconKey {
    /// Whether the icon image was updated by the app (a bool, from a
    /// publisher) or the version number that App Service keeps (an int).
    /// The default is `false`, so that publishers need not set it.
    pub update_version: UpdateVersion,
    /// If not `INVALID_RESOURCE_ID`, the compressed icon is compiled into the
    /// binary as a resource with this id.
    pub resource_id: i32,
    /// A bit mask of icon post-processing effects.
    pub icon_effects: u32,
}

/// `std::unique_ptr<IconKey>`.
pub type IconKeyPtr = Box<IconKey>;

impl IconKey {
    /// `kInvalidResourceId`.
    pub const INVALID_RESOURCE_ID: i32 = 0;
    /// `kInitVersion`.
    pub const INIT_VERSION: i32 = 0;
    /// `kInvalidVersion`.
    pub const INVALID_VERSION: i32 = -1;

    /// `IconKey()`.
    pub fn new() -> Self {
        Self {
            update_version: UpdateVersion::Bool(false),
            resource_id: Self::INVALID_RESOURCE_ID,
            icon_effects: 0,
        }
    }

    /// `IconKey(uint32_t icon_effects)`.
    pub fn from_icon_effects(icon_effects: u32) -> Self {
        Self {
            icon_effects,
            ..Self::new()
        }
    }

    /// `IconKey(int32_t resource_id, uint32_t icon_effects)`.
    pub fn from_resource(resource_id: i32, icon_effects: u32) -> Self {
        Self {
            resource_id,
            icon_effects,
            ..Self::new()
        }
    }

    /// `IconKey(bool raw_icon_updated, uint32_t icon_effects)`.
    pub fn from_raw_icon_updated(raw_icon_updated: bool, icon_effects: u32) -> Self {
        Self {
            update_version: UpdateVersion::Bool(raw_icon_updated),
            icon_effects,
            ..Self::new()
        }
    }

    /// `IconKey::Clone()`: a deep copy.
    pub fn clone_key(&self) -> IconKeyPtr {
        Box::new(Self {
            update_version: self.update_version,
            resource_id: self.resource_id,
            icon_effects: self.icon_effects,
        })
    }

    /// `IconKey::HasUpdatedVersion()`: true when `update_version` is the
    /// bool `true`.
    pub fn has_updated_version(&self) -> bool {
        self.update_version == UpdateVersion::Bool(true)
    }

    /// The int version of `update_version`.
    ///
    /// # Panics
    ///
    /// Panics if `update_version` holds a bool (the C++ `std::get` fails).
    fn int_update_version(&self) -> i32 {
        match self.update_version {
            UpdateVersion::Int(version) => version,
            UpdateVersion::Bool(_) => panic!("IconKey::update_version holds a bool"),
        }
    }
}

impl Default for IconKey {
    fn default() -> Self {
        Self::new()
    }
}

/// `IconType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IconType {
    /// Sentinel value used in error cases.
    #[default]
    Unknown,
    /// Icon as an uncompressed `ImageSkia` with no standard mask.
    Uncompressed,
    /// Icon as PNG-encoded bytes with no standard mask.
    Compressed,
    /// Icon as an uncompressed `ImageSkia` with the standard mask applied.
    Standard,
}

/// `IconValue`: the result of `LoadIcon`. The icon is either uncompressed
/// (`uncompressed`) or compressed (`compressed`), as `icon_type` says.
#[derive(Default)]
pub struct IconValue {
    pub icon_type: IconType,
    pub uncompressed: ImageSkia,
    /// PNG-encoded bytes. Binary data, so this is not text.
    pub compressed: Vec<u8>,
    /// Whether the compressed icon is a maskable icon.
    pub is_maskable_icon: bool,
    /// PNG-encoded foreground data of an adaptive icon.
    pub foreground_icon_png_data: Vec<u8>,
    /// PNG-encoded background data of an adaptive icon.
    pub background_icon_png_data: Vec<u8>,
    /// Whether the icon is a placeholder.
    pub is_placeholder_icon: bool,
}

/// `std::unique_ptr<IconValue>`.
pub type IconValuePtr = Box<IconValue>;

/// `LoadIconCallback`: called once with the icon.
pub type LoadIconCallback = Box<dyn FnOnce(IconValuePtr)>;

/// Merges `delta` into `state` and returns the result. If `delta`'s
/// `update_version` is true, the version in `state` is increased.
///
/// # Panics
///
/// Panics if `state` holds a bool version, or `delta` holds an int version
/// (the C++ `CHECK`s).
pub fn merge_icon_key(state: Option<&IconKey>, delta: Option<&IconKey>) -> Option<IconKey> {
    assert!(state.is_none_or(|state| matches!(state.update_version, UpdateVersion::Int(_))));
    assert!(delta.is_none_or(|delta| matches!(delta.update_version, UpdateVersion::Bool(_))));

    let Some(delta) = delta else {
        return state.map(|state| *state.clone_key());
    };

    let mut icon_key = IconKey::from_resource(delta.resource_id, delta.icon_effects);

    if delta.resource_id != IconKey::INVALID_RESOURCE_ID {
        icon_key.update_version = UpdateVersion::Int(IconKey::INVALID_VERSION);
        return Some(icon_key);
    }

    let Some(state) = state else {
        icon_key.update_version = UpdateVersion::Int(IconKey::INIT_VERSION);
        return Some(icon_key);
    };

    let mut version = state.int_update_version();
    // The icon is updated by the app, so the version increases. The version
    // wraps around on overflow.
    if delta.has_updated_version() {
        version = version.wrapping_add(1);
    }
    icon_key.update_version = UpdateVersion::Int(version);
    Some(icon_key)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The values of `apps::IconEffects` in `icon_effects.h`, which is not in
    // a crate. Only the effects that the tests use are here.
    const NONE: u32 = 0x00;
    const CHROME_BADGE: u32 = 0x02;
    const BLOCKED: u32 = 0x04;
    const PAUSED: u32 = 0x10;
    const CROS_STANDARD_BACKGROUND: u32 = 0x40;
    const CROS_STANDARD_MASK: u32 = 0x80;
    const CROS_STANDARD_ICON: u32 = 0x100;

    #[test]
    fn verify_merge_both_are_null() {
        assert!(merge_icon_key(None, None).is_none());
    }

    #[test]
    fn verify_merge_delta_is_null() {
        let mut state = IconKey::from_resource(65535, CROS_STANDARD_ICON);
        state.update_version = UpdateVersion::Int(IconKey::INVALID_RESOURCE_ID);
        let icon_key = merge_icon_key(Some(&state), None);
        assert_eq!(icon_key.as_ref(), Some(&state));

        let mut state = IconKey::from_resource(IconKey::INVALID_RESOURCE_ID, BLOCKED);
        state.update_version = UpdateVersion::Int(IconKey::INIT_VERSION);
        let icon_key = merge_icon_key(Some(&state), None);
        assert_eq!(icon_key.as_ref(), Some(&state));
    }

    #[test]
    fn verify_merge_state_is_null() {
        let mut delta = IconKey::from_resource(65535, CHROME_BADGE);
        delta.update_version = UpdateVersion::Bool(false);
        let icon_key = merge_icon_key(None, Some(&delta));
        let mut state = IconKey::from_resource(delta.resource_id, delta.icon_effects);
        state.update_version = UpdateVersion::Int(IconKey::INVALID_VERSION);
        assert_eq!(icon_key.as_ref(), Some(&state));

        let mut delta =
            IconKey::from_resource(IconKey::INVALID_RESOURCE_ID, CROS_STANDARD_ICON | PAUSED);
        delta.update_version = UpdateVersion::Bool(false);
        let icon_key = merge_icon_key(None, Some(&delta));
        let mut state = IconKey::from_resource(delta.resource_id, delta.icon_effects);
        state.update_version = UpdateVersion::Int(IconKey::INIT_VERSION);
        assert_eq!(icon_key.as_ref(), Some(&state));

        let mut delta =
            IconKey::from_resource(IconKey::INVALID_RESOURCE_ID, CROS_STANDARD_ICON | BLOCKED);
        delta.update_version = UpdateVersion::Bool(true);
        let icon_key = merge_icon_key(None, Some(&delta));
        let mut state = IconKey::from_resource(delta.resource_id, delta.icon_effects);
        state.update_version = UpdateVersion::Int(IconKey::INIT_VERSION);
        assert_eq!(icon_key.as_ref(), Some(&state));
    }

    #[test]
    fn verify_merge_both_are_not_null() {
        let mut state = IconKey::from_resource(65535, NONE);
        state.update_version = UpdateVersion::Int(IconKey::INVALID_VERSION);
        let mut delta = IconKey::from_resource(65535, CHROME_BADGE);
        delta.update_version = UpdateVersion::Bool(false);
        let icon_key = merge_icon_key(Some(&state), Some(&delta));
        state.icon_effects = delta.icon_effects;
        assert_eq!(icon_key.as_ref(), Some(&state));

        let mut state = IconKey::from_resource(IconKey::INVALID_RESOURCE_ID, NONE);
        state.update_version = UpdateVersion::Int(IconKey::INIT_VERSION);
        let mut delta =
            IconKey::from_resource(IconKey::INVALID_RESOURCE_ID, CROS_STANDARD_ICON | PAUSED);
        delta.update_version = UpdateVersion::Bool(false);
        let icon_key = merge_icon_key(Some(&state), Some(&delta));
        state.icon_effects = delta.icon_effects;
        assert_eq!(icon_key.as_ref(), Some(&state));

        let mut state = IconKey::from_resource(IconKey::INVALID_RESOURCE_ID, CHROME_BADGE);
        state.update_version = UpdateVersion::Int(100);
        let mut delta = IconKey::from_resource(IconKey::INVALID_RESOURCE_ID, CHROME_BADGE | PAUSED);
        delta.update_version = UpdateVersion::Bool(true);
        let icon_key = merge_icon_key(Some(&state), Some(&delta));
        state.icon_effects = delta.icon_effects;
        state.update_version = UpdateVersion::Int(101);
        assert_eq!(icon_key.as_ref(), Some(&state));
    }

    #[test]
    fn merge_with_a_resource_id_sets_invalid_version() {
        let mut state = IconKey::from_resource(0, NONE);
        state.update_version = UpdateVersion::Int(5);
        let mut delta = IconKey::from_resource(7, CROS_STANDARD_MASK | CROS_STANDARD_BACKGROUND);
        delta.update_version = UpdateVersion::Bool(true);
        let icon_key = merge_icon_key(Some(&state), Some(&delta));
        assert_eq!(
            icon_key.map(|key| key.update_version),
            Some(UpdateVersion::Int(IconKey::INVALID_VERSION))
        );
    }

    #[test]
    fn clone_key_copies_all_fields() {
        let mut key = IconKey::from_raw_icon_updated(true, BLOCKED);
        key.resource_id = 3;
        let copy = key.clone_key();
        assert_eq!(*copy, key);
        assert!(copy.has_updated_version());
        assert!(!IconKey::from_icon_effects(0).has_updated_version());
    }
}
