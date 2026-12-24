// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Client-side cache of program info, and of attached shader info logs.
//!
//! This ports `gpu/command_buffer/client/program_info_manager.{h,cc}`.
//!
//! The C++ class calls back into `GLES2Implementation` for two things: the
//! replies to the program info queries (`GetProgramInfoCHROMIUM` and friends),
//! and the fallback that answers a query from the GPU when nothing is cached.
//! Both are supplied here through the [`ProgramInfoGl`] trait.
//!
//! The C++ holds `lock_` while it reads or writes the cache, and releases it
//! around each call to the GPU, because a call can block and could deadlock
//! with the GPU thread. This port does the same: each public function locks
//! the cache, and drops the guard before it calls [`ProgramInfoGl`]. After the
//! call it locks again and looks the program up again, because another thread
//! may have relinked or deleted it in between.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use chromium_base::feature::{Feature, FeatureList};

use crate::gl::{
    GLenum, GLint, GLsizei, GLuint, GL_ACTIVE_ATTRIBUTES, GL_ACTIVE_ATTRIBUTE_MAX_LENGTH,
    GL_ACTIVE_UNIFORMS, GL_ACTIVE_UNIFORM_BLOCKS, GL_ACTIVE_UNIFORM_BLOCK_MAX_NAME_LENGTH,
    GL_ACTIVE_UNIFORM_MAX_LENGTH, GL_INFO_LOG_LENGTH, GL_LINK_STATUS,
    GL_TRANSFORM_FEEDBACK_BUFFER_MODE, GL_TRANSFORM_FEEDBACK_VARYINGS,
    GL_TRANSFORM_FEEDBACK_VARYING_MAX_LENGTH, GL_UNIFORM_ARRAY_STRIDE,
    GL_UNIFORM_BLOCK_ACTIVE_UNIFORMS, GL_UNIFORM_BLOCK_ACTIVE_UNIFORM_INDICES,
    GL_UNIFORM_BLOCK_BINDING, GL_UNIFORM_BLOCK_DATA_SIZE, GL_UNIFORM_BLOCK_INDEX,
    GL_UNIFORM_BLOCK_NAME_LENGTH, GL_UNIFORM_BLOCK_REFERENCED_BY_FRAGMENT_SHADER,
    GL_UNIFORM_BLOCK_REFERENCED_BY_VERTEX_SHADER, GL_UNIFORM_IS_ROW_MAJOR,
    GL_UNIFORM_MATRIX_STRIDE, GL_UNIFORM_NAME_LENGTH, GL_UNIFORM_OFFSET, GL_UNIFORM_SIZE,
    GL_UNIFORM_TYPE,
};

mod glsl_array_name;
mod program;
mod wire;

pub use program::{
    Program, ProgramInfoType, TransformFeedbackVarying, UniformBlock, UniformInfo, VertexAttrib,
};
use wire::{
    subspan, ProgramInfoHeader, Reader, ShaderInfoLogEntry, MAX_CACHED_PROGRAM_INFO_LOG_LENGTH,
    MAX_CACHED_SHADER_INFO_LOGS_TOTAL_LENGTH, PROGRAM_INFO_HEADER_SIZE, SHADER_INFO_LOG_ENTRY_SIZE,
};

/// Kill switch for caching attached shader info logs and shader
/// `GL_INFO_LOG_LENGTH` in [`ProgramInfoManager`]. `BASE_FEATURE` in C++.
pub const CACHE_SHADER_INFO_LOG: Feature = Feature {
    name: "CacheShaderInfoLog",
    enabled_by_default: true,
};

/// Kill switch for caching program info logs and `GL_INFO_LOG_LENGTH` in
/// [`ProgramInfoManager`].
const CACHE_PROGRAM_INFO_LOG: Feature = Feature {
    name: "CacheProgramInfoLog",
    enabled_by_default: true,
};

/// Most shader invalidation epochs kept before the map is cleared.
pub const MAX_TRACKED_SHADER_INVALIDATION_EPOCHS: usize = 1024;
/// Most attached shader info logs kept at once.
pub const MAX_CACHED_SHADER_INFO_LOG_ENTRIES: usize = 4096;
/// Total bytes of attached shader info logs kept at once.
pub const MAX_TOTAL_CACHED_SHADER_INFO_LOG_BYTES: usize = 1024 * 1024;

/// The GL side of [`ProgramInfoManager`]: the replies that fill the cache, and
/// the fallbacks used when the cache cannot answer.
///
/// Each method corresponds to a `GLES2Implementation` helper in the C++. The
/// manager calls them without holding its lock.
pub trait ProgramInfoGl {
    /// `gl_capabilities().max_uniform_buffer_bindings`.
    fn max_uniform_buffer_bindings(&self) -> GLint;

