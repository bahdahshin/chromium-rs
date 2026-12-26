// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Service side of the GPU command buffer: query manager, virtual GL contexts,
//! service font manager, shader translator cache, and the small shared image
//! helpers.
//!
//! ## State
//!
//! This crate has not been accepted, because 18 C++ tests are not ported, and
//! restoring the state does not use the state of the previous context.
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
//! `retaining_one_shot_timer_holder_unittest.cc` (2 tests) and
//! `shader_translator_cache_unittest.cc` (1 test). The last one uses a
//! two-field stand-in for `ShBuiltInResources`, and it does not check padding,
//! since the Rust struct has none.
//!
//! ## Tests not ported
//!
//! Every test below is missing. The reason is the same for each of the 15
//! `query_manager_unittest.cc` tests: `QueryManagerTest` creates its queries
//! with `GLES2QueryManager::CreateQuery`, and the targets it uses
//! (`GL_ANY_SAMPLES_PASSED_EXT`, `GL_TIME_ELAPSED_EXT`, `GL_TIMESTAMP_EXT`,
//! `GL_GET_ERROR_QUERY_CHROMIUM`) select the GLES2 query classes of
//! `gles2_query_manager.cc`. That file is not in this slice, and no crate ports
//! it. The GL mock (`GetQueryObjectuiv`, `GenQueries`, `DeleteQueries`) and
//! `MockGLES2Decoder` are not ported either. The Rust `QueryManager` has only
//! the base classes of `query_manager.cc`, so these tests cannot run on it.
//!
//! - `query_manager_unittest.cc`, `QueryManagerTest::Basic`
//! - `QueryManagerTest::Destroy`
//! - `QueryManagerTest::QueryBasic`
//! - `QueryManagerTest::ProcessPendingQuery`
//! - `QueryManagerTest::ProcessPendingQueries`
//! - `QueryManagerTest::ExitWithPendingQuery`
//! - `QueryManagerTimerQueryTest::TimeElapsedQuery`
//! - `QueryManagerTimerQueryTest::TimeElapsedPauseResume`
//! - `QueryManagerTimerQueryTest::TimeElapsedDisjoint`
//! - `QueryManagerTimerQueryTest::TimeStampQuery`
//! - `QueryManagerTimerQueryTest::TimeStampQueryPending`
//! - `QueryManagerTimerQueryTest::TimeStampDisjoint`
//! - `QueryManagerTimerQueryTest::DisjointContinualTest`
//! - `QueryManagerTest::GetErrorQuery`
//! - `QueryManagerTest::OcclusionQuery`
//!
//! - `gl_context_virtual_unittest.cc`, `GLContextVirtualTest::Reinitialize`
//! - `GLContextVirtualTest::CheckStickyGraphicsResetStatus`
//! - `GLContextVirtualTest::PauseTransformFeedbackOnSwitchToUninitialized`
//!
//! These three use `GpuServiceTest` with the GL mock (`GetError`,
//! `GetString`, `GetGraphicsResetStatusARB`) and `MockGLES2Decoder`, which are
//! not ported. The `GLContextStub` they use is in `ui-gl-s2`.
//!
//! ## Not ported
//!
//! - `GLContextVirtual::FlushForDriverCrashWorkaround` is only on macOS.
//! - `GLStateRestorerImpl::GetContextState`. It only gives the previous state
//!   to `RestoreState`, which is not ported; see the differences below.
//! - The `OnReleaseVirtuallyCurrent(this)` call of `GLContextVirtual::Destroy()`;
//!   see the differences below.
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
//! - `GLStateRestorerImpl::RestoreState` passes no previous state to the
//!   decoder. The `gl::GLStateRestorer` trait gives no way back to the
//!   restorer that holds the previous context state, so the decoder restores all
//!   of its state. This is the same as the C++ with no previous state.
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
//!   context. The C++ `OnReleaseVirtuallyCurrent(this)` call in `Destroy()` is
//!   not made; see the `Destroy` row of `PORTED.tsv`.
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
