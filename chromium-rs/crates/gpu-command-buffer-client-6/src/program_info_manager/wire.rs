// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Byte layout of the replies to the program info queries.
//!
//! The structs below are the ones from `gpu/command_buffer/common/
//! gles2_cmd_format.h`. The replies are byte buffers, so each struct is read
//! field by field, in declaration order, with little-endian values. The C++
//! code reads the same way: it copies `sizeof(T)` bytes, and it never follows
//! the `*_offset` fields of the per-block and per-varying records, but reads
//! the names and indices that follow them in order.
//!
//! Every read is bounds checked and returns `None` when the bytes are too
//! short. The C++ code would stop the process in that case (a CHECK on the
//! span). Callers treat `None` as "reply rejected" and keep their cache as it
//! was.

/// `sizeof(ProgramInfoHeader)`: seven `uint32_t` fields.
pub const PROGRAM_INFO_HEADER_SIZE: usize = 28;
/// `sizeof(ProgramInput)`: five `uint32_t` fields.
pub const PROGRAM_INPUT_SIZE: usize = 20;
/// `sizeof(ShaderInfoLogEntry)`: three `uint32_t` fields.
pub const SHADER_INFO_LOG_ENTRY_SIZE: usize = 12;
/// `sizeof(UniformBlockInfo)`: eight `uint32_t` fields.
pub const UNIFORM_BLOCK_INFO_SIZE: usize = 32;
/// `sizeof(UniformBlocksHeader)`: one `uint32_t` field.
pub const UNIFORM_BLOCKS_HEADER_SIZE: usize = 4;
/// `sizeof(TransformFeedbackVaryingInfo)`: four `uint32_t` fields.
pub const TRANSFORM_FEEDBACK_VARYING_INFO_SIZE: usize = 16;
/// `sizeof(TransformFeedbackVaryingsHeader)`: two `uint32_t` fields.
pub const TRANSFORM_FEEDBACK_VARYINGS_HEADER_SIZE: usize = 8;
/// `sizeof(UniformES3Info)`: five `int32_t` fields.
pub const UNIFORM_ES3_INFO_SIZE: usize = 20;
/// `sizeof(UniformsES3Header)`: one `uint32_t` field.
pub const UNIFORMS_ES3_HEADER_SIZE: usize = 4;

/// Maximum program info log size in bytes, without the NUL terminator, that is
/// included in a reply and cached on the client.
pub const MAX_CACHED_PROGRAM_INFO_LOG_LENGTH: usize = 64 * 1024;
/// Maximum size in bytes of one attached shader info log in a reply.
pub const MAX_CACHED_SHADER_INFO_LOGS_TOTAL_LENGTH: u32 = 16 * 1024;

/// Reads little-endian fields from the front of a byte slice.
#[derive(Clone, Copy, Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    /// Consumes `n` bytes and returns them, or `None` if fewer are left.
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let head = self.data.get(..n)?;
        self.data = self.data.get(n..)?;
        Some(head)
    }

    pub fn u32(&mut self) -> Option<u32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    }

    pub fn i32(&mut self) -> Option<i32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(i32::from_le_bytes(bytes))
    }
}

/// Returns `data[offset..offset + len]`, or `None` if that range is not inside
/// `data`. The end is computed with `checked_add` so it cannot wrap.
pub fn subspan(data: &[u8], offset: usize, len: usize) -> Option<&[u8]> {
    let end = offset.checked_add(len)?;
    data.get(offset..end)
}

/// `Load<uint32_t>(data, offset)`: a `u32` at `offset`, or `None`.
pub fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    Reader::new(data.get(offset..)?).u32()
}

/// `struct ProgramInfoHeader`, at the start of a `GetProgramInfoCHROMIUM`
/// reply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgramInfoHeader {
    pub link_status: u32,
    pub num_attribs: u32,
    pub num_uniforms: u32,
    pub info_log_offset: u32,
    pub info_log_length: u32,
    pub shader_info_logs_offset: u32,
    pub num_shader_info_logs: u32,
}

