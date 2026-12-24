// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Cached info for one program: `ProgramInfoManager::Program`.
//!
//! Each `update_*` function takes the reply bytes from the GPU process. The
//! C++ trusts that data and stops the process if a read goes out of range.
//! Here a malformed reply leaves the cache unchanged instead, so the next
//! query asks the GPU again.

use std::collections::HashMap;

use super::glsl_array_name::GlslArrayName;
use super::wire::{
    subspan, u32_at, ProgramInfoHeader, ProgramInput, Reader, TransformFeedbackVaryingInfo,
    TransformFeedbackVaryingsHeader, UniformBlockInfo, UniformBlocksHeader, UniformES3Info,
    UniformsES3Header, PROGRAM_INFO_HEADER_SIZE, PROGRAM_INPUT_SIZE,
    TRANSFORM_FEEDBACK_VARYINGS_HEADER_SIZE, TRANSFORM_FEEDBACK_VARYING_INFO_SIZE,
    UNIFORMS_ES3_HEADER_SIZE, UNIFORM_BLOCKS_HEADER_SIZE, UNIFORM_BLOCK_INFO_SIZE,
    UNIFORM_ES3_INFO_SIZE,
};
use crate::gl::{
    GLboolean, GLenum, GLint, GLsizei, GLuint, GL_ACTIVE_ATTRIBUTES,
    GL_ACTIVE_ATTRIBUTE_MAX_LENGTH, GL_ACTIVE_UNIFORMS, GL_ACTIVE_UNIFORM_BLOCKS,
    GL_ACTIVE_UNIFORM_BLOCK_MAX_NAME_LENGTH, GL_ACTIVE_UNIFORM_MAX_LENGTH, GL_INFO_LOG_LENGTH,
    GL_INVALID_INDEX, GL_LINK_STATUS, GL_TRANSFORM_FEEDBACK_BUFFER_MODE,
    GL_TRANSFORM_FEEDBACK_VARYINGS, GL_TRANSFORM_FEEDBACK_VARYING_MAX_LENGTH,
    GL_UNIFORM_ARRAY_STRIDE, GL_UNIFORM_BLOCK_INDEX, GL_UNIFORM_IS_ROW_MAJOR,
    GL_UNIFORM_MATRIX_STRIDE, GL_UNIFORM_NAME_LENGTH, GL_UNIFORM_OFFSET, GL_UNIFORM_SIZE,
    GL_UNIFORM_TYPE,
};

/// Which reply a cache entry is filled from. `None` means "no fetch needed".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramInfoType {
    Es2,
    Es3UniformBlocks,
    Es3TransformFeedbackVaryings,
    Es3Uniformsiv,
    InfoLog,
    None,
}

/// One active attrib.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VertexAttrib {
    pub size: GLsizei,
    pub ty: GLenum,
    pub location: GLint,
    pub name: Vec<u8>,
}

/// One active uniform. `element_locations` holds one location per array
/// element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UniformInfo {
    pub size: GLsizei,
    pub ty: GLenum,
    pub is_array: bool,
    pub name: Vec<u8>,
    pub element_locations: Vec<GLint>,
}

impl UniformInfo {
    fn new(size: GLsizei, ty: GLenum, name: Vec<u8>) -> Self {
        let is_array = name.last() == Some(&b']');
        Self {
            size,
            ty,
            is_array,
            name,
            element_locations: Vec::new(),
        }
    }
}

/// One uniform block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UniformBlock {
    pub binding: GLuint,
    pub data_size: GLuint,
    pub active_uniform_indices: Vec<GLuint>,
    pub referenced_by_vertex_shader: GLboolean,
    pub referenced_by_fragment_shader: GLboolean,
    pub name: Vec<u8>,
}

/// One transform feedback varying.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransformFeedbackVarying {
    pub size: GLsizei,
    pub ty: GLenum,
    pub name: Vec<u8>,
}

/// Cached info for one linked program.
#[derive(Debug)]
pub struct Program {
    cached_es2: bool,
    cached_info_log: bool,
    info_log: Vec<u8>,

    max_attrib_name_length: GLsizei,
    attrib_infos: Vec<VertexAttrib>,

    max_uniform_name_length: GLsizei,
    uniform_infos: Vec<UniformInfo>,

    /// True when the last successful link set it.
    link_status: bool,

