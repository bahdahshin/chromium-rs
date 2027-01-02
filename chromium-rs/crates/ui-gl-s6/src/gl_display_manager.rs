// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_display_manager.h` and `ui/gl/gl_display_manager.cc`.
//!
//! The manager keeps one GL display for each GPU and display key, and maps
//! each GPU preference to a GPU.
//!
//! `GLDisplayEGL` is created by a [`GlDisplayEglFactory`], which the caller
//! supplies. The C++ class is in `gl_display.cc`, which is not in this slice.
//! The displays are `Rc`, so that a caller can keep one after the manager has
//! removed it. The C++ callers hold raw pointers.
//!
//! The C++ `base::Lock` is not needed: the manager is used on one thread at a
//! time, and it is owned by that thread (see [`with_instance`]).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ui_gl_s1::gl_display::GlDisplayEgl;
use ui_gl_s1::gpu_preference::{DisplayKey, GpuPreference};

/// Makes the `GLDisplayEGL` of a device, which `new GLDisplayEGL(id, key)` does
/// in C++.
pub trait GlDisplayEglFactory {
    /// Returns a new display for `system_device_id` and `display_key`.
    fn new_display(&self, system_device_id: u64, display_key: DisplayKey) -> Rc<dyn GlDisplayEgl>;
}

/// The index of a GPU preference in the order of the C++ enum: `kNone`,
/// `kDefault`, `kLowPower`, `kHighPerformance`. The map is ordered by it, as
/// the C++ `std::map` is ordered by the enum values.
fn preference_index(preference: GpuPreference) -> u8 {
    match preference {
        GpuPreference::None => 0,
        GpuPreference::Default => 1,
        GpuPreference::LowPower => 2,
        GpuPreference::HighPerformance => 3,
    }
}

/// `features::SupportsEGLDualGPURendering()` of `gl_switches.cc`. On Linux and
/// ChromeOS it is `false`. The Windows and macOS branch is not ported.
fn features_supports_egl_dual_gpu_rendering() -> bool {
    false
}

/// `GLDisplayManager`.
pub struct GlDisplayManager {
    factory: Box<dyn GlDisplayEglFactory>,
    displays: Vec<Rc<dyn GlDisplayEgl>>,
    /// The system device of each GPU preference, in the order of the enum.
    gpu_preference_map: BTreeMap<u8, u64>,
    override_egl_dual_gpu_rendering_support_for_tests: bool,
}

impl GlDisplayManager {
    /// Makes a manager with no GPU preferences and no displays.
    pub fn new(factory: Box<dyn GlDisplayEglFactory>) -> Self {
        Self {
            factory,
            displays: Vec::new(),
            gpu_preference_map: BTreeMap::new(),
            override_egl_dual_gpu_rendering_support_for_tests: false,
        }
    }

    /// `SetGpuPreference`: maps `preference` to `system_device_id`. This should
    /// be called before `get_display_for_preference`. Otherwise the default GPU
    /// is mapped to 0 instead of a valid system device id.
    ///
    /// # Panics
    ///
    /// Panics when `preference` is already set, as the C++ `CHECK` does.
    pub fn set_gpu_preference(&mut self, preference: GpuPreference, system_device_id: u64) {
        let index = preference_index(preference);
        assert!(
            !self.gpu_preference_map.contains_key(&index),
            "GPU preference set twice"
        );
        self.gpu_preference_map.insert(index, system_device_id);
    }

    /// `RemoveGpuPreference`: call this when creating a display on the GPU
    /// failed. The GPU is then no longer used, and the default GPU is used
    /// instead.
    pub fn remove_gpu_preference(&mut self, preference: GpuPreference) {
        let system_device_id = self.get_system_device_id(preference);

        // Remove every preference with this device, but keep at least one.
        let indices: Vec<u8> = self
            .gpu_preference_map
            .iter()
            .filter(|(_, id)| **id == system_device_id)
            .map(|(index, _)| *index)
            .collect();
        for index in indices {
            if self.gpu_preference_map.len() > 1 {
                self.gpu_preference_map.remove(&index);
            }
        }

        // Keep kDefault set when another preference is set.
        if !self.gpu_preference_map.is_empty() {
            let default_index = preference_index(GpuPreference::Default);
            if !self.gpu_preference_map.contains_key(&default_index) {
                // The first entry in order, as `begin()` of the C++ map.
                let first = self.gpu_preference_map.values().next().copied();
                if let Some(first) = first {
                    self.gpu_preference_map.insert(default_index, first);
                }
            }
        }

        self.displays
            .retain(|display| display.system_device_id() != system_device_id);
    }

