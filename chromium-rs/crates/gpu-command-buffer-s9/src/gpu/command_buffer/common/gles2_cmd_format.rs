// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/gles2_cmd_format.h` and `.cc`.
//!
//! The structs are the wire formats of the buckets that the GPU service fills
//! in, and of the return data of the commands. Each is `#[repr(C)]`, and the
//! tests check the size and the offset of each field, as the `static_assert`s
//! of the C++ header do.
//!
//! Not ported: the `cmds` namespace, whose command structs come from
//! `gles2_cmd_format_autogen.h`, which no crate has. `QuerySync`, whose layout
//! is asserted in the C++ header, is defined in that same generated header.
//! `GetCommandName` needs `GLES2_COMMAND_LIST` from `gles2_cmd_ids_autogen.h`,
//! which no crate has either.

use std::sync::atomic::{AtomicU32, Ordering};

/// `GPU_COMMAND_BUFFER_ENTRY_ALIGNMENT` is 4 in the C++ header (the
/// `#pragma pack(push, 4)`). Every struct here has fields of 4 bytes, so the
/// natural layout is the packed one.
pub const COMMAND_BUFFER_ENTRY_ALIGNMENT: usize = 4;

/// `id_namespaces`: the ID namespaces of the client, with the numbers that
/// must not change.
pub mod id_namespaces {
    /// `SharedIdNamespaces`: IDs that contexts share.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[repr(i32)]
    pub enum SharedIdNamespaces {
        Buffers = 0,
        ProgramsAndShaders = 1,
        Renderbuffers = 2,
        Textures = 3,
        Samplers = 4,
        Syncs = 5,
        NumSharedIdNamespaces = 6,
    }

    /// `IdNamespaces`: IDs that are not shared.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[repr(i32)]
    pub enum IdNamespaces {
        Framebuffers = 0,
        Queries = 1,
        VertexArrays = 2,
        TransformFeedbacks = 3,
        GpuFences = 4,
        NumIdNamespaces = 5,
    }

    /// `kNumRangeIdNamespaces`.
    pub const NUM_RANGE_ID_NAMESPACES: i32 = 1;
}

/// `ProgramInput`: the data for one attrib or uniform from
/// `GetProgramInfoCHROMIUM`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct ProgramInput {
    /// The type (`GL_VEC3`, `GL_MAT3`, `GL_SAMPLER_2D`, and so on).
    pub r#type: u32,
    /// The size: how big the array is, for uniforms.
    pub size: i32,
    /// The offset from `ProgramInfoHeader` to `size` locations for uniforms,
    /// and to 1 location for attribs.
    pub location_offset: u32,
    /// The offset from `ProgramInfoHeader` to the start of the name.
    pub name_offset: u32,
    /// The length of the name.
    pub name_length: u32,
}

/// `kMaxCachedProgramInfoLogLength`: the largest program info log, in bytes,
/// excluding the NUL terminator, that is cached client side.
pub const MAX_CACHED_PROGRAM_INFO_LOG_LENGTH: u32 = 64 * 1024;

/// `kMaxCachedShaderInfoLogsTotalLength`: the total size of the shader info
/// logs bundled in one `GetProgramInfoCHROMIUM` response. It is below the 32
/// KiB first buffer of `ImplementationBase::GetBucketContents`.
pub const MAX_CACHED_SHADER_INFO_LOGS_TOTAL_LENGTH: u32 = 16 * 1024;

/// `ShaderInfoLogEntry`: an attached shader's info log in
/// `GetProgramInfoCHROMIUM`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct ShaderInfoLogEntry {
    pub shader_client_id: u32,
    /// The offset from `ProgramInfoHeader` to the log bytes. It must be at
    /// least the size of `ProgramInfoHeader`.
    pub info_log_offset: u32,
    /// The length of the log, excluding the NUL terminator.
    pub info_log_length: u32,
}