    // ES 3.0 only information.
    cached_es3_uniform_blocks: bool,
    active_uniform_block_max_name_length: u32,
    uniform_blocks: Vec<UniformBlock>,

    cached_es3_transform_feedback_varyings: bool,
    transform_feedback_varying_max_length: u32,
    transform_feedback_buffer_mode: GLenum,
    transform_feedback_varyings: Vec<TransformFeedbackVarying>,

    cached_es3_uniformsiv: bool,
    uniforms_es3: Vec<UniformES3Info>,

    frag_data_locations: HashMap<Vec<u8>, GLint>,
    frag_data_indices: HashMap<Vec<u8>, GLint>,

    link_count: u32,
    validate_count: u32,
    link_shader_epoch: u64,
}

impl Program {
    pub fn new(link_count: u32, link_shader_epoch: u64) -> Self {
        Self {
            cached_es2: false,
            cached_info_log: false,
            info_log: Vec::new(),
            max_attrib_name_length: 0,
            attrib_infos: Vec::new(),
            max_uniform_name_length: 0,
            uniform_infos: Vec::new(),
            link_status: false,
            cached_es3_uniform_blocks: false,
            active_uniform_block_max_name_length: 0,
            uniform_blocks: Vec::new(),
            cached_es3_transform_feedback_varyings: false,
            transform_feedback_varying_max_length: 0,
            transform_feedback_buffer_mode: 0,
            transform_feedback_varyings: Vec::new(),
            cached_es3_uniformsiv: false,
            uniforms_es3: Vec::new(),
            frag_data_locations: HashMap::new(),
            frag_data_indices: HashMap::new(),
            link_count,
            validate_count: 0,
            link_shader_epoch,
        }
    }

    pub fn link_count(&self) -> u32 {
        self.link_count
    }

    pub fn validate_count(&self) -> u32 {
        self.validate_count
    }

    pub fn link_shader_epoch(&self) -> u64 {
        self.link_shader_epoch
    }

    pub fn cached_info_log(&self) -> &[u8] {
        &self.info_log
    }

    /// True when the cache for `ty` is filled.
    pub fn is_cached(&self, ty: ProgramInfoType) -> bool {
        match ty {
            ProgramInfoType::Es2 => self.cached_es2,
            ProgramInfoType::Es3UniformBlocks => self.cached_es3_uniform_blocks,
            ProgramInfoType::Es3TransformFeedbackVaryings => {
                self.cached_es3_transform_feedback_varyings
            }
            ProgramInfoType::Es3Uniformsiv => self.cached_es3_uniformsiv,
            ProgramInfoType::InfoLog => self.cached_info_log,
            ProgramInfoType::None => true,
        }
    }

    pub fn attrib_location(&self, name: &[u8]) -> GLint {
        self.attrib_infos
            .iter()
            .find(|info| info.name == name)
            .map_or(-1, |info| info.location)
    }

