// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium's `ui/ozone` and `ui/events`:
//!
//! - `ui/events/velocity_tracker/bitset_32.h`: `bitset_32`.
//! - `ui/events/devices/touchpad_device.h` and `.cc`: `touchpad_device`.
//! - `ui/events/devices/touchscreen_device.h` and `.cc`: `touchscreen_device`.
//! - `ui/events/ozone/evdev/event_device_util.h`: `event_device_util`.
//! - `ui/events/ozone/evdev/imposter_checker_evdev_state.h` and `.cc`:
//!   `imposter_checker_evdev_state`.
//! - `ui/events/ozone/evdev/libgestures_glue/gesture_timer_provider.h` and
//!   `.cc`: `gesture_timer_provider`.
//! - `ui/events/ozone/evdev/mouse_button_map_evdev.h` and `.cc`:
//!   `mouse_button_map_evdev`.
//! - `ui/events/ozone/evdev/touch_filter/neural_stylus_palm_detection_filter_model.h`
//!   and `.cc`: `neural_stylus_palm_detection_filter_model`.
//! - `ui/ozone/common/native_pixmap_egl_binding.h` and `.cc`:
//!   `native_pixmap_egl_binding`.
//! - `ui/ozone/platform/wayland/common/wayland_overlay_config.h` and `.cc`:
//!   `wayland_overlay_config`.
//! - `ui/ozone/platform/wayland/gpu/wayland_gl_egl_utility.h` and `.cc`:
//!   `wayland_gl_egl_utility`.
//! - `ui/ozone/platform/wayland/host/wayland_window_observer.h` and `.cc`:
//!   `wayland_window_observer`.
//! - `ui/ozone/platform/wayland/mojom/wayland_overlay_config_mojom_traits.h`
//!   and `.cc`: `wayland_overlay_config_mojom_traits`.
//! - `ui/ozone/public/native_pixmap_usage_utils.h` and `.cc`:
//!   `native_pixmap_usage_utils`.
//! - `ui/ozone/public/platform_gl_egl_utility.h` and `.cc`:
//!   `platform_gl_egl_utility`.
//! - `ui/ozone/public/platform_screen.h` and `.cc`: `platform_screen`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `native_pixmap_egl_binding`: the EGL enum values are not typed here. They
//!   come from the caller in [`native_pixmap_egl_binding::EglDmaBufValues`],
//!   because the EGL headers are in neither the source tree nor the sandbox.
//!   The `NOTIMPLEMENTED_LOG_ONCE` and `LOG` calls of the C++ are not written.
//! - `gesture_timer_provider`: the libgestures `GesturesTimerProvider` struct
//!   of function pointers is not written; its four functions are methods of
//!   `GestureTimer`. The `PLOG(FATAL)` of `StimeNow` cannot happen with
//!   `std::time`.
//! - `platform_screen`: the `NOTIMPLEMENTED_LOG_ONCE` logging of the C++
//!   defaults is not written.
//! - `wayland_overlay_config_mojom_traits`: the Mojo pipe is not used. The
//!   generated `wl::mojom` data views are not in any crate, so the reads are
//!   traits, and the getters of `StructTraits` are functions.
//! - `wayland_window_observer`: the `base::CheckedObserver` base class is not
//!   written. The observer list of the host holds the observers.
//!
//! ## Tests not ported
//!
//! - `ui/events/devices/touchscreen_device_unittest.cc`: `Description` is ported
//!   in `touchscreen_device`.
//! - `ui/events/ozone/evdev/mouse_button_map_evdev_unittest.cc`:
//!   `PerDeviceMapping` and `RemoveDeviceFromSettings` are ported in
//!   `mouse_button_map_evdev`, with the ChromeOS constructor. The C++
//!   `ScopedFeatureList` enables nothing, so it is not written.
//! - `ui/events/velocity_tracker/bitset_32_unittest.cc`: all nine tests are
//!   ported in `bitset_32`. The fixture's `TearDown` clears its two sets, which
//!   a new local set in each test does.
//! - `ui/ozone/platform/wayland/mojom/wayland_overlay_config_mojom_traits_unittest.cc`:
//!   `OverlayTransform` and `MatrixTransform` are ported in
//!   `wayland_overlay_config_mojom_traits`. They pass the union through the
//!   read trait with a fake data view, not through a Mojo pipe and the
//!   generated echo service, which are not in any crate.
//!
//! ## Differences from the C++
//!
//! - `BitSet32::value_for_bit` and `get_index_of_bit` give 0 for an index
//!   above 31 in release builds, where the C++ shifts by too much. Debug builds
//!   panic, as the `DCHECK_LE` does.
//! - `ImposterCheckerEvdevState` is a process-wide static. `get()` returns a
//!   handle, not a reference, and the flag is stored in the static.
//! - `MouseButtonMapEvdev` takes the per-device setting as a constructor
//!   choice (`new_for_linux` or `new_for_chromeos`), because `BUILDFLAG` is
//!   not a cfg flag here.
//! - `WaylandGLEGLUtility` takes the ANGLE values and the `WAYLAND_GBM` flag
//!   from the caller.
//! - `GetEquivalentDuration` panics in debug builds when resampling is off, as
//!   the `LOG(DFATAL)` does, and returns zero in release builds.
//! - `StimeNow` measures time from the first call in the process, because
//!   `CLOCK_MONOTONIC` is not in `std`.
//! - `EvdevBitIsSet` and the other evdev bit helpers panic when the bit is
//!   outside the slice, as the C++ `span` CHECK does.
//! - `native_pixmap_egl_binding::create` returns `Option` and the binding is
//!   not boxed behind a base class.

pub mod bitset_32;
pub mod event_device_util;
pub mod gesture_timer_provider;
pub mod imposter_checker_evdev_state;
pub mod mouse_button_map_evdev;
pub mod native_pixmap_egl_binding;
pub mod native_pixmap_usage_utils;
pub mod neural_stylus_palm_detection_filter_model;
pub mod platform_gl_egl_utility;
pub mod platform_screen;
pub mod touchpad_device;
pub mod touchscreen_device;
pub mod wayland_gl_egl_utility;
pub mod wayland_overlay_config;
pub mod wayland_overlay_config_mojom_traits;
pub mod wayland_window_observer;
