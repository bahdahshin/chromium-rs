// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/pointer/pointer_device.{h,cc}` for Linux and ChromeOS.
//!
//! The platform part (`GetAvailablePointerAndHoverTypesImpl`, the touch screen
//! queries and `MaxTouchPoints`) is defined in `pointer_device_linux.cc`, which
//! reads the device manager. That is not ported here: the caller supplies it
//! as a [`PlatformPointerDevices`] with [`set_platform_pointer_devices`], per
//! thread. Until one is supplied, no pointer and no hover is reported.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Whether touch screens are present, and whether they are enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchScreensAvailability {
    /// No touch screens are present.
    None,
    /// Touch screens are present and enabled.
    Enabled,
    /// Touch screens are present and disabled.
    Disabled,
}

/// Bit for "no pointer" in a set of pointer types.
pub const POINTER_TYPE_NONE: i32 = 1 << 0;
/// Bit for a coarse pointer (touch) in a set of pointer types.
pub const POINTER_TYPE_COARSE: i32 = 1 << 1;
/// Bit for a fine pointer (mouse, touchpad) in a set of pointer types.
pub const POINTER_TYPE_FINE: i32 = 1 << 2;

/// Bit for "no hover" in a set of hover types.
pub const HOVER_TYPE_NONE: i32 = 1 << 0;
/// Bit for hover in a set of hover types.
pub const HOVER_TYPE_HOVER: i32 = 1 << 1;

/// The primary pointer type. The value is the bit of the type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum PointerType {
    None = POINTER_TYPE_NONE,
    Coarse = POINTER_TYPE_COARSE,
    Fine = POINTER_TYPE_FINE,
}

/// The primary hover type. The value is the bit of the type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HoverType {
    None = HOVER_TYPE_NONE,
    Hover = HOVER_TYPE_HOVER,
}

/// The digitizer of a pointer device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum PointerDigitizerType {
    #[default]
    Unknown = 0,
    DirectPen = 1,
    IndirectPen = 2,
    Touch = 3,
    TouchPad = 4,
}

impl PointerDigitizerType {
    /// The largest value.
    pub const MAX_VALUE: Self = Self::TouchPad;
}

/// A pointer device. Its key is the device's identifier on Linux.
#[derive(Clone, Copy, Debug)]
pub struct PointerDevice {
    pub key: usize,
    pub digitizer: PointerDigitizerType,
    pub max_active_contacts: i32,
}

/// Two devices are equal if their keys are equal.
impl PartialEq for PointerDevice {
    fn eq(&self, right: &Self) -> bool {
        self.key == right.key
    }
}

impl Eq for PointerDevice {}

impl PartialEq<usize> for PointerDevice {
    fn eq(&self, right: &usize) -> bool {
        self.key == *right
    }
}

impl PartialEq<PointerDevice> for usize {
    fn eq(&self, right: &PointerDevice) -> bool {
        *self == right.key
    }
}

/// The platform part of the pointer queries.
pub trait PlatformPointerDevices {
    /// Returns the available pointer types and hover types, as bit sets.
    fn available_pointer_and_hover_types(&self) -> (i32, i32);

    /// Returns whether touch screens are present and enabled.
    fn touch_screens_availability(&self) -> TouchScreensAvailability;

    /// Returns the largest number of touch points of a touch screen.
    fn max_touch_points(&self) -> i32;
}