    /// Fills `result` with the `GetProgramInfoCHROMIUM` reply for `program`.
    /// Leaves it empty if the reply cannot be fetched.
    fn fetch_program_info(&mut self, program: GLuint, result: &mut Vec<u8>);
    /// Fills `result` with the `GetUniformBlocksCHROMIUM` reply.
    fn fetch_uniform_blocks(&mut self, program: GLuint, result: &mut Vec<u8>);
    /// Fills `result` with the `GetTransformFeedbackVaryingsCHROMIUM` reply.
    fn fetch_transform_feedback_varyings(&mut self, program: GLuint, result: &mut Vec<u8>);
    /// Fills `result` with the `GetUniformsES3CHROMIUM` reply.
    fn fetch_uniforms_es3(&mut self, program: GLuint, result: &mut Vec<u8>);
    /// Fetches the program info log. Returns false if it cannot be fetched.
    fn fetch_program_info_log(&mut self, program: GLuint, log: &mut Vec<u8>) -> bool;

    fn active_uniformsiv(
        &mut self,
        program: GLuint,
        count: GLsizei,
        indices: &[GLuint],
        pname: GLenum,
        params: Option<&mut [GLint]>,
    ) -> bool;
    fn attrib_location(&mut self, program: GLuint, name: &[u8]) -> GLint;
    fn uniform_location(&mut self, program: GLuint, name: &[u8]) -> GLint;
    fn frag_data_index(&mut self, program: GLuint, name: &[u8]) -> GLint;
    fn frag_data_location(&mut self, program: GLuint, name: &[u8]) -> GLint;
    #[allow(clippy::too_many_arguments)]
    fn active_attrib(
        &mut self,
        program: GLuint,
        index: GLuint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        size: Option<&mut GLint>,
        ty: Option<&mut GLenum>,
        name: Option<&mut [u8]>,
    ) -> bool;
    #[allow(clippy::too_many_arguments)]
    fn active_uniform(
        &mut self,
        program: GLuint,
        index: GLuint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        size: Option<&mut GLint>,
        ty: Option<&mut GLenum>,
        name: Option<&mut [u8]>,
    ) -> bool;
    fn uniform_block_index(&mut self, program: GLuint, name: &[u8]) -> GLuint;
    fn active_uniform_block_name(
        &mut self,
        program: GLuint,
        index: GLuint,
        buf_size: GLsizei,
        length: Option<&mut GLsizei>,
        name: Option<&mut [u8]>,
    ) -> bool;
    fn active_uniform_blockiv(
        &mut self,
        program: GLuint,
        index: GLuint,
        pname: GLenum,
        params: Option<&mut [GLint]>,
    ) -> bool;
    #[allow(clippy::too_many_arguments)]
    fn transform_feedback_varying(
        &mut self,
        program: GLuint,
        index: GLuint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        size: Option<&mut GLsizei>,
        ty: Option<&mut GLenum>,
        name: Option<&mut [u8]>,
    ) -> bool;
    /// `names.len()` indices are written to `indices`. `indices` must be at
    /// least that long.
    fn uniform_indices(&mut self, program: GLuint, names: &[&[u8]], indices: &mut [GLuint])
        -> bool;
}

/// State guarded by the manager's lock.
#[derive(Debug, Default)]
struct State {
    program_infos: HashMap<GLuint, Program>,
    shader_info_logs: HashMap<GLuint, Vec<u8>>,
    cached_shader_info_log_bytes: usize,
    shader_invalidation_epochs: HashMap<GLuint, u64>,
    shader_epoch: u64,
    shader_epoch_floor: u64,
}

/// Manages info about OpenGL ES programs.
#[derive(Debug)]
pub struct ProgramInfoManager {
    state: Mutex<State>,
    features: FeatureList,
}

impl Default for ProgramInfoManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgramInfoManager {
    /// A manager with every feature at its default value.
    pub fn new() -> Self {
        Self::with_features(FeatureList::default())
    }

    /// A manager that reads its kill switches from `features`.
    pub fn with_features(features: FeatureList) -> Self {
        Self {
            state: Mutex::new(State::default()),
            features,
        }
    }

    /// Locks the cache. A poisoned lock is used anyway: the C++ `base::Lock`
    /// has no poisoning, so the same state is seen here.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Creates the cache entry for a newly linked `program`. A relink gets a
    /// link count one higher than the entry it replaces.
    pub fn create_info(&self, program: GLuint) {
        let mut state = self.lock();
        let mut link_count = 1;
        if let Some(old) = state.program_infos.remove(&program) {
            link_count = old.link_count().wrapping_add(1);
        }
        let epoch = state.shader_epoch;
        state
            .program_infos
            .insert(program, Program::new(link_count, epoch));
    }

