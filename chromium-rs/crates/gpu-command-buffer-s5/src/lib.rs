// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of `gpu/command_buffer/service` in this slice.
//!
//! ## Files
//!
//! - `gpu/command_buffer/service/gles2_cmd_decoder_passthrough_doer_prototypes.h`:
//!   [`gles2_cmd_decoder_passthrough_doer_prototypes`]
//! - `gpu/command_buffer/service/gpu_task_priority.h` and `.cc`:
//!   [`gpu_task_priority`]
//! - `gpu/command_buffer/service/graphite_image_provider.h` and `.cc`:
//!   [`graphite_image_provider`]
//! - `gpu/command_buffer/service/graphite_precompile.h` and `.cc`:
//!   [`graphite_precompile`]
//! - `gpu/command_buffer/service/logger.h` and `.cc`: [`logger`]
//!
//! ## Not ported
//!
//! - The export macros (`GPU_COMMAND_BUFFER_SERVICE_EXPORT`, `GPU_GLES2_EXPORT`):
//!   they only change symbol visibility.
//! - `LOG`, `LOG(ERROR)` and `CHECK` messages. `Logger` counts and passes on
//!   the messages, but does not write them to the process log. The
//!   `log_synthesized_gl_errors` setting is kept, and has no visible effect.
//!   A failed `CHECK` in `GraphiteImageProvider` is an `assert!`, with the
//!   message left out.
//! - Skia, Graphite and `SkTiledImageUtils`: [`graphite_image_provider::GraphiteImageBackend`]
//!   and [`graphite_precompile::PrecompileBackend`] stand for the calls that the
//!   files make. The caller supplies the implementation.
//! - `base::sequence_manager`: `PrioritySettings` and `SequenceManagerSettings`
//!   are small structs in [`gpu_task_priority`]. The builder is a struct
//!   literal. The sequence manager itself is not in the tree.
//! - `base::MessagePumpType`: no crate defines it yet, so the message pump type
//!   is a type parameter of [`gpu_task_priority::create_gpu_sequence_manager_settings`].
//! - The perfetto protobuf enum `SequenceManagerTask::Priority`: its Rust
//!   stand-in is [`gpu_task_priority::ProtoPriority`].
//! - `gpu::DisjointValueSync`: the GPU timer code is not ported, so it is the
//!   associated type `DisjointValueSync` of
//!   [`gles2_cmd_decoder_passthrough_doer_prototypes::PassthroughDoers`].
//! - `base::LRUCache`: not in `chromium-base`. The part that the image cache
//!   uses is written in [`graphite_image_provider`].
//! - The `kR_4_DS` render pass in `GraphitePerformPrecompilation`: no case uses
//!   it, so it is not built. Building it has no effect in C++.
//! - The defaulted and deleted special member functions, such as
//!   `ImageHolder` moves and the `Logger` copy constructor. Rust gives them
//!   by its own rules.
//!
//! ## Tests not ported
//!
//! - The slice has no C++ unit tests. The tests in this crate were written
//!   from the C++ code, and they cover each file.
//!
//! ## Differences from the C++
//!
//! - `gles2_cmd_decoder_passthrough_doer_prototypes`: the pointer parameters
//!   are slices and references. `GLsizei* length` may be null in C++, so it
//!   is an `Option`. `std::string` and `std::vector<uint8_t>` outputs are
//!   `Vec<u8>`, and names are bytes, not `str`.
//! - `gpu_task_priority`: `GpuTaskPriorityToProto` returns `None` for a value
//!   that is not a GPU priority, where the C++ calls `NOTREACHED()`. The
//!   queue priority is taken as a `u8`.
//! - `graphite_image_provider`: the clock and the UMA histograms are passed to
//!   the constructor, since there are no globals. `find_or_create` takes the
//!   recorder by reference, so a null recorder cannot be passed. Byte counts
//!   use wrapping arithmetic, as `size_t` does in C++.
//! - `graphite_precompile`: `DrawTypeFlags` has its own bit values. The
//!   backend maps them to Skia's values. The defaults of `PaintOptions`
//!   (`dither` false, `paint_color_is_opaque` true) are taken from Skia's
//!   headers as remembered, which this tree does not contain, so they are not
//!   checked.
//! - `logger`: `Logger` borrows the debug marker manager, where the C++ keeps a
//!   raw pointer that is never null. The command line is passed to the
//!   constructor, where the C++ reads the process command line.

// The trait methods take the C++ parameters one by one, as the GL commands do.
#[allow(clippy::too_many_arguments)]
pub mod gles2_cmd_decoder_passthrough_doer_prototypes;
pub mod gpu_task_priority;
pub mod graphite_image_provider;
pub mod graphite_precompile;
pub mod logger;