/// `ProgramInfoHeader`: the format of the bucket that
/// `GetProgramInfoCHROMIUM` fills in. `ProgramInput inputs[num_attribs +
/// num_uniforms]` follows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct ProgramInfoHeader {
    pub link_status: u32,
    pub num_attribs: u32,
    pub num_uniforms: u32,
    /// The offset from `ProgramInfoHeader` to the program info log, excluding
    /// the NUL terminator. 0 means the log was not included. Any offset of at
    /// least the header size means the log is present, possibly empty.
    pub info_log_offset: u32,
    pub info_log_length: u32,
    /// The offset from `ProgramInfoHeader` to the
    /// `ShaderInfoLogEntry[num_shader_info_logs]`. 0 means none were included.
    pub shader_info_logs_offset: u32,
    pub num_shader_info_logs: u32,
}

/// `UniformBlockInfo`: the data for one uniform block of
/// `GetUniformBlocksCHROMIUM`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct UniformBlockInfo {
    /// `UNIFORM_BLOCK_BINDING`.
    pub binding: u32,
    /// `UNIFORM_BLOCK_DATA_SIZE`.
    pub data_size: u32,
    /// The offset from `UniformBlocksHeader` to the start of the name.
    pub name_offset: u32,
    /// `UNIFORM_BLOCK_NAME_LENGTH`.
    pub name_length: u32,
    /// `UNIFORM_BLOCK_ACTIVE_UNIFORMS`.
    pub active_uniforms: u32,
    /// The offset from `UniformBlocksHeader` to the `active_uniforms` indices.
    pub active_uniform_offset: u32,
    /// `UNIFORM_BLOCK_REFERENDED_BY_VERTEX_SHADER`.
    pub referenced_by_vertex_shader: u32,
    /// `UNIFORM_BLOCK_REFERENDED_BY_FRAGMENT_SHADER`.
    pub referenced_by_fragment_shader: u32,
}

/// `UniformBlocksHeader`: the bucket of `GetUniformBlocksCHROMIUM`.
/// `UniformBlockInfo uniform_blocks[num_uniform_blocks]` follows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct UniformBlocksHeader {
    pub num_uniform_blocks: u32,
}

/// `TransformFeedbackVaryingInfo`: one varying of
/// `GetTransformFeedbackVaringCHROMIUM`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct TransformFeedbackVaryingInfo {
    pub size: u32,
    pub r#type: u32,
    /// The offset from the header to the start of the name.
    pub name_offset: u32,
    /// The length of the name, including the NUL terminator.
    pub name_length: u32,
}

/// `TransformFeedbackVaryingsHeader`: the bucket of
/// `GetTransformFeedbackVaryingsCHROMIUM`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct TransformFeedbackVaryingsHeader {
    pub transform_feedback_buffer_mode: u32,
    pub num_transform_feedback_varyings: u32,
}

/// `UniformES3Info`: the parameters of a uniform that
/// `glGetActiveUniformsiv` gives, and `glGetActiveUniform` does not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct UniformES3Info {
    pub block_index: i32,
    pub offset: i32,
    pub array_stride: i32,
    pub matrix_stride: i32,
    pub is_row_major: i32,
}

/// `UniformsES3Header`: the bucket of `GetUniformsivES3CHROMIUM`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct UniformsES3Header {
    pub num_uniforms: u32,
}

/// `DisjointValueSync`: a count that the service writes and the client reads
/// in shared memory. Each access is atomic, with release on the write and
/// acquire on the read.
#[derive(Debug, Default)]
#[repr(C)]
pub struct DisjointValueSync {
    disjoint_count: AtomicU32,
}

impl DisjointValueSync {
    /// `Reset()`: the count goes to 0.
    pub fn reset(&self) {
        self.disjoint_count.store(0, Ordering::Release);
    }

    /// `SetDisjointCount(token)`.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `token` is 0 (the DCHECK).
    pub fn set_disjoint_count(&self, token: u32) {
        debug_assert_ne!(token, 0);
        self.disjoint_count.store(token, Ordering::Release);
    }

    /// `GetDisjointCount()`.
    pub fn get_disjoint_count(&self) -> u32 {
        self.disjoint_count.load(Ordering::Acquire)
    }
}