    /// `GetAttribInfo`. A negative index gives `None`, as the unsigned
    /// comparison does in C++.
    pub fn attrib_info(&self, index: GLint) -> Option<&VertexAttrib> {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.attrib_infos.get(i))
    }

    /// `GetUniformInfo`. A negative index gives `None`.
    pub fn uniform_info(&self, index: GLint) -> Option<&UniformInfo> {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.uniform_infos.get(i))
    }

    /// Looks a uniform up by name. `name[0]` and `name` both match an array,
    /// and `name[i]` matches element `i` of it.
    pub fn uniform_location(&self, name: &[u8]) -> GLint {
        let parsed = GlslArrayName::new(name);
        for info in &self.uniform_infos {
            if info.name == name || (info.is_array && prefix_matches(&info.name, name)) {
                return info.element_locations.first().copied().unwrap_or(-1);
            } else if parsed.is_array_name() && info.is_array {
                // `find_last_of('[')` gives npos when there is none, and
                // `compare(0, npos, ...)` then compares the whole name.
                let open_pos = info
                    .name
                    .iter()
                    .rposition(|&c| c == b'[')
                    .unwrap_or(info.name.len());
                if info.name.get(..open_pos) == Some(parsed.base_name()) {
                    let index = parsed.element_index();
                    if index < info.size {
                        let element = usize::try_from(index)
                            .ok()
                            .and_then(|i| info.element_locations.get(i));
                        if let Some(location) = element {
                            return *location;
                        }
                    }
                }
            }
        }
        -1
    }

    /// Looks a uniform up by name and returns its index in the active list.
    pub fn uniform_index(&self, name: &[u8]) -> GLuint {
        // For an array, either "var" or "var[0]" is a match. See
        // "OpenGL ES 3.0.0, Section 2.11.3 Program Objects."
        for (ii, info) in self.uniform_infos.iter().enumerate() {
            if info.name == name || (info.is_array && prefix_matches(&info.name, name)) {
                return GLuint::try_from(ii).unwrap_or(GL_INVALID_INDEX);
            }
        }
        GL_INVALID_INDEX
    }

    /// `GetUniformsiv`: the ES 2 and ES 3 parameters of the uniforms in
    /// `indices[..count]`. `params` may be `None`, in which case the request
    /// only validates the arguments.
    ///
    /// Returns false when the request cannot be answered from the cache. That
    /// covers indices out of range, a mismatch between the ES 2 and ES 3
    /// uniform counts, and a `params` slice too short for `count` values.
    pub fn get_uniformsiv(
        &self,
        count: GLsizei,
        indices: &[GLuint],
        pname: GLenum,
        params: Option<&mut [GLint]>,
    ) -> bool {
        if count == 0 {
            // At this point pname has already been validated.
            return true;
        }
        // A negative count becomes a huge size_t in the C++, which is above
        // any uniform count, so it is rejected.
        let Ok(count) = usize::try_from(count) else {
            return false;
        };
        let mut num_uniforms = self.uniform_infos.len();
        if num_uniforms == 0 {
            num_uniforms = self.uniforms_es3.len();
        }
        if count > num_uniforms {
            return false;
        }
        let Some(indices) = indices.get(..count) else {
            return false;
        };
        if indices.iter().any(|&index| index as usize >= num_uniforms) {
            return false;
        }
        let Some(params) = params else {
            return true;
        };
        let Some(params) = params.get_mut(..count) else {
            return false;
        };

        if matches!(
            pname,
            GL_UNIFORM_SIZE | GL_UNIFORM_TYPE | GL_UNIFORM_NAME_LENGTH
        ) {
            // The C++ CHECKs that the ES 2 uniform list has the same length
            // as the count it was validated against. A mismatch is reported
            // as a failed request here.
            if num_uniforms != self.uniform_infos.len() {
                return false;
            }
            for (out, &index) in params.iter_mut().zip(indices) {
                let Some(info) = self.uniform_infos.get(index as usize) else {
                    return false;
                };
                *out = match pname {
                    GL_UNIFORM_SIZE => info.size,
                    GL_UNIFORM_TYPE => info.ty as GLint,
                    _ => (info.name.len() + 1) as GLint,
                };
            }
            return true;
        }

        if num_uniforms != self.uniforms_es3.len() {
            return false;
        }
        let field: fn(&UniformES3Info) -> i32 = match pname {
            GL_UNIFORM_BLOCK_INDEX => |u| u.block_index,
            GL_UNIFORM_OFFSET => |u| u.offset,
            GL_UNIFORM_ARRAY_STRIDE => |u| u.array_stride,
            GL_UNIFORM_MATRIX_STRIDE => |u| u.matrix_stride,
            GL_UNIFORM_IS_ROW_MAJOR => |u| u.is_row_major,
            // The C++ NOTREACHED()s here. The callers only pass the pnames
            // above.
            _ => return false,
        };
        for (out, &index) in params.iter_mut().zip(indices) {
            let Some(uniform) = self.uniforms_es3.get(index as usize) else {
                return false;
            };
            *out = field(uniform);
        }
        true
    }

    pub fn frag_data_index(&self, name: &[u8]) -> GLint {
        self.frag_data_indices.get(name).copied().unwrap_or(-1)
    }

    pub fn cache_frag_data_index(&mut self, name: &[u8], index: GLint) {
        self.frag_data_indices.insert(name.to_vec(), index);
    }

    pub fn frag_data_location(&self, name: &[u8]) -> GLint {
        self.frag_data_locations.get(name).copied().unwrap_or(-1)
    }

    pub fn cache_frag_data_location(&mut self, name: &[u8], location: GLint) {
        self.frag_data_locations.insert(name.to_vec(), location);
    }

    /// `GetProgramiv` for the pnames this cache answers. Returns false for any
    /// other pname.
    pub fn get_programiv(&self, pname: GLenum, params: &mut GLint) -> bool {
        *params = match pname {
            GL_LINK_STATUS => GLint::from(self.link_status),
            GL_INFO_LOG_LENGTH => {
                if self.info_log.is_empty() {
                    0
                } else {
                    (self.info_log.len() + 1) as GLint
                }
            }
            GL_ACTIVE_ATTRIBUTES => self.attrib_infos.len() as GLint,
            GL_ACTIVE_ATTRIBUTE_MAX_LENGTH => self.max_attrib_name_length,
            GL_ACTIVE_UNIFORMS => self.uniform_infos.len() as GLint,
            GL_ACTIVE_UNIFORM_MAX_LENGTH => self.max_uniform_name_length,
            GL_ACTIVE_UNIFORM_BLOCKS => self.uniform_blocks.len() as GLint,
            GL_ACTIVE_UNIFORM_BLOCK_MAX_NAME_LENGTH => {
                self.active_uniform_block_max_name_length as GLint
            }
            GL_TRANSFORM_FEEDBACK_VARYINGS => self.transform_feedback_varyings.len() as GLint,
            GL_TRANSFORM_FEEDBACK_VARYING_MAX_LENGTH => {
                self.transform_feedback_varying_max_length as GLint
            }
            GL_TRANSFORM_FEEDBACK_BUFFER_MODE => self.transform_feedback_buffer_mode as GLint,
            _ => return false,
        };
        true
    }

    /// Index of the uniform block called `name`, or `GL_INVALID_INDEX`.
    pub fn uniform_block_index(&self, name: &[u8]) -> GLuint {
        for (ii, block) in self.uniform_blocks.iter().enumerate() {
            if block.name == name {
                return GLuint::try_from(ii).unwrap_or(GL_INVALID_INDEX);
            }
        }
        GL_INVALID_INDEX
    }

    pub fn uniform_block(&self, index: GLuint) -> Option<&UniformBlock> {
        self.uniform_blocks.get(index as usize)
    }

    /// Sets the binding when block `index` is cached. Otherwise does nothing.
    pub fn uniform_block_binding(&mut self, index: GLuint, binding: GLuint) {
        if let Some(block) = self.uniform_blocks.get_mut(index as usize) {
            block.binding = binding;
        }
    }

    pub fn transform_feedback_varying(&self, index: GLuint) -> Option<&TransformFeedbackVarying> {
        self.transform_feedback_varyings.get(index as usize)
    }

    /// Fills the ES 2 info from a `GetProgramInfoCHROMIUM` reply. Also caches
    /// the program info log, if the program has not been validated since.
    pub fn update_es2(&mut self, result: &[u8]) {
        // A reply shorter than the header only happens when the context is
        // lost.
        let Some(header) = ProgramInfoHeader::read(&mut Reader::new(result)) else {
            return;
        };
        let log_offset = header.info_log_offset as usize;
        let log_length = header.info_log_length as usize;
        if self.validate_count == 0
            && !self.cached_info_log
            && log_offset >= PROGRAM_INFO_HEADER_SIZE
            && log_offset <= result.len()
            && log_length <= result.len() - log_offset
        {
            if let Some(log) = subspan(result, log_offset, log_length) {
                self.update_cached_info_log(log);
            }
        }
        if self.cached_es2 {
            return;
        }
        self.link_status = header.link_status != 0;
        if !self.link_status {
            return;
        }
        let Some((attribs, uniforms)) = parse_es2_inputs(result, &header) else {
            return;
        };
        self.max_attrib_name_length = attribs
            .iter()
            .map(|a| a.name.len() as GLsizei + 1)
            .fold(0, GLsizei::max);
        self.max_uniform_name_length = uniforms
            .iter()
            .map(|u| u.name.len() as GLsizei + 1)
            .fold(0, GLsizei::max);
        self.attrib_infos = attribs;
        self.uniform_infos = uniforms;
        self.cached_es2 = true;
    }

    /// Fills the ES 3 uniform block info from a `GetUniformBlocksCHROMIUM`
    /// reply.
    pub fn update_es3_uniform_blocks(&mut self, result: &[u8]) {
        if self.cached_es3_uniform_blocks {
            return;
        }
        if result.is_empty() {
            // Only happens when the context is lost.
            return;
        }
        let Some(header) = UniformBlocksHeader::read(&mut Reader::new(result)) else {
            return;
        };
        if header.num_uniform_blocks == 0 {
            // The reply cannot say whether there are no blocks or the link
            // failed, so the cache is not marked as filled.
            return;
        }
        let Some((blocks, max_name_length)) = parse_uniform_blocks(result, header) else {
            return;
        };
        self.uniform_blocks = blocks;
        self.active_uniform_block_max_name_length = max_name_length;
        self.cached_es3_uniform_blocks = true;
    }

    /// Fills the ES 3 uniformsiv info from a `GetUniformsES3CHROMIUM` reply.
    pub fn update_es3_uniformsiv(&mut self, result: &[u8]) {
        if self.cached_es3_uniformsiv {
            return;
        }
        if result.is_empty() {
            return;
        }
        let Some(header) = UniformsES3Header::read(&mut Reader::new(result)) else {
            return;
        };
        if header.num_uniforms == 0 {
            return;
        }
        let Some(uniforms) = parse_uniforms_es3(result, header) else {
            return;
        };
        self.uniforms_es3 = uniforms;
        self.cached_es3_uniformsiv = true;
    }

    /// Fills the ES 3 transform feedback info from a
    /// `GetTransformFeedbackVaryingsCHROMIUM` reply.
    pub fn update_es3_transform_feedback_varyings(&mut self, result: &[u8]) {
        if self.cached_es3_transform_feedback_varyings {
            return;
        }
        if result.is_empty() {
            return;
        }
        let Some(header) = TransformFeedbackVaryingsHeader::read(&mut Reader::new(result)) else {
            return;
        };
        if header.num_transform_feedback_varyings == 0 {
            return;
        }
        let Some((varyings, max_length)) = parse_transform_feedback_varyings(result, header) else {
            return;
        };
        self.transform_feedback_varyings = varyings;
        self.transform_feedback_varying_max_length = max_length;
        self.transform_feedback_buffer_mode = header.transform_feedback_buffer_mode;
        self.cached_es3_transform_feedback_varyings = true;
    }

    pub fn update_cached_info_log(&mut self, info_log: &[u8]) {
        self.info_log = info_log.to_vec();
        self.cached_info_log = true;
    }

    /// Drops the cached log, and bumps the validate count so that a reply that
    /// was already on its way cannot fill it again.
    pub fn invalidate_cached_info_log(&mut self) {
        self.validate_count = self.validate_count.wrapping_add(1);
        self.cached_info_log = false;
        self.info_log.clear();
    }
}

