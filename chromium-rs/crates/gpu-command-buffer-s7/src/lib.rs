// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Service side of the GPU command buffer: query manager, virtual GL contexts,
//! service font manager, shader translator cache, and the small shared image
//! helpers.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `gpu/command_buffer/service/query_manager.h` and `.cc`
//! - `gpu/command_buffer/service/gl_state_restorer_impl.h` and `.cc`
//! - `gpu/command_buffer/service/gl_context_virtual.h` and `.cc`
//! - `gpu/command_buffer/service/retaining_one_shot_timer_holder.h` and `.cc`
//! - `gpu/command_buffer/service/service_font_manager.h` and `.cc`
//! - `gpu/command_buffer/service/shader_translator_cache.h` and `.cc`
//! - `gpu/command_buffer/service/shared_image/backing_access_tracker.h` and `.cc`
//! - `gpu/command_buffer/service/shared_image/shared_image_copy_strategy.h` and `.cc`
//! - `gpu/command_buffer/service/shared_image/shared_image_pool_service.h` and `.cc`
//! - `gpu/command_buffer/service/stream_texture_shared_image_interface.h`
//!
//! Unit tests ported: `backing_access_tracker_unittest.cc` (4 tests),
//! `retaining_one_shot_timer_holder_unittest.cc` (2 tests),
//! `query_manager_unittest.cc` (15 tests) and
//! `gl_context_virtual_unittest.cc` (3 tests).
//!
//! `shader_translator_cache_unittest.cc` (1 test) is ported with a two-field
//! stand-in for `ShBuiltInResources`. The real struct is ANGLE's
//! `sh::ShBuiltInResources`, from `third_party/angle`. No crate in the
//! workspace ports it, so the test cannot use it. The C++ test also `memset`s
//! the struct to check that its padding does not change equality. That cannot
//! be expressed in Rust: the stand-in has no padding bytes, and the fields are
//! compared directly.
//!
//! The query tests run on test-only fakes in `src/query_manager/tests`:
//! `FakeGl` for the GL calls, `FakeDecoder` for the shared memory and the GL
//! error, and the GLES2 query kinds in `src/query_manager/tests/gles2.rs`. The
//! kinds use the [`query_manager::QueryKind`] hook of the production query
//! manager. `GLES2QueryManager` and `gles2_query_manager.cc` are not ported as
//! a crate, so the kinds are written for the tests only. `AsyncReadPixels`
//! completion and the `PauseQueries` flush workaround are not ported in this
//! test layer, since no test uses them.
//!
//! The `gl_context_virtual` tests run on `BaseContextStub`, a fake of
//! `gl::GLContextStub`, since `gl_context_stub.cc` is in no slice. The GL
//! answers come from `FakeRealApi`, and the decoder is `MockDecoder`, which
//! implements `GlContextVirtualDelegate`.
//!
//! ## Tests not ported
//!
//! None. Every test of `query_manager_unittest.cc` and
//! `gl_context_virtual_unittest.cc` is ported as listed above.
//!
//! ## Not ported
//!
//! - `GLContextVirtual::FlushForDriverCrashWorkaround` is only on macOS.
//! - `ServiceFontManager` `DCHECK_IS_ON()` branch of `notifyCacheMiss`, which
//!   reports the miss as `NOTREACHED()`.
//! - `SharedImagePoolService` keeps no `SharedImageFactory*`, since the factory
//!   is not ported and this file does not use it.
//! - `StreamTextureSharedImageInterface` implementations, which are elsewhere.
//!
//! ## Differences from the C++
//!
//! - `Query` holds its `QueryManager` weakly, and the manager is passed to the
//!   query methods that need it. The GL calls, fences and the clock are the
//!   [`query_manager::QueryEnvironment`] trait.
//! - `GLContextVirtual` keeps its real context until it is dropped. The
//!   `OnContextWillDestroy()` observers are told by
//!   `GlContext::notify_will_destroy`, which the owner calls first.
//! - `GLStateRestorerImpl::RestoreState` gets the previous restorer through
//!   `ui_gl_s1::GlStateRestorer::as_any`, and downcasts it to its own type. When
//!   the previous restorer has another decoder, its context state is passed on,
//!   as the C++ does. When it has the same decoder, `None` is passed, so the
//!   decoder restores all of its state. The decoder uses the previous state only
//!   to skip restores that are already in place, so only the number of GL calls
//!   differs. The final GL state is the same. A previous
//!   restorer that is not a `GLStateRestorerImpl` gives `None`.
//! - `GLStateRestorerImpl::GetContextState` is the `context_state` helper of
//!   `gl_state_restorer_impl.rs`. It returns the decoder's context state, as the
//!   C++ returns a pointer into the decoder.
//! - `ServiceFontManager` runs on one thread, with `Rc` and `RefCell` in place
//!   of the C++ lock. The buffers that it reads are `Rc`s. It reads the
//!   deserialized bytes from a slice, not from volatile shared memory.
//! - `ShaderTranslatorCache` keeps its translators weakly and removes an entry
//!   when its translator is dropped. A translator whose `init` fails is dropped
//!   at once and is not cached. The cache key compares fields, not the bytes of
//!   the struct.
//! - `RetainingOneShotTimerHolder` takes its timer, task runner and clock as
//!   traits, since `base::RetainingOneShotTimer` is not in `chromium-base`.
//! - `GLContextVirtual::GetGLVersion`, `GetGLRenderer` and
//!   `CreateGPUTimingClient` are methods of [`gl_context_virtual::GlContextVirtual`].
//!   `ui_gl_s1::GlContext` does not call the platform part for them. It answers
//!   from its own GL API, which is set once this context has been made current.
//!   Before that the answers are empty, where the C++ gets them from the shared
//!   context.
//! - `GLContextVirtual::Destroy()` is `GlContextImpl::on_drop`. It calls
//!   `OnReleaseVirtuallyCurrent(this)` on the shared context, then drops the
//!   shared context. `GlContext` calls `on_drop` before it drops the platform
//!   part, so the shared context does not keep this context as its current one.
//! - The query-result enums `GL_QUERY_RESULT_EXT` (0x8866) and
//!   `GL_QUERY_RESULT_AVAILABLE_EXT` (0x8867) are typed from GL ES 3.0. No header
//!   of the source tree defines them. `ui/gl/gl_enums_implementation_autogen.h`
//!   lists both names next to the values 0x8866 and 0x8867, which agrees.
//! - `ServiceFontManager::Handle::IsLocked` is compiled only for tests. No C++
//!   code outside the handle calls the C++ method either.
//! - `GL_UNKNOWN_CONTEXT_RESET_EXT` is 0x8255. That value was compared with
//!   `GL_UNKNOWN_CONTEXT_RESET_ARB` in `gpu/GLES2/gl2extchromium.h`. The `_EXT`
//!   name is not defined in the source tree.
//! - `BackingAccessTracker` and the `LOG(ERROR)` messages are left out.

pub mod gl_context_virtual;
pub mod gl_state_restorer_impl;
pub mod query_manager;
pub mod retaining_one_shot_timer_holder;
pub mod service_font_manager;
pub mod shader_translator_cache;
pub mod shared_image;
pub mod stream_texture_shared_image_interface;