    pub fn delete_info(&self, program: GLuint) {
        self.lock().program_infos.remove(&program);
    }

    /// Clears the cached info log on `glValidateProgram`. `glLinkProgram`
    /// goes through [`ProgramInfoManager::create_info`] instead.
    pub fn invalidate_cached_info_log(&self, program: GLuint) {
        let mut state = self.lock();
        if let Some(info) = state.program_infos.get_mut(&program) {
            info.invalidate_cached_info_log();
        }
    }

    /// Clears the cached shader info log on `glCompileShader` or
    /// `glDeleteShader`.
    pub fn invalidate_cached_shader_info_log(&self, shader: GLuint) {
        let mut state = self.lock();
        if let Some(log) = state.shader_info_logs.remove(&shader) {
            state.cached_shader_info_log_bytes =
                state.cached_shader_info_log_bytes.wrapping_sub(log.len());
        }
        // Cap the tracking map so that repeated compile or delete calls cannot
        // grow it without limit. Clearing it bumps the floor, so that replies
        // already in flight cannot fill the cache with stale logs.
        if state.shader_invalidation_epochs.len() >= MAX_TRACKED_SHADER_INVALIDATION_EPOCHS
            && !state.shader_invalidation_epochs.contains_key(&shader)
        {
            state.shader_invalidation_epochs.clear();
            state.shader_epoch = state.shader_epoch.wrapping_add(1);
            state.shader_epoch_floor = state.shader_epoch;
        }
        state.shader_epoch = state.shader_epoch.wrapping_add(1);
        let epoch = state.shader_epoch;
        state.shader_invalidation_epochs.insert(shader, epoch);
    }

