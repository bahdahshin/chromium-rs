// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of `ui/gl`:
//!
//! - `gl_fence.h` and `gl_fence.cc`, as [`gl_fence`]
//! - `gl_surface_egl.h` and `gl_surface_egl.cc`, as [`gl_surface_egl`]
//! - `init/create_gr_gl_interface.h` and `.cc`, as [`init::create_gr_gl_interface`]
//! - `scoped_binders.h` and `scoped_binders.cc`, as [`scoped_binders`]
//! - `gl_surface_egl_unittest.cc`: not ported, see "Tests not ported"
//!
//! The EGL display calls are the trait [`gl_display_egl_api::EglDisplayApi`],
//! which is not a C++ file of this slice. It stands for the EGL calls and the
//! extension flags of `GLDisplayEGL`.
//!
//! ## Not ported
//!
//! - `ScopedVertexAttribPointer`, declared in `scoped_binders.h`. Its
//!   constructor and destructor are not defined in any C++ file of the checkout.
//! - `gl_surface_egl.cc`, `TraceSwapEvents`: it only emits trace events, and
//!   tracing is left out. Its `TRACE_EVENT` calls in `SwapBuffers`,
//!   `GetFrameTimestampInfoIfAvailable` and `TraceSwapEvents` are not here.
//! - `gl_surface_egl.cc`, the Android code: `EGLSyncControlVSyncProvider`'s
//!   Android parts, `IsAndroidEmulator`, the `ScopedANativeWindow` constructor,
//!   `GetConfig` for video encoder input, `SetPresentationTimestamp`, the
//!   `PbufferGLSurfaceEGL` RGB565 switch, and `GetShareHandle` on Android.
//! - `gl_surface_egl.cc`, the Windows code: the window's client rectangle in
//!   the window constructor.
//! - `gl_surface_egl.cc`, `PbufferGLSurfaceEGL::SwapBuffers`, which is
//!   `NOTREACHED`: here it fails the swap, and the callback is dropped.
//! - `init/create_gr_gl_interface.cc`: the typed Skia `GrGLInterface` function
//!   pointers. Skia is not in `third-party-api`, so [`init::create_gr_gl_interface`]
//!   records each bound entry with its wrappers, and does not build the pointers.
//!   The `ProgressReporter` wrapper, the flush on macOS (`NeedFlushOnMac`), the
//!   Windows and Apple branches, the `GrGLExtensions::init` query and the
//!   `Droppable` test hook (`HasInitializedNullDrawGLBindings`) are not here.
//!   The extension list comes from the caller.
//! - `gl_fence.cc`, the Windows path of `IsGpuFenceSupported`,
//!   `CreateFromGpuFenceHandle` and `CreateForGpuFence`. The Linux and ChromeOS
//!   native fence sync is the path that is used.
//! - The `GLFence` subclasses `GLFenceARB`, `GLFenceEGL`, `GLFenceNV` and
//!   `GLFenceAndroidNativeFenceSync`, in files that are not in this slice. They
//!   are made by the [`gl_fence::GlFenceEnvironment`] of the caller.
//! - `GLDisplayManager`, `SyncControlVSyncProvider`, `GLSurfacePresentationHelper`
//!   and `GLDisplayEglUtil`: their traits are [`gl_surface_egl::GlDisplayManagerEgl`],
//!   [`gl_surface_egl::NativeViewServices`], [`gl_surface_egl::PresentationHelper`]
//!   and [`gl_display_egl_api::EglDisplayApi::choose_platform_custom_alpha_and_buffer_size`].
//! - `CreateVsyncProviderInternal`, which returns null in the base class. The
//!   platform subclasses are not in this slice, so the method is a private
//!   method that returns `None`.
//! - `DCHECK`s and `LOG` and `VLOG` messages. A `CHECK` is an `assert!` with a
//!   `# Panics` note, where it is kept.
//!
//! ## Tests not ported
//!
//! - `gl_surface_egl_unittest.cc`: every test is inside `#if BUILDFLAG(IS_WIN)`,
//!   and it creates a Windows window. On Linux it has no test, so none is ported.
//! - `scoped_binders` and `gl_fence` have no C++ unit test. The tests in
//!   `scoped_binders.rs`, `gl_fence.rs` and `init/create_gr_gl_interface.rs` are
//!   new. They use fake GL and EGL calls, and they do not make a GL context
//!   current, so the state restorer path of the binders is not tested.
//!
//! ## Differences from the C++
//!
//! - The EGL calls are methods of [`gl_display_egl_api::EglDisplayApi`]. Handles
//!   are integers, and `0` is the null handle. A call that fails returns `None`,
//!   or `0` for a handle.
//! - The GL calls of the binders are the trait `GlBindingCalls`, which the
//!   caller passes to each binder. The state restorer and the current context
//!   are read from `ui-gl-s1`.
//! - The `GLSurface` of `ui-gl-s2` and the `GLSurface` of `ui-gl-s1` are
//!   different traits. The context takes the `ui-gl-s1` one, so each call to
//!   `MakeCurrent` wraps the surface in a bridge whose identity is its address.
//! - A surface is in an `Rc`, and its state is in `Cell`s and `RefCell`s. The
//!   C++ `raw_ptr` display is an `Rc`. The presentation helper is dropped
//!   outside its cell borrow, as the C++ `unique_ptr` reset is.
//! - `GetVSyncProvider` returns a reference, so the internal vsync provider is
//!   decided the first time the surface is initialized, and kept. C++ decides it
//!   at each `Initialize`, and clears it in `Destroy`. The provider of the
//!   sync-control hooks reads the surface handle when it is used, so it follows a
//!   recreated surface.
//! - `ScopedSwapBuffers` starts with `SwapAck`, as the C++ class in
//!   `gl_surface_presentation_helper.h` does. The class itself is not ported:
//!   the presentation helper is the trait [`gl_surface_egl::PresentationHelper`].
//!   With no presentation helper, its callback is dropped and not run.
//! - The two-argument C++ `ScopedSwapBuffers` passes frame id -1. Here that is
//!   `u64::MAX` in the frame id, as in the swap with an invalid frame id.
//! - `GLFence::GetGpuFenceHandle` and `GetGpuFence` are default methods of
//!   [`gl_fence::GlFence`]. `GLFence::IsGpuFenceSupported` returns `false` when
//!   there is no default display, where C++ dereferences a null pointer.
//! - `GLFence::CreateFromGpuFence` takes the `FeatureList` that
//!   `GpuFenceHandle::Clone` reads. C++ reads the global feature list.
//! - The GL sync object of the emulation is an index into a list, and not a
//!   pointer. A sync that is not known gives `GL_WAIT_FAILED` where C++ would
//!   read freed memory.
//! - `create_gr_gl_interface` returns the record of its decisions. See
//!   "Not ported" for the typed pointers.
//! - The EGL constants are the values of the EGL, ANGLE and Android headers, as
//!   recalled. The headers are not in this checkout, so the values are not
//!   checked against them here.

pub mod gl_display_egl_api;
pub mod gl_fence;
pub mod gl_surface_egl;
pub mod init;
pub mod scoped_binders;