thread_local! {
    static PLATFORM: RefCell<Option<Rc<dyn PlatformPointerDevices>>> = const { RefCell::new(None) };
    static POINTER_AND_HOVER_TYPES_FOR_TESTING: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

/// Sets the platform part of the pointer queries for this thread.
pub fn set_platform_pointer_devices(platform: Rc<dyn PlatformPointerDevices>) {
    PLATFORM.with(|cell| *cell.borrow_mut() = Some(platform));
}

fn platform_available_pointer_and_hover_types() -> (i32, i32) {
    PLATFORM.with(|cell| match &*cell.borrow() {
        Some(platform) => platform.available_pointer_and_hover_types(),
        None => (POINTER_TYPE_NONE, HOVER_TYPE_NONE),
    })
}

/// `GetTouchScreensAvailability`.
pub fn get_touch_screens_availability() -> TouchScreensAvailability {
    PLATFORM.with(|cell| match &*cell.borrow() {
        Some(platform) => platform.touch_screens_availability(),
        None => TouchScreensAvailability::None,
    })
}

/// `MaxTouchPoints`.
pub fn max_touch_points() -> i32 {
    PLATFORM.with(|cell| match &*cell.borrow() {
        Some(platform) => platform.max_touch_points(),
        None => 0,
    })
}

/// Overrides the available pointer and hover types for the current thread,
/// until dropped. Only one may exist at a time on a thread.
#[must_use]
pub struct ScopedSetPointerAndHoverTypesForTesting {
    pointer_and_hover_types: (i32, i32),
}

impl ScopedSetPointerAndHoverTypesForTesting {
    /// Sets the override.
    ///
    /// # Panics
    ///
    /// Panics if another override is active on this thread.
    pub fn new(available_pointer_types: i32, available_hover_types: i32) -> Self {
        POINTER_AND_HOVER_TYPES_FOR_TESTING.with(|cell| {
            assert!(
                cell.get().is_none(),
                "CHECK(!g_pointer_and_hover_types_for_testing)"
            );
            cell.set(Some((available_pointer_types, available_hover_types)));
        });
        ScopedSetPointerAndHoverTypesForTesting {
            pointer_and_hover_types: (available_pointer_types, available_hover_types),
        }
    }

    /// Returns the pointer types and the hover types of the override.
    pub fn pointer_and_hover_types(&self) -> &(i32, i32) {
        &self.pointer_and_hover_types
    }
}

impl Drop for ScopedSetPointerAndHoverTypesForTesting {
    fn drop(&mut self) {
        POINTER_AND_HOVER_TYPES_FOR_TESTING.with(|cell| cell.set(None));
    }
}

/// Returns the available pointer types and hover types: the override if one is
/// active, else what the platform reports.
pub fn get_available_pointer_and_hover_types() -> (i32, i32) {
    POINTER_AND_HOVER_TYPES_FOR_TESTING
        .with(Cell::get)
        .unwrap_or_else(platform_available_pointer_and_hover_types)
}

/// Returns the primary pointer type of the available pointer types.
///
/// # Panics
///
/// Panics if there is a pointer type that is neither fine nor coarse, and it
/// is not `POINTER_TYPE_NONE` alone.
pub fn get_primary_pointer_type_of(available_pointer_types: i32) -> PointerType {
    if available_pointer_types & POINTER_TYPE_FINE != 0 {
        return PointerType::Fine;
    }
    if available_pointer_types & POINTER_TYPE_COARSE != 0 {
        return PointerType::Coarse;
    }
    assert_eq!(
        available_pointer_types, POINTER_TYPE_NONE,
        "CHECK_EQ(available_pointer_types, POINTER_TYPE_NONE)"
    );
    PointerType::None
}

/// Returns the primary pointer type, from the available pointer types.
pub fn get_primary_pointer_type() -> PointerType {
    get_primary_pointer_type_of(get_available_pointer_and_hover_types().0)
}

/// Returns the primary hover type of the available hover types.
///
/// # Panics
///
/// Panics if hover is not available and `available_hover_types` is not
/// `HOVER_TYPE_NONE`.
pub fn get_primary_hover_type_of(
    _available_pointer_types: i32,
    available_hover_types: i32,
) -> HoverType {
    if available_hover_types & HOVER_TYPE_HOVER != 0 {
        return HoverType::Hover;
    }
    assert_eq!(
        available_hover_types, HOVER_TYPE_NONE,
        "CHECK_EQ(available_hover_types, HOVER_TYPE_NONE)"
    );
    HoverType::None
}

/// Returns the primary hover type, from the available types.
pub fn get_primary_hover_type() -> HoverType {
    let (available_pointer_types, available_hover_types) = get_available_pointer_and_hover_types();
    get_primary_hover_type_of(available_pointer_types, available_hover_types)
}

/// Returns the pointer device with `key`. Devices are not listed on this
/// platform, so this is always `None`.
pub fn get_pointer_device(_key: usize) -> Option<PointerDevice> {
    None
}

/// Returns all pointer devices. None are listed on this platform.
pub fn get_pointer_devices() -> Vec<PointerDevice> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_override_basic() {
        {
            let scoper =
                ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_FINE, HOVER_TYPE_HOVER);
            assert_eq!(
                scoper.pointer_and_hover_types(),
                &(POINTER_TYPE_FINE, HOVER_TYPE_HOVER)
            );
            let (pointer_types, hover_types) = get_available_pointer_and_hover_types();
            assert_eq!(pointer_types, POINTER_TYPE_FINE);
            assert_eq!(hover_types, HOVER_TYPE_HOVER);
        }
    }

    #[test]
    fn override_is_cleared_after_drop() {
        {
            let _scoper =
                ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_FINE, HOVER_TYPE_HOVER);
        }
        // Nothing is overridden now, so the platform's default is reported.
        assert_eq!(
            get_available_pointer_and_hover_types(),
            (POINTER_TYPE_NONE, HOVER_TYPE_NONE)
        );
        // A new override can be set again.
        let _scoper =
            ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_COARSE, HOVER_TYPE_NONE);
    }

    #[test]
    #[should_panic(expected = "CHECK(!g_pointer_and_hover_types_for_testing)")]
    fn nested_override_panics() {
        let _outer =
            ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_FINE, HOVER_TYPE_HOVER);
        let _inner =
            ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_FINE, HOVER_TYPE_HOVER);
    }

    #[test]
    fn primary_hover_type_with_fine_pointer_only() {
        let _scoper =
            ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_FINE, HOVER_TYPE_HOVER);
        assert_eq!(get_primary_hover_type(), HoverType::Hover);
    }

    #[test]
    fn primary_hover_type_with_no_pointer() {
        let _scoper =
            ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_NONE, HOVER_TYPE_NONE);
        assert_eq!(get_primary_hover_type(), HoverType::None);
    }

    #[test]
    fn primary_pointer_type() {
        {
            let _scoper =
                ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_COARSE, HOVER_TYPE_NONE);
            assert_eq!(get_primary_pointer_type(), PointerType::Coarse);
        }
        {
            let _scoper =
                ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_FINE, HOVER_TYPE_HOVER);
            assert_eq!(get_primary_pointer_type(), PointerType::Fine);
        }
    }

    #[test]
    fn primary_pointer_and_hover_types_from_precomputed_bitmasks() {
        // The override is NONE, and the parameterized functions must compute the
        // primary types from the passed-in bitmasks, not from the override.
        let _scoper =
            ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_NONE, HOVER_TYPE_NONE);
        assert_eq!(
            get_primary_pointer_type_of(POINTER_TYPE_NONE),
            PointerType::None
        );
        assert_eq!(
            get_primary_pointer_type_of(POINTER_TYPE_COARSE),
            PointerType::Coarse
        );
        assert_eq!(
            get_primary_pointer_type_of(POINTER_TYPE_FINE),
            PointerType::Fine
        );
        assert_eq!(
            get_primary_hover_type_of(POINTER_TYPE_NONE, HOVER_TYPE_NONE),
            HoverType::None
        );
        assert_eq!(
            get_primary_hover_type_of(POINTER_TYPE_FINE, HOVER_TYPE_HOVER),
            HoverType::Hover
        );
        assert_eq!(
            get_primary_hover_type_of(POINTER_TYPE_FINE, HOVER_TYPE_NONE),
            HoverType::None
        );
        assert_eq!(
            get_primary_hover_type_of(POINTER_TYPE_COARSE, HOVER_TYPE_NONE),
            HoverType::None
        );
        // Not Android: the fine pointer wins over the coarse one.
        assert_eq!(
            get_primary_pointer_type_of(POINTER_TYPE_COARSE | POINTER_TYPE_FINE),
            PointerType::Fine
        );
        assert_eq!(
            get_primary_hover_type_of(POINTER_TYPE_COARSE, HOVER_TYPE_HOVER),
            HoverType::Hover
        );
    }

    #[test]
    #[should_panic(expected = "CHECK_EQ(available_pointer_types, POINTER_TYPE_NONE)")]
    fn primary_pointer_type_of_unknown_bits_panics() {
        get_primary_pointer_type_of(1 << 10);
    }

    #[test]
    #[should_panic(expected = "CHECK_EQ(available_hover_types, HOVER_TYPE_NONE)")]
    fn primary_hover_type_of_unknown_bits_panics() {
        get_primary_hover_type_of(POINTER_TYPE_FINE, 1 << 10);
    }

    #[test]
    fn devices_are_not_listed_on_this_platform() {
        assert_eq!(get_pointer_device(1), None);
        assert!(get_pointer_devices().is_empty());
    }

    #[test]
    fn device_equality_compares_keys() {
        let device = PointerDevice {
            key: 7,
            digitizer: PointerDigitizerType::Touch,
            max_active_contacts: 10,
        };
        assert!(device == 7_usize);
        assert!(7_usize == device);
        assert!(device != 8_usize);
        let other = PointerDevice {
            key: 7,
            digitizer: PointerDigitizerType::Unknown,
            max_active_contacts: 0,
        };
        assert!(device == other);
    }

    #[test]
    fn digitizer_max_value() {
        assert_eq!(
            PointerDigitizerType::MAX_VALUE,
            PointerDigitizerType::TouchPad
        );
        assert_eq!(PointerDigitizerType::MAX_VALUE as u8, 4);
    }

    struct FakePlatform;

    impl PlatformPointerDevices for FakePlatform {
        fn available_pointer_and_hover_types(&self) -> (i32, i32) {
            (POINTER_TYPE_COARSE | POINTER_TYPE_FINE, HOVER_TYPE_HOVER)
        }
        fn touch_screens_availability(&self) -> TouchScreensAvailability {
            TouchScreensAvailability::Enabled
        }
        fn max_touch_points(&self) -> i32 {
            10
        }
    }

    #[test]
    fn platform_supplies_the_defaults_without_override() {
        set_platform_pointer_devices(Rc::new(FakePlatform));
        assert_eq!(get_primary_pointer_type(), PointerType::Fine);
        assert_eq!(get_primary_hover_type(), HoverType::Hover);
        assert_eq!(
            get_touch_screens_availability(),
            TouchScreensAvailability::Enabled
        );
        assert_eq!(max_touch_points(), 10);
        {
            let _scoper =
                ScopedSetPointerAndHoverTypesForTesting::new(POINTER_TYPE_NONE, HOVER_TYPE_NONE);
            assert_eq!(get_primary_pointer_type(), PointerType::None);
        }
        set_platform_pointer_devices(Rc::new(FakePlatform));
    }
}