/// True when `name` without its last three bytes (`[N]`) equals `query`. The
/// C++ `compare(0, size - 3, query)` underflows for names shorter than three
/// bytes; for those the whole-name equality was already tested by the caller,
/// so this returns false.
fn prefix_matches(name: &[u8], query: &[u8]) -> bool {
    match name.len().checked_sub(3) {
        Some(len) => name.get(..len) == Some(query),
        None => false,
    }
}

/// Parses the attribs and uniforms of an ES 2 reply.
fn parse_es2_inputs(
    result: &[u8],
    header: &ProgramInfoHeader,
) -> Option<(Vec<VertexAttrib>, Vec<UniformInfo>)> {
    // The count is a uint32 sum in the C++, so it wraps.
    let inputs_len =
        PROGRAM_INPUT_SIZE * (header.num_attribs.wrapping_add(header.num_uniforms) as usize);
    let mut inputs = Reader::new(subspan(result, PROGRAM_INFO_HEADER_SIZE, inputs_len)?);

    let mut attribs = Vec::new();
    for _ in 0..header.num_attribs {
        let input = ProgramInput::read(&mut inputs)?;
        let location = u32_at(result, input.location_offset as usize)?;
        let name = subspan(
            result,
            input.name_offset as usize,
            input.name_length as usize,
        )?;
        attribs.push(VertexAttrib {
            size: input.size,
            ty: input.ty,
            location: location as GLint,
            name: name.to_vec(),
        });
    }

    let mut uniforms = Vec::new();
    for _ in 0..header.num_uniforms {
        let input = ProgramInput::read(&mut inputs)?;
        let count = usize::try_from(input.size).ok()?;
        let locations = subspan(
            result,
            input.location_offset as usize,
            count.checked_mul(4)?,
        )?;
        let name = subspan(
            result,
            input.name_offset as usize,
            input.name_length as usize,
        )?;
        let mut locations = Reader::new(locations);
        let mut info = UniformInfo::new(input.size, input.ty, name.to_vec());
        for _ in 0..count {
            info.element_locations.push(locations.u32()? as GLint);
        }
        uniforms.push(info);
    }
    Some((attribs, uniforms))
}

