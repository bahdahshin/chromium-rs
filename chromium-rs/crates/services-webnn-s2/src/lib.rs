// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of parts of Chromium's `services/webnn/public/cpp`, `services/webnn`
//! (ORT model editor and TFLite buffer content), and two files of
//! `services/network` (shared dictionary writer, throttling upload stream, and
//! the enum stringifier).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/webnn/public/cpp/context_properties.{h,cc}`:
//!   [`context_properties`]
//! - `services/webnn/public/cpp/operand_descriptor.{h,cc}`:
//!   [`operand_descriptor`]
//! - `services/webnn/public/cpp/supported_data_types.h`:
//!   [`supported_data_types`]
//! - `services/webnn/public/cpp/supported_tensors.h`: [`supported_tensors`]
//! - `services/webnn/sequence_deleter.{h,cc}`: [`sequence_deleter`]
//! - `services/webnn/ort/model_editor.{h,cc}`: [`model_editor`]
//! - `services/webnn/tflite/buffer_content_tflite.{h,cc}`:
//!   [`buffer_content_tflite`]
//! - `services/network/shared_dictionary/shared_dictionary_writer_in_memory.{h,cc}`:
//!   [`shared_dictionary_writer_in_memory`]
//! - `services/network/throttling/throttling_upload_data_stream.{h,cc}`:
//!   [`throttling_upload_data_stream`], in part
//! - `services/network/stringify_enum.h`: [`stringify_enum`], in part
//!
//! The headers that the files need and that no crate has are taken as follows.
//! `webnn_constant_operand.h` is short, so it is ported whole, in
//! [`webnn_constant_operand`]. `webnn_errors.h`, `data_type_limits.h`,
//! `ort_data_type.h`, `ort_status.h`, `scoped_ort_types.h` and
//! `external_weights_manager.h` are taken as traits or type parameters, see the
//! differences below.
//!
//! ## Not ported
//!
//! - `services/network/throttling/throttling_upload_data_stream.cc`: the
//!   constructor, the destructor, `InitInternal`, `StreamInitCallback`,
//!   `ReadInternal`, `StreamReadCallback`, `ThrottleCallback` and
//!   `ResetInternal`. Their callbacks complete the stream that owns them, by
//!   calling `OnInitCompleted` and `OnReadCompleted` on the base. The Rust
//!   `net::UploadDataStream` owns its state by value, and a callback that runs
//!   later cannot reach it, so these functions have no port. The constructor also
//!   binds the throttle callback to the stream. Only `IsInMemory`, `SetInterceptor`
//!   and the decision of `ThrottleRead` are ported, in
//!   [`throttling_upload_data_stream`].
//! - `services/network/stringify_enum.h`: `MaxValue` and `GetEnumName`. The C++
//!   reads the names of the enum values from the text of the compiler's function
//!   name (`PRETTY_FUNCTION`), and Rust has no such text. `ExtractStringView`,
//!   `EnumTable::ValueName`, `EnumTable::MakeExtractStringViewTuple` and
//!   `EnumTable::MakeStringViewArrayFromTuple` only copy those names into the
//!   binary. The names are now written by hand, with [`enum_names!`]. Also
//!   `StreamEnumValueTo` uses the table only, and not the `operator<<` that an enum
//!   may define.
//! - `services/webnn/ort/model_editor.cc`: the ORT calls. They are the
//!   [`model_editor::OrtBackend`] trait, which the caller implements over the ONNX
//!   Runtime C API. The `WebnnToOnnxDataType` and `WebnnToOnnxShape` functions of
//!   `ort_data_type.cc` are methods of that trait too.
//! - `services/webnn/tflite/buffer_content_tflite.cc`: the Dawn calls are the
//!   [`buffer_content_tflite::DawnProcs`] trait. The `LOG(ERROR)` lines are not
//!   written, and the `DCHECK_CALLED_ON_VALID_SEQUENCE` checks are not made. The
//!   `AlignedCalloc` of TFLite is a `Vec`, see the differences below.
//!
//! ## Tests not ported
//!
//! - `services/network/stringify_enum_unittest.cc`, 4 tests: `TestMany`,
//!   `TestStreamingRefTypes`, `NoImplicitConversions` (a typed test with 9
//!   instances, one per integer type), and `GetEnumValueName`. `TestMany` and `GetEnumValueName` check the
//!   names that the C++ derives from the compiler's function name, which
//!   [`stringify_enum`] does not derive. `TestStreamingRefTypes` and
//!   `NoImplicitConversions` test which `operator<<` the C++ overload resolution
//!   picks for lvalues and rvalues, and for integer types, and the Rust port has
//!   no such overloads. The table lookup and the `Unknown (n)` output are tested
//!   in [`stringify_enum`].
//! - `services/network/shared_dictionary/shared_dictionary_writer_in_memory_unittest.cc`:
//!   all 6 tests are ported in [`shared_dictionary_writer_in_memory`].
//!
//! ## Differences from the C++
//!
//! - `context_properties`: `ContextProperties` is generic over its
//!   `data_type_limits`. The C++ `operator==` does not compare
//!   `batch_normalization_axis`, and this port keeps that. The
//!   `DefaultConstruct` constructor leaves the enums at their first value and the
//!   limit at zero, where the C++ leaves them uninitialized.
//! - `operand_descriptor`: the error messages of `webnn_errors.h` are the
//!   [`operand_descriptor::WebNnErrors`] trait. `OperandDataType::kMinValue` and
//!   `kMaxValue` are associated constants. The C++ `CHECK`s are `assert!`s with a
//!   `# Panics` note, and the `ValueOrDie` of `PackedByteLength` is a `panic!`.
//! - `supported_data_types`: `base::EnumSet` is a bit set of 16 bits. The
//!   `DataTypeConstraint` constants keep the C++ names, in SCREAMING_SNAKE_CASE.
//! - `sequence_deleter`: `RunsTasksInCurrentSequence` and `DeleteSoon` are the
//!   [`sequence_deleter::SequencedTaskRunner`] trait, because the task queue of
//!   `chromium-base` does not say which sequence is current.
//! - `model_editor`: the `base::cstring_view` names are `&str`, and each name is
//!   cut at its first NUL before it is used, as `c_str()` cuts it. The
//!   `base::flat_map` of the operand names keeps the first of two equal keys, as
//!   `flat_tree` does. The `ExternalWeightsManager` is the
//!   [`model_editor::ExternalWeightsManager`] trait. The fields of `ModelInfo`
//!   and `ModelEditor` are declared in the reverse of the C++ order, because Rust
//!   drops fields in the order they are declared. So the model and the graph are
//!   dropped before the external weights manager, as the C++ destroys them. The
//!   `CHECK_STATUS` on a failed ORT call is a `panic!`, as `LOG(FATAL)` is.
//! - `buffer_content_tflite`: the host allocation is a `Vec<u8>`, with
//!   `XNN_EXTRA_BYTES` taken as zero, since the XNNPACK build flag is not in the
//!   source tree. The mapped range is copied out of the mapping, see the module
//!   documentation.
//! - `shared_dictionary_writer_in_memory`: the writer is owned, not reference
//!   counted, and its abort callback runs when it is dropped. The UMA histogram is
//!   recorded into a [`chromium_base::metrics::Histograms`] passed in, and its
//!   bucket limits are not kept. The hash starts with the `Primitives` passed in,
//!   since `crypto_s1` takes the primitives as an argument.
//! - `throttling_upload_data_stream`: the throttle callback is an argument of
//!   `throttle_read`, not a member bound to the stream.
//!
//! The `#[allow]` below is the one of the other ports: the names of the C++ are
//! kept, including the methods `Append` and `Finish`, which are not in snake case.

#![allow(non_upper_case_globals, non_camel_case_types, non_snake_case)]

pub mod buffer_content_tflite;
pub mod context_properties;
pub mod model_editor;
pub mod operand_descriptor;
pub mod sequence_deleter;
pub mod shared_dictionary_writer_in_memory;
pub mod stringify_enum;
pub mod supported_data_types;
pub mod supported_tensors;
pub mod throttling_upload_data_stream;
pub mod webnn_constant_operand;

pub use stringify_enum::EnumNames;