    /// `GetSystemDeviceId`: the system device of `preference`. With no entry
    /// for it, and for every preference when dual GPU rendering is off, the
    /// default GPU is used. Without any entry the device is 0.
    pub fn get_system_device_id(&self, preference: GpuPreference) -> u64 {
        let mut entry = self.gpu_preference_map.get(&preference_index(preference));
        if !self.supports_egl_dual_gpu_rendering()
            || (entry.is_none() && preference != GpuPreference::Default)
        {
            // kLowPower and kHighPerformance fall back to kDefault when they are
            // not set, and also when dual GPU rendering is off.
            entry = self
                .gpu_preference_map
                .get(&preference_index(GpuPreference::Default));
        }
        entry.copied().unwrap_or(0)
    }

    /// `IsEmpty`: whether no display has been created.
    pub fn is_empty(&self) -> bool {
        self.displays.is_empty()
    }

    /// `OverrideEGLDualGPURenderingSupportForTests`.
    pub fn override_egl_dual_gpu_rendering_support_for_tests(&mut self, value: bool) {
        self.override_egl_dual_gpu_rendering_support_for_tests = value;
    }

    /// `SupportsEGLDualGPURendering`: the feature, or the test override.
    pub fn supports_egl_dual_gpu_rendering(&self) -> bool {
        features_supports_egl_dual_gpu_rendering()
            || self.override_egl_dual_gpu_rendering_support_for_tests
    }

    /// `GetDisplay(preference, display_key)`.
    pub fn get_display(
        &mut self,
        preference: GpuPreference,
        display_key: DisplayKey,
    ) -> Rc<dyn GlDisplayEgl> {
        let system_device_id = self.get_system_device_id(preference);
        self.get_display_for_device(system_device_id, display_key)
    }

    /// `GetDisplay(preference)`: the default display key.
    pub fn get_display_for_preference(
        &mut self,
        preference: GpuPreference,
    ) -> Rc<dyn GlDisplayEgl> {
        self.get_display(preference, DisplayKey::Default)
    }

    /// `GetDisplay(void* platform_display)`: the display whose platform handle
    /// is `platform_display`, or `None`. A display with no handle matches
    /// `None`, as a null `void*` does in C++.
    pub fn get_display_for_platform(
        &self,
        platform_display: Option<usize>,
    ) -> Option<Rc<dyn GlDisplayEgl>> {
        self.displays
            .iter()
            .find(|display| display.get_display() == platform_display)
            .cloned()
    }

    /// `GetDisplay(system_device_id, display_key)`: finds the display or makes
    /// it.
    fn get_display_for_device(
        &mut self,
        system_device_id: u64,
        display_key: DisplayKey,
    ) -> Rc<dyn GlDisplayEgl> {
        if let Some(display) = self.displays.iter().find(|display| {
            display.system_device_id() == system_device_id && display.display_key() == display_key
        }) {
            return Rc::clone(display);
        }
        let display = self.factory.new_display(system_device_id, display_key);
        self.displays.push(Rc::clone(&display));
        display
    }
}

thread_local! {
    /// `GLDisplayManager::GetInstance()`: the manager of this thread. The C++
    /// instance is shared by the process. Here it is per thread, because its
    /// displays are not `Send`.
    static INSTANCE: RefCell<Option<GlDisplayManager>> = const { RefCell::new(None) };
}

