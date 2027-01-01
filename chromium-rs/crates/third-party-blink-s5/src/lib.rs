// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's Blink renderer, in
//! `third_party/blink/renderer/core`, `modules` and `platform`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `core/editing/commands/editor_command_names.h`: [`editor_command_names`].
//! - `core/editing/finder/find_options.h`: [`find_options`].
//! - `core/editing/forward.h`: no code, as it only has forward declarations.
//! - `core/html/collection_type.h`: [`collection_type`].
//! - `core/layout/layout_invalidation_reason.h` and `.cc`:
//!   [`layout_invalidation_reason`].
//! - `core/loader/frame_loader_types.h`: [`frame_loader_types`].
//! - `core/view_transition/view_transition_skip_reason.h` and `.cc`:
//!   [`view_transition_skip_reason`].
//! - `modules/mediastream/video_track_adapter_settings.h` and `.cc`:
//!   [`video_track_adapter_settings`].
//! - `modules/peerconnection/peer_connection_features.h` and `.cc`:
//!   [`peer_connection_features`].
//! - `modules/webgl/webgl_extension_name.h`: [`webgl_extension_name`].
//! - `platform/audio/audio_channel.h` and `.cc`: [`audio_channel`].
//! - `platform/graphics/scrollbar_theme_settings.h` and `.cc`:
//!   [`scrollbar_theme_settings`].
//! - `platform/instrumentation/memory_coordinator/memory_consumer_registration.h`
//!   and `.cc`: [`memory_consumer_registration`].
//! - `platform/loader/mixed_content.h` and `.cc`: [`mixed_content`].
//! - `platform/mediastream/voice_isolation_effort_stats_accumulator.h` and
//!   `.cc`: [`voice_isolation_effort_stats_accumulator`].
//! - `platform/region_capture_crop_id.h` and `.cc`: [`region_capture_crop_id`].
//! - `platform/scheduler/common/blink_scheduler_single_thread_task_runner.h`
//!   and `.cc`: [`blink_scheduler_single_thread_task_runner`].
//! - `platform/scheduler/common/process_time_override_coordinator.h` and `.cc`:
//!   [`process_time_override_coordinator`].
//! - `platform/scheduler/common/scheduler_helper.h` and `.cc`:
//!   [`scheduler_helper`].
//! - `platform/wtf/dynamic_annotations.h` and `.cc`: [`dynamic_annotations`].
//!
//! ## Not ported
//!
//! - `forward.h` has only forward declarations, which Rust does not need.
//! - The dynamic annotation functions of `dynamic_annotations.cc` are compiled
//!   only with `DYNAMIC_ANNOTATIONS_ENABLED`, which this port does not define.
//!   The macro of the header expands to nothing, as it does in that build.
//! - The thread checks are kept as a thread id, in debug builds. The sequence
//!   checker, logging and tracing of the C++ are left out.
//!
//! ## Tests not ported
//!
//! No C++ test is left out. The 28 tests of the five test files are ported:
//!
//! - `region_capture_crop_id_test.cc`: 3 tests. The C++ checks that each
//!   `base::Uuid` is valid. A UUID is text in this port, see below.
//! - `voice_isolation_effort_stats_accumulator_test.cc`: 11 tests.
//! - `blink_scheduler_single_thread_task_runner_unittest.cc`: 6 tests. They run
//!   on a fake task queue, with no `TaskEnvironment` and no real thread. The
//!   "thread that has shut down" of the last test is a queue that does not
//!   belong to the current thread.
//! - `process_time_override_coordinator_unittest.cc`: 2 tests. They check the
//!   overridden clock with [`ProcessTimeOverrideCoordinator::current_time`] and
//!   [`ProcessTimeOverrideCoordinator::current_ticks`], where the C++ checks
//!   `base::Time::Now()` and `base::TimeTicks::Now()`. The clock is not global
//!   here, see below.
//! - `scheduler_helper_unittest.cc`: 6 tests, on a fake sequence manager.
//!
//! ## Differences from the C++
//!
//! - `base::Uuid` is not in any crate. [`region_capture_crop_id`] takes and
//!   returns a UUID as its lowercase text, with the empty text for the empty
//!   UUID. The text is not checked for being a valid UUID.
//! - `base::Location`, `base::SingleThreadTaskRunner`, `base::DelayedTaskHandle`
//!   and `base::sequence_manager::SequenceManager` are not in any crate. The
//!   small parts that the ports call are defined in their modules, as traits
//!   and plain types.
//! - `ProcessTimeOverrideCoordinator` keeps one instance per thread. It does
//!   not install a global clock override, because `chromium_base::time` has
//!   no global clock. The overridden clock is read with `current_time` and
//!   `current_ticks`. `create_override` returns an `Rc`, and the coordinator
//!   holds only a `Weak` to it; the override ends when the last `Rc` is
//!   dropped.
//! - Callbacks of the coordinator run after its state is released, so they may
//!   call back into it. The C++ runs them while its lock is held.
//! - The settings of `ScrollbarThemeSettings` are per thread, and the list of
//!   friend classes is not enforced.
//! - `MemoryConsumerRegistration` is generic over the registration. The caller
//!   creates the `base::AsyncMemoryConsumerRegistration` and passes it to `new`.
//!   Dropping it before `dispose` panics, as the C++ CHECK does.
//! - `MixedContentContextType` is defined in [`mixed_content`], because the
//!   mojom enum is not in `chromium-mojom`.
//! - `VideoTrackAdapterSettings::target_width` and `target_height` return 0
//!   when no target size is set. The C++ DCHECKs that a size is set, and the
//!   port checks it with `debug_assert!`.
//! - `AudioChannel` borrows the external storage given to `set` for its
//!   lifetime. `resize_smaller` panics when it is asked to grow. `scale` and
//!   `sum_from` work in place, with one loop over the samples,
//!   instead of passing the same buffer to `vector_math` twice.
//! - The C++ CHECK and NOTREACHED calls are `assert!` and `unreachable!`, with
//!   a `# Panics` note where the caller can reach them.
//! - `SchedulerHelper` keeps a `SequenceManager` trait object, which it shares
//!   instead of owning a raw pointer. Queue priorities are passed as `i32`.
//!   Its shutdown, nested run loop and observer calls are the same as in the C++.
//! - `DeleteHelper` leaks an object that cannot be deleted by forgetting its
//!   deleter, as the C++ leaks it.
//! - The fake task queues of the tests do not model delays: every task is ready
//!   to run when it is posted.

pub mod audio_channel;
pub mod blink_scheduler_single_thread_task_runner;
pub mod collection_type;
pub mod dynamic_annotations;
pub mod editor_command_names;
pub mod find_options;
pub mod frame_loader_types;
pub mod layout_invalidation_reason;
pub mod memory_consumer_registration;
pub mod mixed_content;
pub mod peer_connection_features;
pub mod process_time_override_coordinator;
pub mod region_capture_crop_id;
pub mod scheduler_helper;
pub mod scrollbar_theme_settings;
pub mod video_track_adapter_settings;
pub mod view_transition_skip_reason;
pub mod voice_isolation_effort_stats_accumulator;
pub mod webgl_extension_name;
