// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's gpu/command_buffer/service and of files
//! from remoting/base.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files
//!
//! gpu/command_buffer/service:
//!
//! - `graphite_shared_context.h` and `.cc`: [`graphite_shared_context`]
//! - `shared_image/dawn_shared_texture_cache.h` and `.cc`: [`shared_image::dawn_shared_texture_cache`]
//! - `shared_image/end_access_state.h` and `.cc`: [`shared_image::end_access_state`]
//! - `shared_memory_region_wrapper.h` and `.cc`: [`shared_memory_region_wrapper`]
//! - `shared_image/shared_memory_image_backing_factory.h` and `.cc`: the checks
//!   and the handle creation, in [`shared_image::shared_memory_image_backing_factory`]
//!
//! remoting/base:
//!
//! - `capabilities.h` and `.cc`: [`capabilities`]
//! - `cpu_utils.h` and `.cc`: [`cpu_utils`]
//! - `oauth_token_getter_proxy.h` and `.cc`: [`oauth_token_getter_proxy`]
//! - `passthrough_oauth_token_getter.h` and `.cc`: [`passthrough_oauth_token_getter`]
//! - `secure_file_reader.h` and `.cc`: [`secure_file_reader`]
//! - `weighted_samples.h` and `.cc`: [`weighted_samples`]
//!
//! ## Not ported
//!
//! - Export macros (`COMPONENT_EXPORT` and similar), and the friend and
//!   annotation macros.
//! - `LOG`, `CHECK`, `DLOG` and `TRACE` output. Messages that C++ logs are
//!   dropped, except for the assertions noted below.
//! - Crash keys. The Graphite error message is not recorded in a crash key.
//! - The thread-safe wrappers and locks of the Graphite context:
//!   `CreateFinishedProcThreadSafe`, `CreateAsyncReadContextThreadSafe`,
//!   `ReadPixelsCallbackThreadSafe`, `AutoLock`, and the `AutoReset` of the
//!   thread-safety flag. The Rust context runs on one thread, so
//!   `is_thread_safe` is always reported from the options it was built with
//!   and does not change the behavior.
//! - The Windows-only check for `E_OUTOFMEMORY` in
//!   `AsyncShaderCompilesFailed`. The Rust port never runs on Windows.
//! - The class `SharedMemoryImageBackingFactory`: its constructor and
//!   destructor, its two `CreateSharedImage` methods and `GetBackingType`. The
//!   two `CreateSharedImage` methods make a `SharedMemoryImageBacking`, and the
//!   base class `SharedImageBackingFactory` is not ported by any crate. The
//!   static checks, `CreateGpuMemoryBufferHandle`, and `IsSupported` are
//!   ported as functions in [`shared_image::shared_memory_image_backing_factory`].
//!   `SharedImageBackingFactory::CanCreateSharedImage` is ported there too, as
//!   `can_create_shared_image`, which takes the valid usages as an argument.
//! - The reply hop of `OAuthTokenGetterProxy` (`ResolveCallback`). The callback
//!   runs on the calling thread, and the one-argument constructor that takes the
//!   current sequence's task runner is not ported.
//! - Skia, Graphite, Dawn, Mojo and similar types. They are traits the caller
//!   implements, such as [`graphite_shared_context::GraphiteContext`] and
//!   [`shared_image::dawn_shared_texture_cache::DawnObjects`].
//! - The `ReadRequest` overloads of `asyncRescaleAndReadPixels`. The Rust port
//!   has one method, which takes a [`graphite_shared_context::ReadRequest`] that
//!   holds the RGB, YUV420 or YUVA420 request.
//!
//! ## Tests not ported
//!
//! - `GraphiteSharedContextTest.ConcurrentAccess` starts threads that use the
//!   context at once. The context is not `Send`, so the port runs the calls of
//!   both threads one after the other, in
//!   `concurrent_access_runs_on_one_thread`. That checks the results, but not
//!   the concurrency.
//! - `GraphiteSharedContextTest.AsyncShaderCompilesFailedOutOfMemory` tests the
//!   Windows-only `E_OUTOFMEMORY` branch, which is not ported.
//! - The tests of `OAuthTokenGetterProxy` that make their calls on a second
//!   thread run the same calls on the one task queue of the port. The
//!   `CallWithTokenOnRunnerThread` and `InvalidateCacheOnRunnerThread` tests
//!   are `call_with_token_on_runner_queue` and `invalidate_cache_on_runner_queue`.
//!   The `...AfterTokenGetterDestroyed_callsSilentlyDropped` tests, one for
//!   each of the two calls on the main thread and on the runner thread, are
//!   covered by `call_with_token_after_token_getter_destroyed_is_silently_dropped`
//!   and `invalidate_cache_after_token_getter_destroyed_is_silently_dropped`.
//!   Each of these pairs checks the same behavior on one queue.
//!
//! ## Differences from the C++
//!
//! - `has_capability` and `intersect_capabilities` work on byte slices, split on
//!   a single space, and do not need the strings to be UTF-8.
//! - The shared memory wrapper takes a [`shared_memory_region_wrapper::SharedMemoryMapper`]
//!   in `initialize`, so the mapping is supplied by the caller. `get_memory`
//!   returns an empty slice for a bad plane index, and `get_stride` returns 0.
//!   A plane whose size cannot be computed makes `initialize` return false,
//!   and the wrapper stays invalid.
//! - `GetWeakPtr()` is `get_weak_ptr(&Rc<Self>)`, the trait function of
//!   `OAuthTokenGetter`. The proxy or getter must be held in an `Rc`, and the
//!   weak pointer has the concrete type, not `dyn OAuthTokenGetter`.
//! - `OAuthTokenGetterProxy::call_with_token` and `invalidate_cache` borrow the
//!   wrapped getter while it runs. A callback that calls the same proxy again
//!   panics, where the C++ allows it. The getter takes `&mut self`, so the
//!   proxy cannot avoid the borrow.
//! - The `CHECK`s on the caller's `InsertRecordingInfo` (no semaphores, and a
//!   simulated status of success) are not needed: the Rust type has no such
//!   fields.
//! - `read_secure_file` opens paths through `/proc/self/fd`, since std has no
//!   `openat` with `O_NOFOLLOW`. The Linux constants are written out in the
//!   module, and `std::io::Error` text is used for error messages, so the text
//!   includes the OS error number.
//! - Graphite and Dawn objects are held through `Rc` and `RefCell`, not raw
//!   pointers and `std::unique_ptr`. `EndAccessState` asserts that it was
//!   applied when it is dropped, as the C++ destructor does with a CHECK, and
//!   it submits if the signal semaphore has not been submitted yet. Move
//!   assignment drops the old value. The C++ `operator=` checks the same thing,
//!   but overwrites the old value without that submit, so the Rust port may
//!   submit once more.
//! - The shared memory region is created by a caller-supplied
//!   [`shared_image::shared_memory_image_backing_factory::SharedMemoryRegionCreator`],
//!   since `base::UnsafeSharedMemoryRegion::Create` needs an operating system
//!   call and this crate has no `unsafe` code. The tests create regions as
//!   temporary files that are unlinked at once.
//! - `CreateGpuMemoryBufferHandle` returns an empty handle where the C++ CHECKs
//!   that the row size exists. The C++ `static_cast<uint32_t>` of the stride
//!   truncates, and the port does the same.
//! - Callbacks are `Box<dyn FnOnce>`. A read callback is not run when the
//!   context is lost, as in C++.
//! - The Graphite tests run against a fake context, `test_support::FakeContext`
//!   in `graphite_shared_context`, since no Skia or Dawn is in this tree. The
//!   fake counts the commands of each recording, and runs the finished procs
//!   and read callbacks at a submit that waits. The tests check the submit
//!   policy, the callbacks, and the status handling of the wrapper, not the GPU.
//! - `DawnSharedTextureCache` is owned by its user. It is not reference counted,
//!   as the C++ `base::RefCountedThreadSafe` is.
//! - `ScopedSimdMemoryAlignmentForTesting` sets the alignment for the current
//!   thread only, and the C++ global is process-wide.
//! - `PassthroughOAuthTokenGetter` posts its callbacks to the task queue given
//!   to its constructors. The C++ posts to the current default sequence, and its
//!   default constructor does not take a queue.
//! - The `O_DIRECTORY` and `O_NOFOLLOW` values of `secure_file_reader` were not
//!   compared with a kernel header in the source tree, for any architecture,
//!   including aarch64.

pub mod capabilities;
pub mod cpu_utils;
pub mod graphite_shared_context;
pub mod oauth_token_getter_proxy;
pub mod passthrough_oauth_token_getter;
pub mod secure_file_reader;
pub mod shared_image;
pub mod shared_memory_region_wrapper;
pub mod weighted_samples;
