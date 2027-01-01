// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of `ui/gl`, `ui/ozone` and `ui/gl/mojom`:
//!
//! - `ui/gl/gl_surface_presentation_helper.h` and `.cc`, as
//!   [`gl_surface_presentation_helper`]
//! - `ui/gl/mojom/gl_implementation_mojom_traits.h` and `.cc`, as
//!   [`gl_implementation_mojom_traits`]
//! - `ui/gl/scoped_restore_texture.h` and `.cc`, as [`scoped_restore_texture`]
//! - `ui/ozone/platform/drm/gpu/page_flip_watchdog.h` and `.cc`, as
//!   [`page_flip_watchdog`]
//! - `ui/ozone/platform/wayland/common/drm_render_node_handle.h` and `.cc`, as
//!   [`drm_render_node_handle`]
//! - `ui/ozone/platform/wayland/host/drm_syncobj_ioctl_wrapper.h` and `.cc`, as
//!   [`drm_syncobj_ioctl_wrapper`]
//! - `ui/ozone/platform/wayland/host/dump_util.h`, as [`dump_util`]
//! - `ui/ozone/platform/wayland/host/wayland_serial_tracker.h` and `.cc`, as
//!   [`wayland_serial_tracker`]
//! - `ui/ozone/public/gpu_platform_support_host.h` and `.cc`, as
//!   [`gpu_platform_support_host`]
//! - `ui/ozone/public/native_pixmap_usage.h`, as [`native_pixmap_usage`]
//! - `ui/gl/gl_surface_presentation_helper_unittest.cc`, as the tests of
//!   [`gl_surface_presentation_helper`]
//! - `ui/ozone/platform/wayland/host/wayland_serial_tracker_unittest.cc`, as
//!   the tests of [`wayland_serial_tracker`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `LOG(ERROR)` and `LOG_IF` of `GetVSyncParametersIfAvailable` failures in
//!   the presentation helper, `LOG(WARNING)` and `SYSLOG(INFO)` in the page flip
//!   watchdog, and the `LOG(FATAL)` messages are panics with the same text. The
//!   other logs are not written.
//! - `base::UmaHistogramCounts100` in the page flip watchdog is a record in the
//!   [`chromium_base::metrics::Histograms`] that the caller gives.
//! - `base::trace_event` and the crash keys.
//! - The `CreateStubGpuPlatformSupportHost` allocation, which returns a box.
//! - `DrmSyncobjIoctlWrapper`'s libdrm calls, `drmGetVersion` in
//!   `DrmRenderNodeHandle`: they are the traits [`drm_syncobj_ioctl_wrapper::DrmSyncobjIoctl`]
//!   and [`drm_render_node_handle::DrmVersionProbe`], which the caller supplies.
//! - `gl::GLApi::glBindTextureFn` and `glGetIntegervFn`: the trait
//!   [`scoped_restore_texture::RestoreTextureGl`] supplies them.
//!
//! ## Tests not ported
//!
//! None of the C++ tests of this slice is left out.
//!
//! ## Differences from the C++
//!
//! - `base::TimeTicks::Now()` is the clock given to the constructor, as a
//!   [`chromium_base::time::Clock`]. The serial tracker and the page flip
//!   watchdog use it. The presentation helper uses the clock of its task queue.
//! - The C++ "current task runner" is the [`chromium_base::task::TaskQueue`]
//!   given to the presentation helper and the watchdog. The C++ `OneShotTimer`
//!   is a task on that queue.
//! - `GLSurfacePresentationHelper` keeps its state in an `Rc<RefCell<...>>`. The
//!   presentation callbacks run with no borrow held, and the frames are taken
//!   out of the queue before their callbacks run. A callback that posts a new
//!   frame therefore keeps that frame, where the C++ `clear()` after the loop
//!   removes it.
//! - The helper's static log counter is not kept, because logs are not written.
//! - The two presentation tests use a fake [`gl_surface_presentation_helper::PresentationEnvironment`]
//!   that gives the helper a GPU timing client of a fake GL. The test context
//!   does not go through `CreateGPUTimingClient`, so its extension and version
//!   checks are not run by these tests. The sleeps of the C++ test are moves of
//!   the mock clock of [`chromium_base::task::TaskQueue`].
//! - The presentation helper does not keep a raw pointer to the GL surface or
//!   the EGL timestamp client. It keeps a `Weak` surface and asks it for the
//!   client when a frame needs it. A surface that has been dropped makes
//!   `MakeCurrent` fail, and the frames then run their callbacks with a failure.
//! - `PresentationFeedback::Failure()` is `failure(clock)`, which uses the
//!   current time of the clock.
//! - `GLFence::IsSupported()` and `GLFence::Create()` are calls of
//!   [`gl_surface_presentation_helper::PresentationEnvironment`], which the
//!   caller supplies with the GPU timing client.
//! - The C++ `PageFlipWatchdog()` reads the global command line. Here it is
//!   given a [`chromium_base::command_line::CommandLine`].
//! - The failed-commit counter of the watchdog is a 16-bit integer that wraps,
//!   as the `int16_t` of C++ does in practice.
//! - `wl::SerialTracker::GetSerial` with an empty list is a panic, as its
//!   `CHECK` is. The `CHECK`s on the serial types are not written: every
//!   serial type has an entry.
//! - `DrmRenderNodeHandle::Initialize` opens the file with the standard library,
//!   which sets `O_CLOEXEC`. The C++ open does not.
//! - The ring buffer of the watchdog is a fixed array in this crate, since
//!   chromium-base has no `RingBuffer`.
//! - `NativePixmapUsageSet` is a `BTreeSet`, and the constants of
//!   `NativePixmapBufferUsage` are functions.
//! - The GL texture constants of `scoped_restore_texture` are the values that
//!   `ui-gl-s3` uses. They were not compared one by one with the generated
//!   table `ui/gl/gl_enums_implementation_autogen.h`.

pub mod drm_render_node_handle;
pub mod drm_syncobj_ioctl_wrapper;
pub mod dump_util;
pub mod gl_implementation_mojom_traits;
pub mod gl_surface_presentation_helper;
pub mod gpu_platform_support_host;
pub mod native_pixmap_usage;
pub mod page_flip_watchdog;
pub mod scoped_restore_texture;
pub mod wayland_serial_tracker;
