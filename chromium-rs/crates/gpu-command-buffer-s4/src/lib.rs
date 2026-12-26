// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `gpu/command_buffer/client` and
//! `gpu/command_buffer/service` (slice 4): the ring buffer, the transfer buffer
//! and its copy helpers, the multi-draw manager, the shader translator, the
//! texture base, the copy of an image plane, and the Vulkan context provider
//! interface. Two blink headers with only an enum are also here.
//!
//! ## Files ported
//!
//! - `gpu/command_buffer/client/ring_buffer.h` and `.cc`: [`ring_buffer`]
//! - `gpu/command_buffer/client/transfer_buffer.h` and `.cc`:
//!   [`transfer_buffer`]
//! - `gpu/command_buffer/client/transfer_buffer_cmd_copy_helpers.h`:
//!   [`transfer_buffer_cmd_copy_helpers`]
//! - `gpu/command_buffer/service/multi_draw_manager.h` and `.cc`:
//!   [`multi_draw_manager`]
//! - `gpu/command_buffer/service/shader_translator.h` and `.cc`:
//!   [`shader_translator`]
//! - `gpu/command_buffer/service/texture_base.h` and `.cc`: [`texture_base`]
//! - `gpu/command_buffer/service/shared_image/copy_image_plane.h` and `.cc`:
//!   [`copy_image_plane`]
//! - `gpu/command_buffer/service/vulkan_context_provider.h`:
//!   [`vulkan_context_provider`]
//! - `third_party/blink/renderer/core/html/parser/parser_synchronization_policy.h`:
//!   [`parser_synchronization_policy`]
//! - `third_party/blink/renderer/modules/indexeddb/indexed_db.h`:
//!   [`indexed_db`]
//!
//! ## Not ported
//!
//! - `printing/backend/cups_weak_functions.h` is not ported. It declares a weak
//!   linker symbol for a CUPS function, and Rust has no weak symbols. The CUPS
//!   functions themselves are not in this crate.
//! - `ANGLE`'s compiler (`sh::Initialize`, `sh::ConstructCompiler`,
//!   `sh::Compile` and the other `sh::` calls) is a third-party library. It is
//!   the trait [`shader_translator::ShLibrary`], which the caller supplies.
//! - The Skia, Graphite, Vulkan and presentation types of
//!   `vulkan_context_provider.h` are the associated types of
//!   [`vulkan_context_provider::VulkanContextProvider`].
//! - `TRACE_EVENT0`, `base::FeatureList::IsEnabled` on the global list, and
//!   `DCHECK_IS_ON()`. The feature list is passed to
//!   [`transfer_buffer::TransferBuffer::with_feature_list`]. `DCHECK` is a
//!   `debug_assert!`.
//! - `sh::Finalize`, which the C++ calls at exit. The Rust statics are not
//!   destroyed at exit, so it is not called.
//! - `gpu/command_buffer/client/client_test_helper.h`, the mock command buffer
//!   of the C++ tests, which is not in this slice. Its role is played by the
//!   fake in the test module `test_support`.
//!
//! ## Tests not ported
//!
//! - `gpu/command_buffer/service/shader_translator_unittest.cc`: 9 of its 11
//!   test cases are not ported (`ValidVertexShader`, `InvalidVertexShader`,
//!   `ValidFragmentShader`, `InvalidFragmentShader`, `GetAttributes`,
//!   `GetUniforms`, `InvalidInterfaceBlocks`, `GetInterfaceBlocks`, and
//!   `ShaderTranslatorOutputVersionTest.HasCorrectOutputGLSLVersion` with its
//!   4 instances). Their expected values are what the ANGLE compiler makes of
//!   GLSL source text: whether a shader compiles, the attributes, uniforms and
//!   interface blocks it has, and the GLSL version it writes. This crate does
//!   not compute those, so the tests need the library. The part of this crate
//!   that copies the lists into maps by mapped name is checked by
//!   `translate_fills_the_maps_by_mapped_name`, with a fake library.
//!   `OutputVariablesInitializedForAllSpecs` and `OptionsString` are ported,
//!   with the fake library, because the options string is built here.
//! - `gpu/command_buffer/client/ring_buffer_test.cc` is not in this slice. Its
//!   tests are not ported here. The tests of [`ring_buffer`] are written from
//!   the C++ code of `ring_buffer.cc`.
//!
//! ## Differences from the C++
//!
//! - Allocations are [`ring_buffer::Span`]s, which hold an offset and a size,
//!   not pointers. The memory is read and written through the buffer, since
//!   `gpu::Buffer` is made of atomic words.
//! - The C++ `TransferBufferInterface` is a trait with the same methods, plus
//!   `buffer()`, which gives the memory. The scoped pointers hold it as
//!   `Rc<RefCell<dyn TransferBufferInterface>>`, and the helper as
//!   `Rc<RefCell<CommandBufferHelper>>`, in place of the raw pointers.
//! - `TransferBuffer::GetFreeSize()` and `GetFragmentedFreeSize()` take
//!   `&mut self`, because the ring buffer removes freed blocks as it reads them.
//! - `ScopedResultPtr<T>` and `ScopedTransferBufferArray<T>` do not give a
//!   reference to the memory. They read and write bytes. An element is written
//!   with its native-endian bytes.
//! - The copy helpers take a slice of [`transfer_buffer_cmd_copy_helpers::Layout`]
//!   in place of the variadic type list, which [`layouts!`] writes. Arrays are
//!   [`transfer_buffer_cmd_copy_helpers::CopyArray`] values.
//! - `MultiDrawManager::ResultData::indices` holds the pointer values as
//!   `usize`. The C++ `ResultData` has no default draw function, so here it is
//!   `DrawArrays` until a draw call sets it.
//! - `CopyImagePlane` takes slices for both overloads, so the bounds are checked
//!   where the C++ pointer overload leaves them to the caller.
//! - `libyuv::CopyPlane` is written in this crate, since it is a row copy.
//! - `TextureBase::GetType()` is the base implementation, and subclasses use
//!   [`texture_base::TextureTyped`].
//! - `indexed_db::CursorType` and `ParserSynchronizationPolicy` use Rust names
//!   for the enumerators.
//! - `ShaderTranslator::DestructionObserver::OnDestruct` does not get the
//!   translator as an argument, since the trait does not carry it. The
//!   observers are told in `Drop`. The compiler is released when its field is
//!   dropped, by the [`shader_translator::ShCompiler`] implementation.

pub mod copy_image_plane;
pub mod indexed_db;
pub mod multi_draw_manager;
pub mod parser_synchronization_policy;
pub mod ring_buffer;
pub mod shader_translator;
pub mod texture_base;
pub mod transfer_buffer;
pub mod transfer_buffer_cmd_copy_helpers;
pub mod vulkan_context_provider;

#[cfg(test)]
mod test_support;
