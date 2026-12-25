// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of `ui/gl`:
//!
//! - `gl_gl_api_implementation.h` and `.cc`, as `gl_gl_api_implementation`
//! - `gl_implementation.h` and `.cc`, as `gl_implementation`
//! - `gl_surface.h` and `.cc`, as `gl_surface`
//! - `trace_util.h` and `.cc`, as `trace_util`
//! - `gpu_timing_unittest.cc`, as the test module `gpu_timing_unittest`
//!
//! ## Not ported
//!
//! - The generated part of the GL API classes, `gl_bindings_api_autogen_gl.h`
//!   and the `gl_bindings_autogen_*.cc` files. The calls that the real API
//!   makes to the driver are the trait [`gl_gl_api_implementation::GlBaseFunctions`],
//!   which the caller supplies. The generated `GLApi` methods that the trace and
//!   log wrappers forward are not here, so those wrappers implement the four
//!   methods of `ui_gl_s1::gl_bindings::GlApi`.
//! - The `TraceGLApi` trace events and the `LogGLApi` log lines. The calls go
//!   through, and nothing is written.
//! - `LOG(ERROR)` in `LoadLibraryAndPrintError`, `LOG(WARNING)` of a skipped
//!   draw, and `NOTIMPLEMENTED`. `load_library_and_print_error` returns the
//!   message that C++ logs, and the other messages are not written.
//! - `AtExitManager::RegisterCallback` in `AddGLNativeLibrary`. Libraries are
//!   unloaded by `UnloadGLNativeLibraries` only.
//! - `DCHECK`s, and the `base::UmaHistogram*` calls.
//! - `GLSurface` subclasses, and the `GLContext` that uses them, in other
//!   files. The default methods of [`gl_surface::GlSurface`] are the base
//!   class's own.
//! - The `#include` of `gl_bindings_api_autogen_gl.h` in `GLApi`, `NoContextGLApi`
//!   and the other API classes. Their methods are the generated ones.
//! - `GLSurface::AsWeakPtr` is [`gl_surface::as_weak_ptr`], which takes the
//!   shared surface. The C++ `base::WeakPtrFactory` is a [`gl_surface::GlSurfaceBase`].
//!
//! ## Tests not ported
//!
//! - `gpu_timing_unittest.cc`: the four tests are ported on a fake
//!   [`ui_gl_s1::gpu_timing::GpuTimingGl`] with the behaviour of `GPUTimingFake`.
//!   The mock expectations of the C++ (`EXPECT_CALL` on the GL calls) are not
//!   checked, and the test does not create a `GLContextStub` or a
//!   `GLSurfaceStub`. The `GL_GPU_DISJOINT_EXT` query that the C++ fixture
//!   expects at creation is not made, since `create_gpu_timing` makes no GL call.
//! - In `FakeTimerTest`, the part that sets an empty CPU time callback and
//!   checks that the real clock is used. `ui-gl-s1` has no way to clear the
//!   callback, so that part is not checked.
//!
//! ## Differences from the C++
//!
//! - The global state of C++ (the current implementation, the loaded
//!   libraries, the function lookup, the null draw flag, the no-context state and
//!   the current surface) is per thread here. Tests on several threads do not
//!   share it.
//! - `GLSurface` is a trait, and its virtual methods that are called on an
//!   object held by `Rc` take `&self`. Subclasses keep their state in cells.
//! - `GLSurface::GetCurrent`, `SetCurrent` and `ClearCurrent` are functions
//!   [`gl_surface::get_current`], [`gl_surface::set_current`] and
//!   [`gl_surface::clear_current`], which keep the current surface in this crate.
//!   `gl_context` in `ui-gl-s1` keeps its own current surface, and its setter is
//!   private, so the two are not joined.
//! - The `~GLSurface` `CHECK` is an `assert!` in the `Drop` of
//!   [`gl_surface::GlSurfaceBase`], with `# Panics` in its documentation. It is
//!   skipped while a panic is unwinding. A surface that is current is held by
//!   the current-surface state, so it cannot be dropped while it is current.
//! - `GLImplementation` is the full enum of `gl_implementation.h`. The reduced
//!   `GlImplementation` of `ui-gl-s1` is not used here.
//! - `GLImplementationParts` has no `operator==` with another type. The methods
//!   [`gl_implementation::GlImplementationParts::equals_angle`] and
//!   [`gl_implementation::GlImplementationParts::equals_gl`] do that.
//! - `GetRequestableGLExtensionsFromCurrentContext` and
//!   `GetGLExtensionsFromCurrentContext` return owned strings and sets, since the
//!   C++ set borrows the string.
//! - `RealGLApi` state that the C++ keeps as a null pointer until it is set, such
//!   as the version, starts with the default value until it is set.
//! - A call to the driver before `RealGLApi::initialize` does nothing and returns
//!   zero, where C++ dereferences a null pointer.
//! - The `CHECK`s of the real API, such as the one in `gen_textures_fn`, are
//!   `assert!`s, with `# Panics` in their documentation.
//! - An unexpected type for `GL_RED_EXT` or `GL_RG_EXT` in `GetTexInternalFormat`
//!   keeps the format, where C++ hits `NOTREACHED`.
//! - `TerminateFrame` does not call a null function, where C++ calls it.
//! - The `RUNNING_UNDER_RR` check is read with `std::env::var_os`, and the
//!   Linux and ChromeOS condition is `cfg!(target_os = "linux")`.
//! - `GetTexInternalFormat` and the other conversions take the `GLenum` and
//!   `GLint` values as `u32` and `i32`, as the Rust GL bindings do.
//! - The GL enum values that the code uses, such as `GL_EXTENSIONS` and
//!   `GL_REQUESTABLE_EXTENSIONS_ANGLE`, are not in the C++ slice. They are the
//!   standard GL and ANGLE values, and the slice does not check them.

pub mod gl_gl_api_implementation;
pub mod gl_implementation;
pub mod gl_surface;
pub mod trace_util;

#[cfg(test)]
mod gpu_timing_unittest;