/// Parses the uniform blocks of an ES 3 reply. Returns the blocks and the
/// longest name length (with the NUL).
fn parse_uniform_blocks(
    result: &[u8],
    header: UniformBlocksHeader,
) -> Option<(Vec<UniformBlock>, u32)> {
    let header_size = UNIFORM_BLOCKS_HEADER_SIZE as u32;
    // The C++ stores the product in a uint32, so the entry size truncates.
    let entry_size = (UNIFORM_BLOCK_INFO_SIZE as u64 * u64::from(header.num_uniform_blocks)) as u32;
    let mut entries = Reader::new(subspan(result, header_size as usize, entry_size as usize)?);
    let data_start = header_size.wrapping_add(entry_size) as usize;
    let mut data = Reader::new(result.get(data_start..)?);

    let mut blocks = Vec::new();
    let mut max_name_length = 0u32;
    for _ in 0..header.num_uniform_blocks {
        let entry = UniformBlockInfo::read(&mut entries)?;
        // A zero name length would make `name_length - 1` wrap in the C++,
        // and the span call would then stop the process.
        let name_chars = entry.name_length.checked_sub(1)? as usize;
        max_name_length = max_name_length.max(entry.name_length);
        let name_bytes = data.take(entry.name_length as usize)?;
        let name = name_bytes.get(..name_chars)?;
        let mut indices = Vec::new();
        for _ in 0..entry.active_uniforms {
            indices.push(data.u32()?);
        }
        blocks.push(UniformBlock {
            binding: entry.binding,
            data_size: entry.data_size,
            active_uniform_indices: indices,
            referenced_by_vertex_shader: entry.referenced_by_vertex_shader as GLboolean,
            referenced_by_fragment_shader: entry.referenced_by_fragment_shader as GLboolean,
            name: name.to_vec(),
        });
    }
    Some((blocks, max_name_length))
}