    /// `glGetProgramiv`. Returns false when the cache cannot answer, and the
    /// caller must ask the GPU.
    pub fn get_programiv<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        pname: GLenum,
        params: &mut GLint,
    ) -> bool {
        let ty = match pname {
            GL_ACTIVE_ATTRIBUTES
            | GL_ACTIVE_ATTRIBUTE_MAX_LENGTH
            | GL_ACTIVE_UNIFORMS
            | GL_ACTIVE_UNIFORM_MAX_LENGTH
            | GL_LINK_STATUS => ProgramInfoType::Es2,
            GL_INFO_LOG_LENGTH => {
                if !self.features.is_enabled(&CACHE_PROGRAM_INFO_LOG) {
                    return false;
                }
                ProgramInfoType::InfoLog
            }
            GL_ACTIVE_UNIFORM_BLOCKS | GL_ACTIVE_UNIFORM_BLOCK_MAX_NAME_LENGTH => {
                ProgramInfoType::Es3UniformBlocks
            }
            GL_TRANSFORM_FEEDBACK_BUFFER_MODE
            | GL_TRANSFORM_FEEDBACK_VARYINGS
            | GL_TRANSFORM_FEEDBACK_VARYING_MAX_LENGTH => {
                ProgramInfoType::Es3TransformFeedbackVaryings
            }
            _ => return false,
        };
        self.with_program(gl, program, ty, |info| {
            Some(info.get_programiv(pname, params))
        })
        .unwrap_or(false)
    }

    /// Returns the cached program info log. On a miss this fetches it, and
    /// the function returns true even when the fetch fails, so that the caller
    /// does not send the same request again.
    pub fn get_cached_program_info_log<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        infolog: Option<&mut [u8]>,
    ) -> bool {
        if !self.features.is_enabled(&CACHE_PROGRAM_INFO_LOG) {
            return false;
        }
        let state = self.lock();
        let Some((cached, link_count, validate_count)) =
            state.program_infos.get(&program).map(|info| {
                (
                    info.is_cached(ProgramInfoType::InfoLog),
                    info.link_count(),
                    info.validate_count(),
                )
            })
        else {
            return false;
        };
        if cached {
            if let Some(info) = state.program_infos.get(&program) {
                fill_name_and_length(bufsize, length, infolog, info.cached_info_log());
            }
            return true;
        }
        if validate_count == 0 {
            let (state, ok) =
                self.ensure_program_info(state, gl, program, ProgramInfoType::InfoLog);
            if !ok {
                return false;
            }
            if let Some(info) = state.program_infos.get(&program) {
                fill_name_and_length(bufsize, length, infolog, info.cached_info_log());
                return true;
            }
            return false;
        }

        // glValidateProgram ran since glLinkProgram. Fetch the log directly,
        // cache it if it is small enough and still current, and always return
        // true so the caller does not repeat the request.
        drop(state);
        let mut log = Vec::new();
        let ok = gl.fetch_program_info_log(program, &mut log);
        let mut state = self.lock();
        if ok {
            if log.len() <= MAX_CACHED_PROGRAM_INFO_LOG_LENGTH {
                if let Some(info) = state.program_infos.get_mut(&program) {
                    if info.link_count() == link_count && info.validate_count() == validate_count {
                        info.update_cached_info_log(&log);
                    }
                }
            }
            fill_name_and_length(bufsize, length, infolog, &log);
        } else if let Some(length) = length {
            *length = 0;
        }
        true
    }

    /// Answers `GL_INFO_LOG_LENGTH` for an attached shader from the cache.
    /// Other pnames are never cached.
    pub fn get_cached_shaderiv(&self, shader: GLuint, pname: GLenum, params: &mut GLint) -> bool {
        if pname != GL_INFO_LOG_LENGTH || !self.features.is_enabled(&CACHE_SHADER_INFO_LOG) {
            return false;
        }
        let state = self.lock();
        let Some(log) = state.shader_info_logs.get(&shader) else {
            return false;
        };
        *params = if log.is_empty() {
            0
        } else {
            (log.len() + 1) as GLint
        };
        true
    }

    /// Copies the cached info log of an attached shader.
    pub fn get_cached_shader_info_log(
        &self,
        shader: GLuint,
        bufsize: GLsizei,
        length: Option<&mut GLsizei>,
        infolog: Option<&mut [u8]>,
    ) -> bool {
        if !self.features.is_enabled(&CACHE_SHADER_INFO_LOG) {
            return false;
        }
        let state = self.lock();
        let Some(log) = state.shader_info_logs.get(&shader) else {
            return false;
        };
        fill_name_and_length(bufsize, length, infolog, log);
        true
    }

    /// `glGetActiveUniformsiv`. Returns the cached answer, or asks the GPU
    /// when the cache cannot give one.
    pub fn get_active_uniformsiv<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        count: GLsizei,
        indices: &[GLuint],
        pname: GLenum,
        mut params: Option<&mut [GLint]>,
    ) -> bool {
        let ty = match pname {
            GL_UNIFORM_SIZE | GL_UNIFORM_TYPE | GL_UNIFORM_NAME_LENGTH => ProgramInfoType::Es2,
            GL_UNIFORM_BLOCK_INDEX
            | GL_UNIFORM_OFFSET
            | GL_UNIFORM_ARRAY_STRIDE
            | GL_UNIFORM_MATRIX_STRIDE
            | GL_UNIFORM_IS_ROW_MAJOR => ProgramInfoType::Es3Uniformsiv,
            _ => ProgramInfoType::None,
        };
        if ty != ProgramInfoType::None {
            let answer = self.with_program(gl, program, ty, |info| {
                Some(info.get_uniformsiv(count, indices, pname, params.as_deref_mut()))
            });
            if let Some(ok) = answer {
                return ok;
            }
        }
        gl.active_uniformsiv(program, count, indices, pname, params)
    }

    pub fn get_attrib_location<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        name: &[u8],
    ) -> GLint {
        self.with_program(gl, program, ProgramInfoType::Es2, |info| {
            Some(info.attrib_location(name))
        })
        .unwrap_or_else(|| gl.attrib_location(program, name))
    }

    pub fn get_uniform_location<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        name: &[u8],
    ) -> GLint {
        self.with_program(gl, program, ProgramInfoType::Es2, |info| {
            Some(info.uniform_location(name))
        })
        .unwrap_or_else(|| gl.uniform_location(program, name))
    }

    /// `glGetFragDataIndex`. A non-negative answer from the GPU is cached.
    pub fn get_frag_data_index<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        name: &[u8],
    ) -> GLint {
        // The C++ notes that these indices should be part of the program info
        // fetched from the service (crbug.com/452104). Until then they are
        // cached here.
        if let Some(index) = self.with_program(gl, program, ProgramInfoType::None, |info| {
            let possible = info.frag_data_index(name);
            (possible != -1).then_some(possible)
        }) {
            return index;
        }
        let index = gl.frag_data_index(program, name);
        if index != -1 {
            self.with_program(gl, program, ProgramInfoType::None, |info| {
                info.cache_frag_data_index(name, index);
                Some(())
            });
        }
        index
    }

    /// `glGetFragDataLocation`. A non-negative answer from the GPU is cached.
    pub fn get_frag_data_location<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        name: &[u8],
    ) -> GLint {
        if let Some(location) = self.with_program(gl, program, ProgramInfoType::None, |info| {
            let possible = info.frag_data_location(name);
            (possible != -1).then_some(possible)
        }) {
            return location;
        }
        let location = gl.frag_data_location(program, name);
        if location != -1 {
            self.with_program(gl, program, ProgramInfoType::None, |info| {
                info.cache_frag_data_location(name, location);
                Some(())
            });
        }
        location
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_active_attrib<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        index: GLuint,
        bufsize: GLsizei,
        mut length: Option<&mut GLsizei>,
        mut size: Option<&mut GLint>,
        mut ty: Option<&mut GLenum>,
        mut name: Option<&mut [u8]>,
    ) -> bool {
        let answer = self.with_program(gl, program, ProgramInfoType::Es2, |info| {
            let attrib = info.attrib_info(index as GLint)?;
            if let Some(size) = size.as_deref_mut() {
                *size = attrib.size;
            }
            if let Some(ty) = ty.as_deref_mut() {
                *ty = attrib.ty;
            }
            fill_name_and_length(
                bufsize,
                length.as_deref_mut(),
                name.as_deref_mut(),
                &attrib.name,
            );
            Some(())
        });
        if answer.is_some() {
            return true;
        }
        gl.active_attrib(program, index, bufsize, length, size, ty, name)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_active_uniform<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        index: GLuint,
        bufsize: GLsizei,
        mut length: Option<&mut GLsizei>,
        mut size: Option<&mut GLint>,
        mut ty: Option<&mut GLenum>,
        mut name: Option<&mut [u8]>,
    ) -> bool {
        let answer = self.with_program(gl, program, ProgramInfoType::Es2, |info| {
            let uniform = info.uniform_info(index as GLint)?;
            if let Some(size) = size.as_deref_mut() {
                *size = uniform.size;
            }
            if let Some(ty) = ty.as_deref_mut() {
                *ty = uniform.ty;
            }
            fill_name_and_length(
                bufsize,
                length.as_deref_mut(),
                name.as_deref_mut(),
                &uniform.name,
            );
            Some(())
        });
        if answer.is_some() {
            return true;
        }
        gl.active_uniform(program, index, bufsize, length, size, ty, name)
    }

    pub fn get_uniform_block_index<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        name: &[u8],
    ) -> GLuint {
        self.with_program(gl, program, ProgramInfoType::Es3UniformBlocks, |info| {
            Some(info.uniform_block_index(name))
        })
        .unwrap_or_else(|| gl.uniform_block_index(program, name))
    }

    pub fn get_active_uniform_block_name<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        index: GLuint,
        buf_size: GLsizei,
        mut length: Option<&mut GLsizei>,
        mut name: Option<&mut [u8]>,
    ) -> bool {
        let answer = self.with_program(gl, program, ProgramInfoType::Es3UniformBlocks, |info| {
            let block = info.uniform_block(index)?;
            fill_name_and_length(
                buf_size,
                length.as_deref_mut(),
                name.as_deref_mut(),
                &block.name,
            );
            Some(())
        });
        if answer.is_some() {
            return true;
        }
        gl.active_uniform_block_name(program, index, buf_size, length, name)
    }

    /// `glGetActiveUniformBlockiv`. Answers only the pnames in the cache, and
    /// falls back to the GPU for an empty or too short `params` buffer.
    pub fn get_active_uniform_blockiv<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        index: GLuint,
        pname: GLenum,
        mut params: Option<&mut [GLint]>,
    ) -> bool {
        let valid_pname = matches!(
            pname,
            GL_UNIFORM_BLOCK_BINDING
                | GL_UNIFORM_BLOCK_DATA_SIZE
                | GL_UNIFORM_BLOCK_NAME_LENGTH
                | GL_UNIFORM_BLOCK_ACTIVE_UNIFORMS
                | GL_UNIFORM_BLOCK_ACTIVE_UNIFORM_INDICES
                | GL_UNIFORM_BLOCK_REFERENCED_BY_VERTEX_SHADER
                | GL_UNIFORM_BLOCK_REFERENCED_BY_FRAGMENT_SHADER
        );
        let answer = self.with_program(gl, program, ProgramInfoType::Es3UniformBlocks, |info| {
            if !valid_pname {
                return None;
            }
            let block = info.uniform_block(index)?;
            let params = params.as_deref_mut()?;
            match pname {
                GL_UNIFORM_BLOCK_ACTIVE_UNIFORM_INDICES => {
                    let out = params.get_mut(..block.active_uniform_indices.len())?;
                    for (slot, &uniform) in out.iter_mut().zip(&block.active_uniform_indices) {
                        *slot = uniform as GLint;
                    }
                }
                _ => {
                    let out = params.first_mut()?;
                    *out = match pname {
                        GL_UNIFORM_BLOCK_BINDING => block.binding as GLint,
                        GL_UNIFORM_BLOCK_DATA_SIZE => block.data_size as GLint,
                        GL_UNIFORM_BLOCK_NAME_LENGTH => (block.name.len() + 1) as GLint,
                        GL_UNIFORM_BLOCK_ACTIVE_UNIFORMS => {
                            block.active_uniform_indices.len() as GLint
                        }
                        GL_UNIFORM_BLOCK_REFERENCED_BY_VERTEX_SHADER => {
                            GLint::from(block.referenced_by_vertex_shader)
                        }
                        GL_UNIFORM_BLOCK_REFERENCED_BY_FRAGMENT_SHADER => {
                            GLint::from(block.referenced_by_fragment_shader)
                        }
                        _ => return None,
                    };
                }
            }
            Some(())
        });
        if answer.is_some() {
            return true;
        }
        gl.active_uniform_blockiv(program, index, pname, params)
    }

    /// Sets the binding of uniform block `index` when it is cached. A binding
    /// at or above `GL_MAX_UNIFORM_BUFFER_BINDINGS` is ignored.
    pub fn uniform_block_binding<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        index: GLuint,
        binding: GLuint,
    ) {
        let max_bindings = gl.max_uniform_buffer_bindings() as GLuint;
        if binding < max_bindings {
            self.with_program(gl, program, ProgramInfoType::None, |info| {
                info.uniform_block_binding(index, binding);
                Some(())
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_transform_feedback_varying<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        index: GLuint,
        bufsize: GLsizei,
        mut length: Option<&mut GLsizei>,
        mut size: Option<&mut GLsizei>,
        mut ty: Option<&mut GLenum>,
        mut name: Option<&mut [u8]>,
    ) -> bool {
        let answer = self.with_program(
            gl,
            program,
            ProgramInfoType::Es3TransformFeedbackVaryings,
            |info| {
                let varying = info.transform_feedback_varying(index)?;
                if let Some(size) = size.as_deref_mut() {
                    *size = varying.size;
                }
                if let Some(ty) = ty.as_deref_mut() {
                    *ty = varying.ty;
                }
                fill_name_and_length(
                    bufsize,
                    length.as_deref_mut(),
                    name.as_deref_mut(),
                    &varying.name,
                );
                Some(())
            },
        );
        if answer.is_some() {
            return true;
        }
        gl.transform_feedback_varying(program, index, bufsize, length, size, ty, name)
    }

    /// `glGetUniformIndices`. `names.len()` indices are written, so `indices`
    /// must be at least that long, or the call returns false.
    pub fn get_uniform_indices<G: ProgramInfoGl + ?Sized>(
        &self,
        gl: &mut G,
        program: GLuint,
        names: &[&[u8]],
        indices: &mut [GLuint],
    ) -> bool {
        let Some(out) = indices.get_mut(..names.len()) else {
            return false;
        };
        let answer = self.with_program(gl, program, ProgramInfoType::Es2, |info| {
            for (slot, &name) in out.iter_mut().zip(names) {
                *slot = info.uniform_index(name);
            }
            Some(())
        });
        if answer.is_some() {
            return true;
        }
        gl.uniform_indices(program, names, indices)
    }

    /// Stores a reply from the GPU for `program`, if its link count is still
    /// `link_count`. A reply for an older link is dropped.
    pub fn update_program_info(
        &self,
        program: GLuint,
        link_count: u32,
        data: &[u8],
        ty: ProgramInfoType,
    ) {
        let mut state = self.lock();
        let epoch = match state.program_infos.get_mut(&program) {
            Some(info) if info.link_count() == link_count => {
                match ty {
                    ProgramInfoType::Es2 => info.update_es2(data),
                    ProgramInfoType::Es3UniformBlocks => info.update_es3_uniform_blocks(data),
                    ProgramInfoType::Es3TransformFeedbackVaryings => {
                        info.update_es3_transform_feedback_varyings(data)
                    }
                    ProgramInfoType::Es3Uniformsiv => info.update_es3_uniformsiv(data),
                    // The C++ NOTREACHED()s here.
                    ProgramInfoType::InfoLog | ProgramInfoType::None => {}
                }
                Some(info.link_shader_epoch())
            }
            _ => None,
        };
        if let (ProgramInfoType::Es2, Some(epoch)) = (ty, epoch) {
            update_cached_shader_info_logs(&mut state, &self.features, data, epoch);
        }
    }

    /// Runs `f` on the cached entry for `program`, after making sure that
    /// `ty` is cached, which may fetch it from the GPU. Returns `None` when
    /// the program does not exist, or when the cache cannot be filled.
    fn with_program<G, R>(
        &self,
        gl: &mut G,
        program: GLuint,
        ty: ProgramInfoType,
        f: impl FnOnce(&mut Program) -> Option<R>,
    ) -> Option<R>
    where
        G: ProgramInfoGl + ?Sized,
    {
        let state = self.lock();
        let (mut state, found) = self.ensure_program_info(state, gl, program, ty);
        if !found {
            return None;
        }
        state.program_infos.get_mut(&program).and_then(f)
    }

    /// `GetProgramInfo` in the C++. Returns the guard back, because the lock
    /// may have been released and taken again during a GPU call. The flag says
    /// whether the entry for `ty` is cached and ready to read.
    fn ensure_program_info<'a, G>(
        &'a self,
        state: MutexGuard<'a, State>,
        gl: &mut G,
        program: GLuint,
        ty: ProgramInfoType,
    ) -> (MutexGuard<'a, State>, bool)
    where
        G: ProgramInfoGl + ?Sized,
    {
        let Some((cached, link_count, validate_count)) = state
            .program_infos
            .get(&program)
            .map(|info| (info.is_cached(ty), info.link_count(), info.validate_count()))
        else {
            return (state, false);
        };
        if cached {
            return (state, true);
        }
        if ty == ProgramInfoType::InfoLog {
            self.fill_info_log(state, gl, program, link_count, validate_count)
        } else {
            self.fill_reply(state, gl, program, link_count, ty)
        }
    }

    fn fill_info_log<'a, G>(
        &'a self,
        state: MutexGuard<'a, State>,
        gl: &mut G,
        program: GLuint,
        link_count: u32,
        validate_count: u32,
    ) -> (MutexGuard<'a, State>, bool)
    where
        G: ProgramInfoGl + ?Sized,
    {
        if validate_count == 0 {
            // No validate since the link: the ES 2 reply carries the log.
            let mut result = Vec::new();
            drop(state);
            gl.fetch_program_info(program, &mut result);
            let mut state = self.lock();
            let outcome = match state.program_infos.get_mut(&program) {
                Some(info) if info.link_count() == link_count => {
                    info.update_es2(&result);
                    Some((
                        info.is_cached(ProgramInfoType::InfoLog),
                        info.link_shader_epoch(),
                    ))
                }
                _ => None,
            };
            let Some((cached, epoch)) = outcome else {
                return (state, false);
            };
            update_cached_shader_info_logs(&mut state, &self.features, &result, epoch);
            return (state, cached);
        }

        let mut log = Vec::new();
        drop(state);
        let ok = gl.fetch_program_info_log(program, &mut log);
        let mut state = self.lock();
        if !ok || log.len() > MAX_CACHED_PROGRAM_INFO_LOG_LENGTH {
            return (state, false);
        }
        let stored = match state.program_infos.get_mut(&program) {
            Some(info)
                if info.link_count() == link_count && info.validate_count() == validate_count =>
            {
                info.update_cached_info_log(&log);
                true
            }
            _ => false,
        };
        (state, stored)
    }

    fn fill_reply<'a, G>(
        &'a self,
        state: MutexGuard<'a, State>,
        gl: &mut G,
        program: GLuint,
        link_count: u32,
        ty: ProgramInfoType,
    ) -> (MutexGuard<'a, State>, bool)
    where
        G: ProgramInfoGl + ?Sized,
    {
        if matches!(ty, ProgramInfoType::InfoLog | ProgramInfoType::None) {
            return (state, false);
        }
        let mut result = Vec::new();
        drop(state);
        match ty {
            ProgramInfoType::Es2 => gl.fetch_program_info(program, &mut result),
            ProgramInfoType::Es3UniformBlocks => gl.fetch_uniform_blocks(program, &mut result),
            ProgramInfoType::Es3TransformFeedbackVaryings => {
                gl.fetch_transform_feedback_varyings(program, &mut result)
            }
            ProgramInfoType::Es3Uniformsiv => gl.fetch_uniforms_es3(program, &mut result),
            ProgramInfoType::InfoLog | ProgramInfoType::None => {}
        }
        // The lock was released during the GPU call, so another thread may
        // have relinked or deleted the program. Look it up again, and drop the
        // reply if it is for a different link.
        let mut state = self.lock();
        let outcome = match state.program_infos.get_mut(&program) {
            Some(info) if info.link_count() == link_count => {
                match ty {
                    ProgramInfoType::Es2 => info.update_es2(&result),
                    ProgramInfoType::Es3UniformBlocks => info.update_es3_uniform_blocks(&result),
                    ProgramInfoType::Es3TransformFeedbackVaryings => {
                        info.update_es3_transform_feedback_varyings(&result)
                    }
                    ProgramInfoType::Es3Uniformsiv => info.update_es3_uniformsiv(&result),
                    ProgramInfoType::InfoLog | ProgramInfoType::None => {}
                }
                Some(info.link_shader_epoch())
            }
            _ => None,
        };
        let Some(epoch) = outcome else {
            return (state, false);
        };
        if ty == ProgramInfoType::Es2 {
            update_cached_shader_info_logs(&mut state, &self.features, &result, epoch);
        }
        (state, true)
    }
}

/// Caches the attached shader info logs bundled in an ES 2 reply.
///
/// Logs are skipped when the shader was invalidated after the link that
/// produced the reply, when the entry is malformed, when a limit is reached,
/// or when the feature is off.
fn update_cached_shader_info_logs(
    state: &mut State,
    features: &FeatureList,
    result: &[u8],
    link_shader_epoch: u64,
) {
    if !features.is_enabled(&CACHE_SHADER_INFO_LOG) || state.shader_epoch_floor > link_shader_epoch
    {
        return;
    }
    let Some(header) = ProgramInfoHeader::read(&mut Reader::new(result)) else {
        return;
    };
    let offset = header.shader_info_logs_offset as usize;
    if header.num_shader_info_logs == 0
        || offset < PROGRAM_INFO_HEADER_SIZE
        || offset > result.len()
    {
        return;
    }
    let max_entries = (result.len() - offset) / SHADER_INFO_LOG_ENTRY_SIZE;
    if header.num_shader_info_logs as usize > max_entries {
        return;
    }
    for i in 0..header.num_shader_info_logs as usize {
        let Some(entry_bytes) = result.get(offset + i * SHADER_INFO_LOG_ENTRY_SIZE..) else {
            continue;
        };
        let Some(entry) = ShaderInfoLogEntry::read(&mut Reader::new(entry_bytes)) else {
            continue;
        };
        let log_offset = entry.info_log_offset as usize;
        let log_length = entry.info_log_length as usize;
        if entry.shader_client_id == 0
            || log_offset < PROGRAM_INFO_HEADER_SIZE
            || log_offset > result.len()
            || log_length > result.len() - log_offset
            || entry.info_log_length > MAX_CACHED_SHADER_INFO_LOGS_TOTAL_LENGTH
        {
            continue;
        }
        if let Some(&epoch) = state
            .shader_invalidation_epochs
            .get(&entry.shader_client_id)
        {
            if epoch > link_shader_epoch {
                continue;
            }
        }
        if state.shader_info_logs.len() >= MAX_CACHED_SHADER_INFO_LOG_ENTRIES
            || log_length
                > MAX_TOTAL_CACHED_SHADER_INFO_LOG_BYTES
                    .wrapping_sub(state.cached_shader_info_log_bytes)
        {
            continue;
        }
        if state.shader_info_logs.contains_key(&entry.shader_client_id) {
            continue;
        }
        let Some(log) = subspan(result, log_offset, log_length) else {
            continue;
        };
        state.cached_shader_info_log_bytes =
            state.cached_shader_info_log_bytes.wrapping_add(log.len());
        state
            .shader_info_logs
            .insert(entry.shader_client_id, log.to_vec());
    }
}

/// Writes `string` into `name` (at most `bufsize` bytes, including the NUL)
/// and sets `length` to the number of bytes written, without the NUL. This is
/// the shared helper for the GetActive*/GetTransformFeedbackVarying answers.
///
/// The copy is also limited to `name.len() - 1`. `length` reports the size of
/// the copy.
fn fill_name_and_length(
    bufsize: GLsizei,
    length: Option<&mut GLsizei>,
    name: Option<&mut [u8]>,
    string: &[u8],
) {
    let mut max_length: GLsizei = 0;
    if let Some(name) = name {
        if bufsize > 0 && !name.is_empty() {
            let string_len = GLsizei::try_from(string.len()).unwrap_or(GLsizei::MAX);
            let buffer_room = GLsizei::try_from(name.len() - 1).unwrap_or(GLsizei::MAX);
            max_length = (bufsize - 1).min(string_len).min(buffer_room);
            let n = max_length as usize;
            if let (Some(dst), Some(src)) = (name.get_mut(..n), string.get(..n)) {
                dst.copy_from_slice(src);
            }
            if let Some(nul) = name.get_mut(n) {
                *nul = 0;
            }
        }
    }
    if let Some(length) = length {
        *length = max_length;
    }
}

#[cfg(test)]
mod tests;