/// `GLES2ReturnDataType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum GLES2ReturnDataType {
    #[default]
    ES2ProgramInfo = 0,
    ES3UniformBlocks = 1,
    ES3TransformFeedbackVaryings = 2,
    ES3Uniforms = 3,
}

impl GLES2ReturnDataType {
    /// The type of a stored `u32`, or `None` when it names no type.
    pub fn from_u32(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::ES2ProgramInfo),
            1 => Some(Self::ES3UniformBlocks),
            2 => Some(Self::ES3TransformFeedbackVaryings),
            3 => Some(Self::ES3Uniforms),
            _ => None,
        }
    }
}

/// `cmd::GLES2ReturnDataHeader`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct GLES2ReturnDataHeader {
    pub return_data_type: GLES2ReturnDataType,
}

/// `cmd::GLES2ReturnProgramInfo`. The C++ struct ends with the flexible array
/// `char deserialized_buffer[]`, which starts at
/// [`GLES2ReturnProgramInfo::DESERIALIZED_BUFFER_OFFSET`]. The bytes of that
/// array are not in this struct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct GLES2ReturnProgramInfo {
    pub return_data_header: GLES2ReturnDataHeader,
    pub program_client_id: u32,
    pub link_count: u32,
}

impl GLES2ReturnProgramInfo {
    /// The offset of `deserialized_buffer`, which is the size of the struct.
    pub const DESERIALIZED_BUFFER_OFFSET: usize = 12;
}

