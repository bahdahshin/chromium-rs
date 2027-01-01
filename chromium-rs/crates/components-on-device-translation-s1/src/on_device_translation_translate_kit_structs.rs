// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/on_device_translation/service/translate_kit_structs.h`.
//!
//! This is the binary interface between Chrome and the TranslateKit library,
//! which may be older or newer than Chrome. The layout of the types is kept as
//! in C (`#[repr(C)]`). The pointers are not owned. `std::uintptr_t` is `usize`.

use std::ffi::{c_char, c_void};

/// `TranslateKitLanguage`: a language code.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranslateKitLanguage {
    /// The language code. Not owned.
    pub language_code: *const c_char,
    /// The size of the language code string.
    pub language_code_size: usize,
}

/// `TranslateKitInputText`: the input text of a translation.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranslateKitInputText {
    /// The input text buffer. Not owned.
    pub input_text: *const c_char,
    /// The size of the input text buffer.
    pub input_text_size: usize,
}

/// `TranslateKitOutputText`: the output text of a translation.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranslateKitOutputText {
    /// The output text buffer. Not owned.
    pub buffer: *const c_char,
    /// The size of the output text buffer.
    pub buffer_size: usize,
}

/// `TranslateKitVersion`: the buffer that receives the version string.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranslateKitVersion {
    /// The buffer to store the version string to. Not owned.
    pub buffer: *mut c_char,
    /// The size of `buffer`.
    pub buffer_size: usize,
}

/// `TranslateKitSetLanguagePackagesArgs`: the language packages to set.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranslateKitSetLanguagePackagesArgs {
    /// A `chrome::on_device_translation::TranslateKitLanguagePackageConfig`
    /// serialized as a string. Not owned.
    pub package_config: *const c_char,
    /// The size of `package_config`.
    pub package_config_size: usize,
}

/// `FileExistsFn`: whether a file exists, and whether it is a directory.
pub type FileExistsFn = extern "C" fn(
    file_name: *const c_char,
    file_name_size: usize,
    is_directory: *mut bool,
    user_data: usize,
) -> bool;

/// `OpenForReadOnlyMemoryMapFn`: opens a file for a read-only memory map.
pub type OpenForReadOnlyMemoryMapFn =
    extern "C" fn(file_name: *const c_char, file_name_size: usize, user_data: usize) -> usize;

/// `DeleteReadOnlyMemoryRegionFn`: deletes a memory region that was opened.
pub type DeleteReadOnlyMemoryRegionFn = extern "C" fn(memory_map_ptr: usize, user_data: usize);

/// `ReadOnlyMemoryRegionDataFn`: the data of a memory region.
pub type ReadOnlyMemoryRegionDataFn =
    extern "C" fn(memory_map_ptr: usize, user_data: usize) -> *const c_void;

/// `ReadOnlyMemoryRegionLengthFn`: the length of a memory region.
pub type ReadOnlyMemoryRegionLengthFn =
    extern "C" fn(memory_map_ptr: usize, user_data: usize) -> u64;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_has_a_pointer_and_a_size() {
        assert_eq!(
            std::mem::size_of::<TranslateKitLanguage>(),
            2 * std::mem::size_of::<usize>()
        );
        assert_eq!(
            std::mem::size_of::<TranslateKitVersion>(),
            2 * std::mem::size_of::<usize>()
        );
    }
}
