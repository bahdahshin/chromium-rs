// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of `ui/gl`:
//!
//! - `gpu_preference.h`, `angle_implementation.h`, `egl_timestamps.h`
//! - `gl_state_restorer.h` and `.cc`, `gl_surface_format.h` and `.cc`
//! - `gl_surface_overlay.h` and `.cc`, `gl_implementation_wrapper.h`
//! - `gl_switches.h`, `gl_version_info.h` and `.cc`
//! - `gl_bindings.h` and `.cc`, `gl_share_group.h` and `.cc`
//! - `gl_context.h` and `.cc`, `gl_utils.h` and `.cc`
//! - `gl_display.h`, `gl_enums.h` and `.cc`, `dc_commit_error.h`
//! - `progress_reporter.h`, `scoped_make_current.h` and `.cc`
//!
//! The GL function tables, `GLApi`, `GLDisplayManager`, `GLSurface` and the
//! surface, display and context subclasses are in other files. They are
//! declared here as traits, and the caller supplies them through
//! [`gl_context::GlPlatform`] and the other traits.
//!
//! ## Not ported
//!
//! - `gl_enums_implementation_autogen.h` is generated, and is copied into
//!   `gl_enums_implementation_autogen.rs` by a script. Its tables are not
//!   checked here beyond the tests.
//! - Windows, Apple, Android and Fuchsia code: `dc_commit_error.h` is kept
//!   as a plain type with `HResult = i32`. The Windows-only switches
//!   `kFakeVsyncRate`, `kDCLayerTree2` and `GetFakeVsyncIntervalFromCommandLine`,
//!   and the Android switch `kDisableAndroidNativeFenceSyncForTesting` are not
//!   declared. `Crash` and `Hang` do the same things on every platform.
//!   `MergeFDs`, `DisableANGLE`, the `LabelSwapChain*` functions, the
//!   macOS `ScopedEnableTextureRectangleInShaderCompiler` code, and
//!   `GLContext::FlushForDriverCrashWorkaround` are other-system code.
//! - `kUseDynamicAngle`, which only exists when `USE_STATIC_ANGLE` is set.
//! - `kGpuVsync` (in `gl_features.cc`), and `features::UsePassthroughCommandDecoder`
//!   (in `gl_features.h`). Their defaults are not in this slice.
//! - The DirectComposition and Vulkan declarations of `gl_switches.h` that
//!   are only defined in `gl_switches.cc`.
//! - `GLDisplayEGL` methods, whose bodies are in `gl_display.cc`, and the
//!   `GetAs` template. `GLDisplayEGL` is a trait with no bodies.
//! - `gpu_timing.h` and `gpu_timing.cc`, as `gpu_timing`. The GL calls of the
//!   timers are the trait `GpuTimingGl`, and the CPU clock is a `Clock`.
//!   `GLContext::CreateGPUTimingClient` is `create_gpu_timing_client`.
//! - `GLContext::AsGLContextEGL` is `as_gl_context_egl`, which returns null in
//!   the base class. `GLContextEGL` is in `gl_context_egl.h`, which is not in
//!   this slice, so the trait `GlContextEgl` has no methods.
//! - The GL binding functions that are declared in `gl_bindings.h` and defined in
//!   the generated `gl_bindings_autogen_*.cc` files.
//!
//! ## Tests not ported
//!
//! - `gl_switches_unittest.cc`: all tests call
//!   `ReconstructVulkanDriverVersionForTesting`, which is defined in
//!   `gl_switches.cc`. That file is not in this slice.
//! - `gl_enums_unittest.cc` is ported in `gl_enums.rs`.
//! - `gl_version_info_unittest.cc` is ported in `gl_version_info.rs`.
//!
//! ## Differences from the C++
//!
//! - Objects are shared through `Rc`, and raw pointers are `Weak` pointers. The
//!   share group numbers its contexts instead of holding pointers.
//! - `GLContext` is a struct with a `Box<dyn GlContextImpl>`. C++ subclasses
//!   become implementations of that trait. Their defaults are the base class's
//!   own implementations.
//! - `GetExtensions` returns owned strings, since the set borrows strings that
//!   the context owns.
//! - `LOG(FATAL)` of an invalid version string is an error, not a crash.
//! - `DCHECK`s and UMA histograms are not ported.
//! - `GetGlWorkarounds` returns a copy.
//! - `GLImplementationWrapper` reads the command line on each construction,
//!   instead of caching it in statics.

pub mod angle_implementation;
pub mod dc_commit_error;
pub mod egl_timestamps;
pub mod gl_bindings;
pub mod gl_context;
pub mod gl_display;
pub mod gl_enums;
pub mod gl_enums_implementation_autogen;
pub mod gl_implementation_wrapper;
pub mod gl_share_group;
pub mod gl_state_restorer;
pub mod gl_surface_format;
pub mod gl_surface_overlay;
pub mod gl_switches;
pub mod gl_utils;
pub mod gl_version_info;
pub mod gpu_preference;
pub mod gpu_timing;
pub mod progress_reporter;
pub mod scoped_make_current;