/// Parses the ES 3 uniform info of a reply.
fn parse_uniforms_es3(result: &[u8], header: UniformsES3Header) -> Option<Vec<UniformES3Info>> {
    let header_size = UNIFORMS_ES3_HEADER_SIZE as u32;
    let entry_size = (UNIFORM_ES3_INFO_SIZE as u64 * u64::from(header.num_uniforms)) as u32;
    let mut entries = Reader::new(subspan(result, header_size as usize, entry_size as usize)?);
    let mut uniforms = Vec::new();
    for _ in 0..header.num_uniforms {
        uniforms.push(UniformES3Info::read(&mut entries)?);
    }
    Some(uniforms)
}

/// Parses the transform feedback varyings of a reply. Returns them and the
/// longest name length (with the NUL).
fn parse_transform_feedback_varyings(
    result: &[u8],
    header: TransformFeedbackVaryingsHeader,
) -> Option<(Vec<TransformFeedbackVarying>, u32)> {
    let header_size = TRANSFORM_FEEDBACK_VARYINGS_HEADER_SIZE as u32;
    let count = header.num_transform_feedback_varyings;
    let entry_size = (TRANSFORM_FEEDBACK_VARYING_INFO_SIZE as u64 * u64::from(count)) as u32;
    let mut entries = Reader::new(subspan(result, header_size as usize, entry_size as usize)?);
    let data_start = header_size.wrapping_add(entry_size) as usize;
    let mut data = Reader::new(result.get(data_start..)?);

    let mut varyings = Vec::new();
    let mut max_length = 0u32;
    for _ in 0..count {
        let entry = TransformFeedbackVaryingInfo::read(&mut entries)?;
        let name_chars = entry.name_length.checked_sub(1)? as usize;
        max_length = max_length.max(entry.name_length);
        let name_bytes = data.take(entry.name_length as usize)?;
        let name = name_bytes.get(..name_chars)?;
        varyings.push(TransformFeedbackVarying {
            size: entry.size as GLsizei,
            ty: entry.ty,
            name: name.to_vec(),
        });
    }
    Some((varyings, max_length))
}