impl Default for GLES2ReturnProgramInfo {
    fn default() -> Self {
        Self {
            return_data_header: GLES2ReturnDataHeader {
                return_data_type: GLES2ReturnDataType::ES2ProgramInfo,
            },
            program_client_id: 0,
            link_count: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::id_namespaces::*;
    use super::*;
    use std::mem::{offset_of, size_of};

    /// The `static_assert`s of the C++ header: the numbers of the namespaces.
    #[test]
    fn id_namespace_numbers() {
        assert_eq!(SharedIdNamespaces::Buffers as i32, 0);
        assert_eq!(SharedIdNamespaces::ProgramsAndShaders as i32, 1);
        assert_eq!(SharedIdNamespaces::Renderbuffers as i32, 2);
        assert_eq!(SharedIdNamespaces::Textures as i32, 3);
        assert_eq!(SharedIdNamespaces::Samplers as i32, 4);
        assert_eq!(SharedIdNamespaces::Syncs as i32, 5);
        assert_eq!(IdNamespaces::Framebuffers as i32, 0);
        assert_eq!(IdNamespaces::Queries as i32, 1);
        assert_eq!(IdNamespaces::VertexArrays as i32, 2);
        assert_eq!(IdNamespaces::TransformFeedbacks as i32, 3);
        assert_eq!(IdNamespaces::GpuFences as i32, 4);
        assert_eq!(NUM_RANGE_ID_NAMESPACES, 1);
    }

    #[test]
    fn program_input_layout() {
        assert_eq!(size_of::<ProgramInput>(), 20);
        assert_eq!(offset_of!(ProgramInput, r#type), 0);
        assert_eq!(offset_of!(ProgramInput, size), 4);
        assert_eq!(offset_of!(ProgramInput, location_offset), 8);
        assert_eq!(offset_of!(ProgramInput, name_offset), 12);
        assert_eq!(offset_of!(ProgramInput, name_length), 16);
    }

    #[test]
    fn shader_info_log_entry_layout() {
        assert_eq!(size_of::<ShaderInfoLogEntry>(), 12);
        assert_eq!(offset_of!(ShaderInfoLogEntry, shader_client_id), 0);
        assert_eq!(offset_of!(ShaderInfoLogEntry, info_log_offset), 4);
        assert_eq!(offset_of!(ShaderInfoLogEntry, info_log_length), 8);
    }

    #[test]
    fn program_info_header_layout() {
        assert_eq!(size_of::<ProgramInfoHeader>(), 28);
        assert_eq!(offset_of!(ProgramInfoHeader, link_status), 0);
        assert_eq!(offset_of!(ProgramInfoHeader, num_attribs), 4);
        assert_eq!(offset_of!(ProgramInfoHeader, num_uniforms), 8);
        assert_eq!(offset_of!(ProgramInfoHeader, info_log_offset), 12);
        assert_eq!(offset_of!(ProgramInfoHeader, info_log_length), 16);
        assert_eq!(offset_of!(ProgramInfoHeader, shader_info_logs_offset), 20);
        assert_eq!(offset_of!(ProgramInfoHeader, num_shader_info_logs), 24);
    }

    #[test]
    fn uniform_block_info_layout() {
        assert_eq!(size_of::<UniformBlockInfo>(), 32);
        assert_eq!(offset_of!(UniformBlockInfo, binding), 0);
        assert_eq!(offset_of!(UniformBlockInfo, data_size), 4);
        assert_eq!(offset_of!(UniformBlockInfo, name_offset), 8);
        assert_eq!(offset_of!(UniformBlockInfo, name_length), 12);
        assert_eq!(offset_of!(UniformBlockInfo, active_uniforms), 16);
        assert_eq!(offset_of!(UniformBlockInfo, active_uniform_offset), 20);
        assert_eq!(
            offset_of!(UniformBlockInfo, referenced_by_vertex_shader),
            24
        );
        assert_eq!(
            offset_of!(UniformBlockInfo, referenced_by_fragment_shader),
            28
        );
        assert_eq!(size_of::<UniformBlocksHeader>(), 4);
        assert_eq!(offset_of!(UniformBlocksHeader, num_uniform_blocks), 0);
    }

    #[test]
    fn return_program_info_layout() {
        assert_eq!(size_of::<GLES2ReturnDataHeader>(), 4);
        assert_eq!(offset_of!(GLES2ReturnDataHeader, return_data_type), 0);
        assert_eq!(size_of::<GLES2ReturnProgramInfo>(), 12);
        assert_eq!(offset_of!(GLES2ReturnProgramInfo, return_data_header), 0);
        assert_eq!(offset_of!(GLES2ReturnProgramInfo, program_client_id), 4);
        assert_eq!(offset_of!(GLES2ReturnProgramInfo, link_count), 8);
        assert_eq!(GLES2ReturnProgramInfo::DESERIALIZED_BUFFER_OFFSET, 12);
        let info = GLES2ReturnProgramInfo::default();
        assert_eq!(
            info.return_data_header.return_data_type,
            GLES2ReturnDataType::ES2ProgramInfo
        );
    }

    #[test]
    fn return_data_type_numbers() {
        assert_eq!(GLES2ReturnDataType::ES2ProgramInfo as u32, 0);
        assert_eq!(GLES2ReturnDataType::ES3UniformBlocks as u32, 1);
        assert_eq!(GLES2ReturnDataType::ES3TransformFeedbackVaryings as u32, 2);
        assert_eq!(GLES2ReturnDataType::ES3Uniforms as u32, 3);
        assert_eq!(
            GLES2ReturnDataType::from_u32(3),
            Some(GLES2ReturnDataType::ES3Uniforms)
        );
        assert_eq!(GLES2ReturnDataType::from_u32(4), None);
    }

    #[test]
    fn constants() {
        assert_eq!(MAX_CACHED_PROGRAM_INFO_LOG_LENGTH, 65536);
        assert_eq!(MAX_CACHED_SHADER_INFO_LOGS_TOTAL_LENGTH, 16384);
        assert_eq!(COMMAND_BUFFER_ENTRY_ALIGNMENT, 4);
    }

    #[test]
    fn disjoint_value_sync() {
        let sync = DisjointValueSync::default();
        assert_eq!(sync.get_disjoint_count(), 0);
        sync.set_disjoint_count(42);
        assert_eq!(sync.get_disjoint_count(), 42);
        sync.reset();
        assert_eq!(sync.get_disjoint_count(), 0);
        assert_eq!(size_of::<DisjointValueSync>(), 4);
    }
}