impl ProgramInfoHeader {
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            link_status: r.u32()?,
            num_attribs: r.u32()?,
            num_uniforms: r.u32()?,
            info_log_offset: r.u32()?,
            info_log_length: r.u32()?,
            shader_info_logs_offset: r.u32()?,
            num_shader_info_logs: r.u32()?,
        })
    }
}

/// `struct ProgramInput`: one attrib or uniform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramInput {
    pub ty: u32,
    pub size: i32,
    /// Offset from the header to `size` locations (uniforms) or one location
    /// (attribs).
    pub location_offset: u32,
    /// Offset from the header to the name.
    pub name_offset: u32,
    pub name_length: u32,
}

impl ProgramInput {
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            ty: r.u32()?,
            size: r.i32()?,
            location_offset: r.u32()?,
            name_offset: r.u32()?,
            name_length: r.u32()?,
        })
    }
}

/// `struct ShaderInfoLogEntry`: one attached shader's info log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderInfoLogEntry {
    pub shader_client_id: u32,
    pub info_log_offset: u32,
    pub info_log_length: u32,
}

impl ShaderInfoLogEntry {
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            shader_client_id: r.u32()?,
            info_log_offset: r.u32()?,
            info_log_length: r.u32()?,
        })
    }
}

/// `struct UniformBlockInfo`. The name and index offsets are not read: the
/// names and indices follow the entries in the data stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UniformBlockInfo {
    pub binding: u32,
    pub data_size: u32,
    pub name_length: u32,
    pub active_uniforms: u32,
    pub referenced_by_vertex_shader: u32,
    pub referenced_by_fragment_shader: u32,
}

impl UniformBlockInfo {
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let binding = r.u32()?;
        let data_size = r.u32()?;
        let _name_offset = r.u32()?;
        let name_length = r.u32()?;
        let active_uniforms = r.u32()?;
        let _active_uniform_offset = r.u32()?;
        let referenced_by_vertex_shader = r.u32()?;
        let referenced_by_fragment_shader = r.u32()?;
        Some(Self {
            binding,
            data_size,
            name_length,
            active_uniforms,
            referenced_by_vertex_shader,
            referenced_by_fragment_shader,
        })
    }
}

/// `struct UniformBlocksHeader`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UniformBlocksHeader {
    pub num_uniform_blocks: u32,
}

impl UniformBlocksHeader {
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            num_uniform_blocks: r.u32()?,
        })
    }
}

/// `struct TransformFeedbackVaryingInfo`. The name offset is not read; the
/// names follow the entries in the data stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransformFeedbackVaryingInfo {
    pub size: u32,
    pub ty: u32,
    pub name_length: u32,
}

impl TransformFeedbackVaryingInfo {
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let size = r.u32()?;
        let ty = r.u32()?;
        let _name_offset = r.u32()?;
        let name_length = r.u32()?;
        Some(Self {
            size,
            ty,
            name_length,
        })
    }
}

/// `struct TransformFeedbackVaryingsHeader`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransformFeedbackVaryingsHeader {
    pub transform_feedback_buffer_mode: u32,
    pub num_transform_feedback_varyings: u32,
}

impl TransformFeedbackVaryingsHeader {
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            transform_feedback_buffer_mode: r.u32()?,
            num_transform_feedback_varyings: r.u32()?,
        })
    }
}

/// `struct UniformES3Info`: the ES 3.0 only parameters of one uniform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UniformES3Info {
    pub block_index: i32,
    pub offset: i32,
    pub array_stride: i32,
    pub matrix_stride: i32,
    pub is_row_major: i32,
}

impl UniformES3Info {
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            block_index: r.i32()?,
            offset: r.i32()?,
            array_stride: r.i32()?,
            matrix_stride: r.i32()?,
            is_row_major: r.i32()?,
        })
    }
}

/// `struct UniformsES3Header`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UniformsES3Header {
    pub num_uniforms: u32,
}

impl UniformsES3Header {
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            num_uniforms: r.u32()?,
        })
    }
}
