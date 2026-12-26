// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/trace_util.h` and `ui/gl/trace_util.cc`: the GUIDs that link the
//! memory dumps of GL objects across processes.
//!
//! The C++ prints the IDs with `base::StringPrintf`. The texture and
//! renderbuffer IDs are printed with `%d`, so they are converted to `i32` as C
//! does, and a large ID is printed negative.

use gpu_command_buffer_client_s1::shared_image_trace_utils::MemoryAllocatorDumpGuid;

/// `GetGLTextureClientGUIDForTracing`.
pub fn get_gl_texture_client_guid_for_tracing(
    context_group_tracing_id: u64,
    texture_id: u32,
) -> MemoryAllocatorDumpGuid {
    MemoryAllocatorDumpGuid::from_name(&format!(
        "gl-texture-client-x-process/{:x}/{}",
        context_group_tracing_id, texture_id as i32
    ))
}

/// `GetGLBufferGUIDForTracing`.
pub fn get_gl_buffer_guid_for_tracing(
    context_group_tracing_id: u64,
    buffer_id: u32,
) -> MemoryAllocatorDumpGuid {
    MemoryAllocatorDumpGuid::from_name(&format!(
        "gl-buffer-x-process/{:x}/{}",
        context_group_tracing_id, buffer_id as i32
    ))
}

/// `GetGLRenderbufferGUIDForTracing`.
pub fn get_gl_renderbuffer_guid_for_tracing(
    context_group_tracing_id: u64,
    renderbuffer_id: u32,
) -> MemoryAllocatorDumpGuid {
    MemoryAllocatorDumpGuid::from_name(&format!(
        "gl-renderbuffer-x-process/{:x}/{}",
        context_group_tracing_id, renderbuffer_id as i32
    ))
}

/// `GetGLTextureRasterGUIDForTracing`.
pub fn get_gl_texture_raster_guid_for_tracing(texture_id: u32) -> MemoryAllocatorDumpGuid {
    MemoryAllocatorDumpGuid::from_name(&format!(
        "gl-texture-raster-gpu-process/{}",
        texture_id as i32
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guids_use_the_names_of_the_c_format() {
        assert_eq!(
            get_gl_texture_client_guid_for_tracing(0x1f, 7),
            MemoryAllocatorDumpGuid::from_name("gl-texture-client-x-process/1f/7")
        );
        assert_eq!(
            get_gl_buffer_guid_for_tracing(0xabc, 9),
            MemoryAllocatorDumpGuid::from_name("gl-buffer-x-process/abc/9")
        );
        assert_eq!(
            get_gl_renderbuffer_guid_for_tracing(1, 2),
            MemoryAllocatorDumpGuid::from_name("gl-renderbuffer-x-process/1/2")
        );
        assert_eq!(
            get_gl_texture_raster_guid_for_tracing(5),
            MemoryAllocatorDumpGuid::from_name("gl-texture-raster-gpu-process/5")
        );
    }

    #[test]
    fn large_ids_are_printed_signed_as_with_percent_d() {
        assert_eq!(
            get_gl_texture_raster_guid_for_tracing(u32::MAX),
            MemoryAllocatorDumpGuid::from_name("gl-texture-raster-gpu-process/-1")
        );
    }

    #[test]
    fn the_four_kinds_of_guid_differ() {
        let texture = get_gl_texture_client_guid_for_tracing(1, 1);
        let buffer = get_gl_buffer_guid_for_tracing(1, 1);
        let renderbuffer = get_gl_renderbuffer_guid_for_tracing(1, 1);
        assert_ne!(texture, buffer);
        assert_ne!(buffer, renderbuffer);
    }
}