/// `GLDisplayManager::GetInstance()`. The manager is made with `make_factory`
/// the first time it is used on the thread.
///
/// `f` must not call `with_instance` again, because the manager is borrowed.
pub fn with_instance<R>(
    make_factory: impl FnOnce() -> Box<dyn GlDisplayEglFactory>,
    f: impl FnOnce(&mut GlDisplayManager) -> R,
) -> R {
    INSTANCE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let manager = slot.get_or_insert_with(|| GlDisplayManager::new(make_factory()));
        f(manager)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use ui_gl_s1::gl_display::{DisplayType, EglDisplayPlatform, GlDisplay, GlDisplayBase};

    /// A display that only keeps its device and key.
    struct FakeDisplay {
        base: GlDisplayBase,
    }

    impl GlDisplay for FakeDisplay {
        fn base(&self) -> &GlDisplayBase {
            &self.base
        }
        fn get_display(&self) -> Option<usize> {
            None
        }
        fn shutdown(&mut self) {}
        fn is_initialized(&self) -> bool {
            false
        }
        fn initialize(&mut self, _other_display: &dyn GlDisplay) -> bool {
            false
        }
    }

    impl GlDisplayEgl for FakeDisplay {
        fn get_display_for_current_context() -> Option<Box<dyn GlDisplayEgl>>
        where
            Self: Sized,
        {
            None
        }
        fn enable_angle_debug_layer()
        where
            Self: Sized,
        {
        }
        fn set_display(&mut self, _display: usize) {}
        fn get_native_display(&self) -> EglDisplayPlatform {
            EglDisplayPlatform::new(0, 0)
        }
        fn get_display_type(&self) -> DisplayType {
            DisplayType::Default
        }
        fn is_egl_surfaceless_context_supported(&mut self) -> bool {
            false
        }
        fn is_egl_context_priority_supported(&mut self) -> bool {
            false
        }
        fn is_android_native_fence_sync_supported(&mut self) -> bool {
            false
        }
        fn is_angle_external_context_and_surface_supported(&mut self) -> bool {
            false
        }
        fn initialize_with_displays(
            &mut self,
            _supports_angle: bool,
            _init_displays: &[DisplayType],
            _native_display: EglDisplayPlatform,
        ) -> bool {
            false
        }
        fn initialize_for_testing(&mut self) {}
        fn initialize_extension_settings(&mut self) -> bool {
            false
        }
    }

    /// Makes a display for each device and key, and counts the calls.
    struct FakeFactory {
        made: Rc<Cell<usize>>,
    }

    impl GlDisplayEglFactory for FakeFactory {
        fn new_display(
            &self,
            system_device_id: u64,
            display_key: DisplayKey,
        ) -> Rc<dyn GlDisplayEgl> {
            self.made.set(self.made.get() + 1);
            Rc::new(FakeDisplay {
                base: GlDisplayBase::new(
                    system_device_id,
                    display_key,
                    ui_gl_s1::gl_display::DisplayPlatform::Egl,
                ),
            })
        }
    }

    fn new_manager() -> GlDisplayManager {
        GlDisplayManager::new(Box::new(FakeFactory {
            made: Rc::new(Cell::new(0)),
        }))
    }

    #[test]
    fn single_gpu() {
        const SINGLE_GPU: u64 = 18;
        let mut manager = new_manager();
        manager.set_gpu_preference(GpuPreference::Default, SINGLE_GPU);

        let display = manager.get_display_for_preference(GpuPreference::Default);
        assert_eq!(display.system_device_id(), SINGLE_GPU);

        let display_2 = manager.get_display_for_preference(GpuPreference::Default);
        assert!(Rc::ptr_eq(&display, &display_2));

        let low_power = manager.get_display_for_preference(GpuPreference::LowPower);
        assert!(Rc::ptr_eq(&display, &low_power));

        let high_performance = manager.get_display_for_preference(GpuPreference::HighPerformance);
        assert!(Rc::ptr_eq(&display, &high_performance));
    }

    #[test]
    fn dual_gpus() {
        const INTEGRATED_GPU: u64 = 18;
        const DISCRETE_GPU: u64 = 76;
        const DEFAULT_GPU: u64 = INTEGRATED_GPU;
        let mut manager = new_manager();
        manager.override_egl_dual_gpu_rendering_support_for_tests(true);
        manager.set_gpu_preference(GpuPreference::Default, DEFAULT_GPU);
        manager.set_gpu_preference(GpuPreference::LowPower, INTEGRATED_GPU);
        manager.set_gpu_preference(GpuPreference::HighPerformance, DISCRETE_GPU);

        let low_power = manager.get_display_for_preference(GpuPreference::LowPower);
        assert_eq!(low_power.system_device_id(), INTEGRATED_GPU);

        let low_power_2 = manager.get_display_for_preference(GpuPreference::LowPower);
        assert!(Rc::ptr_eq(&low_power, &low_power_2));

        let high_performance = manager.get_display_for_preference(GpuPreference::HighPerformance);
        assert_eq!(high_performance.system_device_id(), DISCRETE_GPU);

        let default = manager.get_display_for_preference(GpuPreference::Default);
        assert!(Rc::ptr_eq(&low_power, &default));
    }

    #[test]
    fn remove_default_gpu() {
        const INTEGRATED_GPU: u64 = 18;
        const DISCRETE_GPU: u64 = 76;
        const DEFAULT_GPU: u64 = INTEGRATED_GPU;
        let mut manager = new_manager();
        manager.override_egl_dual_gpu_rendering_support_for_tests(true);
        manager.set_gpu_preference(GpuPreference::Default, DEFAULT_GPU);
        manager.set_gpu_preference(GpuPreference::LowPower, INTEGRATED_GPU);
        manager.set_gpu_preference(GpuPreference::HighPerformance, DISCRETE_GPU);

        manager.remove_gpu_preference(GpuPreference::LowPower);

        let low_power = manager.get_display_for_preference(GpuPreference::LowPower);
        assert_eq!(low_power.system_device_id(), DISCRETE_GPU);

        let high_performance = manager.get_display_for_preference(GpuPreference::HighPerformance);
        assert_eq!(high_performance.system_device_id(), DISCRETE_GPU);

        let default = manager.get_display_for_preference(GpuPreference::Default);
        assert!(Rc::ptr_eq(&high_performance, &default));
    }

    #[test]
    fn remove_non_default_gpu() {
        const INTEGRATED_GPU: u64 = 18;
        const DISCRETE_GPU: u64 = 76;
        const DEFAULT_GPU: u64 = INTEGRATED_GPU;
        let mut manager = new_manager();
        manager.override_egl_dual_gpu_rendering_support_for_tests(true);
        manager.set_gpu_preference(GpuPreference::Default, DEFAULT_GPU);
        manager.set_gpu_preference(GpuPreference::LowPower, INTEGRATED_GPU);
        manager.set_gpu_preference(GpuPreference::HighPerformance, DISCRETE_GPU);

        manager.remove_gpu_preference(GpuPreference::HighPerformance);

        let low_power = manager.get_display_for_preference(GpuPreference::LowPower);
        assert_eq!(low_power.system_device_id(), INTEGRATED_GPU);

        let high_performance = manager.get_display_for_preference(GpuPreference::HighPerformance);
        assert_eq!(high_performance.system_device_id(), INTEGRATED_GPU);

        let default = manager.get_display_for_preference(GpuPreference::Default);
        assert!(Rc::ptr_eq(&low_power, &default));
    }

    #[test]
    fn no_set_up() {
        let mut manager = new_manager();
        let display = manager.get_display_for_preference(GpuPreference::Default);
        assert_eq!(display.system_device_id(), 0);
    }

    #[test]
    fn display_is_looked_up_by_platform_handle() {
        let mut manager = new_manager();
        assert!(manager.is_empty());
        assert!(manager.get_display_for_platform(None).is_none());
        let display = manager.get_display_for_preference(GpuPreference::Default);
        assert!(!manager.is_empty());
        // The fake display has no platform handle, so it matches `None`.
        let found = manager.get_display_for_platform(None);
        assert!(found.is_some_and(|found| Rc::ptr_eq(&found, &display)));
    }

    #[test]
    #[should_panic(expected = "GPU preference set twice")]
    fn setting_a_preference_twice_panics() {
        let mut manager = new_manager();
        manager.set_gpu_preference(GpuPreference::Default, 1);
        manager.set_gpu_preference(GpuPreference::Default, 2);
    }
}
