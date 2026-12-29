// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium's `services/network`:
//!
//! - `public/cpp/address_list_mojom_traits.{h,cc}`
//! - `public/cpp/connection_endpoint_metadata_mojom_traits.{h,cc}`
//! - `public/cpp/file_enumeration_entry_mojom_traits.{h,cc}`
//! - `public/cpp/http_request_headers_mojom_traits.{h,cc}`
//! - `public/cpp/url_loader_factory_builder.{h,cc}`
//! - `public/cpp/websocket_utils.{h,cc}`
//! - `shared_dictionary/shared_dictionary_data_pipe_writer.{h,cc}`
//!
//! The mojom traits convert between the wire structs of `chromium-mojom` and
//! the `net` types. The C++ `Read` functions return `None` where they return
//! false. The C++ getters are functions with the same names.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The C++ `StructTraits` serialization itself. The bindings have no wire
//!   format, so the `from_mojom` functions read the mojom value directly.
//! - `mojo::FusePipes`. The bindings do not have it, see the differences below.
//! - The mojo data pipe itself. `shared_dictionary_data_pipe_writer` takes the
//!   two ends of the pipe, and the watchers, as traits. This crate has no
//!   implementation of them for the bindings, since the bindings' data pipe
//!   cannot be read in two phases.
//! - The C++ `NetworkContext` interface. The builder uses only
//!   `CreateURLLoaderFactory`, through [`url_loader_factory_builder::CreateURLLoaderFactory`].
//!
//! ## Tests not ported
//!
//! None. All 38 `TEST` and `TEST_F` cases of the five unit test files are
//! ported, with the same inputs and expected values, except as described under
//! "Differences from the C++".
//!
//! ## Differences from the C++
//!
//! - The `SerializeAndDeserialize` round trips of the mojom trait tests call
//!   the `from_mojom` function on the mojom value that the test builds.
//! - The file enumeration test uses the path `test_data/root` in place of the
//!   test data root of the C++ tree. It checks the same fields.
//! - The `to_mojom` functions return `None` for a name, path or header that is
//!   not valid UTF-8, since the mojom strings cannot hold it. The C++ sends the
//!   bytes.
//! - A file path is a `PathBuf`, and the mojom path is a `String`.
//! - The WebSocket protocols are byte strings, given as any byte slice.
//! - `URLLoaderFactoryBuilder` is built with the [`chromium_base::task::TaskQueue`]
//!   that its pipes use. `Finish<OutType>` is three methods: `finish` (a shared
//!   factory, the default), `finish_pending` and `finish_into_receiver`.
//!   Each takes a `url_loader_factory_builder::Terminal`, which is the C++
//!   `terminal_args`.
//! - `finish_into_receiver` binds the given receiver to a forwarder that calls
//!   the head of the chain, in place of `mojo::FusePipes`. The returned
//!   `Receiver` keeps the forwarder alive, so it must be kept.
//! - The C++ `CHECK`s of the builder are `assert!`s. A target network that is
//!   set on a builder whose terminal is an existing factory panics.
//! - The data pipe writer keeps the C++ order of operations and callbacks. A
//!   `BeginReadData` result other than `OK` or `FailedPrecondition` is
//!   `NOTREACHED` in the C++. Here the watcher is armed again and the writer
//!   waits. A `WriteData` result other than `OK` or `ShouldWait` ends the
//!   operation as failed. Once the writer has been released, the data that is
//!   still in the body is copied to the new pipe, but it is not appended to the
//!   `SharedDictionaryWriter`, since there is none.
//! - The writer's watcher callbacks hold a `Weak` reference to the writer's
//!   state, so a callback posted after the writer is gone does nothing.
//! - The builder tests wait with `TaskQueue::run_until_idle` in place of
//!   `base::RunLoop`.

pub mod address_list_mojom_traits;
pub mod connection_endpoint_metadata_mojom_traits;
pub mod file_enumeration_entry_mojom_traits;
pub mod http_request_headers_mojom_traits;
pub mod shared_dictionary_data_pipe_writer;
pub mod url_loader_factory_builder;
pub mod websocket_utils;
