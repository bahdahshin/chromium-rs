// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `program_info_manager_unittest.cc`.
//!
//! The C++ fixtures build `ProgramES2Data` and the other reply structs in
//! memory. Here the same bytes are laid out by hand, with the offsets the C++
//! `ComputeOffset` calls would produce, so the inputs are identical.

use super::*;
use crate::gl::{
    GLenum, GLint, GLsizei, GLuint, GL_ACTIVE_ATTRIBUTES, GL_ACTIVE_ATTRIBUTE_MAX_LENGTH,
    GL_ACTIVE_UNIFORMS, GL_ACTIVE_UNIFORM_BLOCKS, GL_ACTIVE_UNIFORM_BLOCK_MAX_NAME_LENGTH,
    GL_ACTIVE_UNIFORM_MAX_LENGTH, GL_COMPILE_STATUS, GL_FLOAT, GL_FLOAT_MAT4, GL_FLOAT_VEC2,
    GL_FLOAT_VEC4, GL_INFO_LOG_LENGTH, GL_INT, GL_INVALID_INDEX, GL_LINK_STATUS,
    GL_SEPARATE_ATTRIBS, GL_SHADER_TYPE, GL_TRANSFORM_FEEDBACK_BUFFER_MODE,
    GL_TRANSFORM_FEEDBACK_VARYINGS, GL_TRANSFORM_FEEDBACK_VARYING_MAX_LENGTH,
    GL_UNIFORM_ARRAY_STRIDE, GL_UNIFORM_BLOCK_ACTIVE_UNIFORMS,
    GL_UNIFORM_BLOCK_ACTIVE_UNIFORM_INDICES, GL_UNIFORM_BLOCK_BINDING, GL_UNIFORM_BLOCK_DATA_SIZE,
    GL_UNIFORM_BLOCK_INDEX, GL_UNIFORM_BLOCK_NAME_LENGTH,
    GL_UNIFORM_BLOCK_REFERENCED_BY_FRAGMENT_SHADER, GL_UNIFORM_BLOCK_REFERENCED_BY_VERTEX_SHADER,
    GL_UNIFORM_IS_ROW_MAJOR, GL_UNIFORM_MATRIX_STRIDE, GL_UNIFORM_NAME_LENGTH, GL_UNIFORM_OFFSET,
    GL_UNIFORM_SIZE, GL_UNIFORM_TYPE,
};

const CLIENT_PROGRAM_ID: GLuint = 321;

/// Writes `value` as a little-endian u32 at `offset`.
fn put(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// A manager with `CLIENT_PROGRAM_ID` created, as in the C++ `SetUp`.
fn manager() -> ProgramInfoManager {
    let manager = ProgramInfoManager::new();
    manager.create_info(CLIENT_PROGRAM_ID);
    manager
}

/// Runs `f` on the cached program `CLIENT_PROGRAM_ID`.
fn with_program<R>(manager: &ProgramInfoManager, f: impl FnOnce(&mut Program) -> R) -> R {
    let mut state = manager.lock();
    let program = state
        .program_infos
        .get_mut(&CLIENT_PROGRAM_ID)
        .expect("program is created by manager()");
    f(program)
}

/// A GL that must never be called. The C++ tests pass `nullptr` for the
/// `GLES2Implementation`, so every answer must come from the cache.
struct NoGl;

fn no_gl(call: &str) -> ! {
    panic!("unexpected GL call: {call}")
}

impl ProgramInfoGl for NoGl {
    fn max_uniform_buffer_bindings(&self) -> GLint {
        no_gl("max_uniform_buffer_bindings")
    }
    fn fetch_program_info(&mut self, _program: GLuint, _result: &mut Vec<u8>) {
        no_gl("fetch_program_info")
    }
    fn fetch_uniform_blocks(&mut self, _program: GLuint, _result: &mut Vec<u8>) {
        no_gl("fetch_uniform_blocks")
    }
    fn fetch_transform_feedback_varyings(&mut self, _program: GLuint, _result: &mut Vec<u8>) {
        no_gl("fetch_transform_feedback_varyings")
    }
    fn fetch_uniforms_es3(&mut self, _program: GLuint, _result: &mut Vec<u8>) {
        no_gl("fetch_uniforms_es3")
    }
    fn fetch_program_info_log(&mut self, _program: GLuint, _log: &mut Vec<u8>) -> bool {
        no_gl("fetch_program_info_log")
    }
    fn active_uniformsiv(
        &mut self,
        _program: GLuint,
        _count: GLsizei,
        _indices: &[GLuint],
        _pname: GLenum,
        _params: Option<&mut [GLint]>,
    ) -> bool {
        no_gl("active_uniformsiv")
    }
    fn attrib_location(&mut self, _program: GLuint, _name: &[u8]) -> GLint {
        no_gl("attrib_location")
    }
    fn uniform_location(&mut self, _program: GLuint, _name: &[u8]) -> GLint {
        no_gl("uniform_location")
    }
    fn frag_data_index(&mut self, _program: GLuint, _name: &[u8]) -> GLint {
        no_gl("frag_data_index")
    }
    fn frag_data_location(&mut self, _program: GLuint, _name: &[u8]) -> GLint {
        no_gl("frag_data_location")
    }
    fn active_attrib(
        &mut self,
        _program: GLuint,
        _index: GLuint,
        _bufsize: GLsizei,
        _length: Option<&mut GLsizei>,
        _size: Option<&mut GLint>,
        _ty: Option<&mut GLenum>,
        _name: Option<&mut [u8]>,
    ) -> bool {
        no_gl("active_attrib")
    }
    fn active_uniform(
        &mut self,
        _program: GLuint,
        _index: GLuint,
        _bufsize: GLsizei,
        _length: Option<&mut GLsizei>,
        _size: Option<&mut GLint>,
        _ty: Option<&mut GLenum>,
        _name: Option<&mut [u8]>,
    ) -> bool {
        no_gl("active_uniform")
    }
    fn uniform_block_index(&mut self, _program: GLuint, _name: &[u8]) -> GLuint {
        no_gl("uniform_block_index")
    }
    fn active_uniform_block_name(
        &mut self,
        _program: GLuint,
        _index: GLuint,
        _buf_size: GLsizei,
        _length: Option<&mut GLsizei>,
        _name: Option<&mut [u8]>,
    ) -> bool {
        no_gl("active_uniform_block_name")
    }
    fn active_uniform_blockiv(
        &mut self,
        _program: GLuint,
        _index: GLuint,
        _pname: GLenum,
        _params: Option<&mut [GLint]>,
    ) -> bool {
        no_gl("active_uniform_blockiv")
    }
    fn transform_feedback_varying(
        &mut self,
        _program: GLuint,
        _index: GLuint,
        _bufsize: GLsizei,
        _length: Option<&mut GLsizei>,
        _size: Option<&mut GLsizei>,
        _ty: Option<&mut GLenum>,
        _name: Option<&mut [u8]>,
    ) -> bool {
        no_gl("transform_feedback_varying")
    }
    fn uniform_indices(
        &mut self,
        _program: GLuint,
        _names: &[&[u8]],
        _indices: &mut [GLuint],
    ) -> bool {
        no_gl("uniform_indices")
    }
}

/// `ProgramES2Data` (92 bytes). Names are `"cow"` (length 3) and `"bull[0]"`
/// (length 7), stored with their NUL terminators.
///
/// Layout: header 0..28, uniforms 28..68, loc0 68..72, loc1 72..80,
/// name0 80..84, name1 84..92.
fn es2_data() -> Vec<u8> {
    let mut b = vec![0u8; 92];
    put(&mut b, 0, 1); // link_status
    put(&mut b, 4, 0); // num_attribs
    put(&mut b, 8, 2); // num_uniforms
                       // uniforms[0]
    put(&mut b, 28, GL_FLOAT);
    put(&mut b, 32, 1);
    put(&mut b, 36, 68);
    put(&mut b, 40, 80);
    put(&mut b, 44, 3);
    // uniforms[1]
    put(&mut b, 48, GL_FLOAT_VEC4);
    put(&mut b, 52, 2);
    put(&mut b, 56, 72);
    put(&mut b, 60, 84);
    put(&mut b, 64, 7);
    put(&mut b, 68, 1); // uniform_loc0
    put(&mut b, 72, 2); // uniform_loc1[0]
    put(&mut b, 76, 3); // uniform_loc1[1]
    b[80..84].copy_from_slice(b"cow\0");
    b[84..92].copy_from_slice(b"bull[0]\0");
    b
}

/// `UniformBlocksData` (92 bytes). Names are `"cow"` and `"chicken"`, with
/// name_length counting the NUL.
///
/// Layout: header 0..4, entry 4..68, name0 68..72, indices0 72..80,
/// name1 80..88, indices1 88..92.
fn uniform_blocks_data() -> Vec<u8> {
    let mut b = vec![0u8; 92];
    put(&mut b, 0, 2); // num_uniform_blocks
                       // entry[0]
    put(&mut b, 4, 0); // binding
    put(&mut b, 8, 8); // data_size
    put(&mut b, 12, 68); // name_offset
    put(&mut b, 16, 4); // name_length
    put(&mut b, 20, 2); // active_uniforms
    put(&mut b, 24, 72); // active_uniform_offset
    put(&mut b, 28, 1); // referenced_by_vertex_shader
    put(&mut b, 32, 0); // referenced_by_fragment_shader
                        // entry[1]
    put(&mut b, 36, 1);
    put(&mut b, 40, 4);
    put(&mut b, 44, 80);
    put(&mut b, 48, 8);
    put(&mut b, 52, 1);
    put(&mut b, 56, 88);
    put(&mut b, 60, 0);
    put(&mut b, 64, 1);
    b[68..72].copy_from_slice(b"cow\0");
    put(&mut b, 72, 1); // indices0[0]
    put(&mut b, 76, 2); // indices0[1]
    b[80..88].copy_from_slice(b"chicken\0");
    put(&mut b, 88, 3); // indices1[0]
    b
}

/// `UniformsES3Data` (44 bytes).
fn uniforms_es3_data() -> Vec<u8> {
    let mut b = vec![0u8; 44];
    put(&mut b, 0, 2); // num_uniforms
                       // entry[0]
    put(&mut b, 4, 1); // block_index
    put(&mut b, 8, 2); // offset
    put(&mut b, 12, 3); // array_stride
    put(&mut b, 16, 4); // matrix_stride
    put(&mut b, 20, 0); // is_row_major
                        // entry[1]
    put(&mut b, 24, 5);
    put(&mut b, 28, 6);
    put(&mut b, 32, 7);
    put(&mut b, 36, 8);
    put(&mut b, 40, 1);
    b
}

/// `TransformFeedbackVaryingsData` (52 bytes). Names are `"cow"` and
/// `"chicken"`, with name_length counting the NUL.
///
/// Layout: header 0..8, entry 8..40, name0 40..44, name1 44..52.
fn transform_feedback_varyings_data() -> Vec<u8> {
    let mut b = vec![0u8; 52];
    put(&mut b, 0, GL_SEPARATE_ATTRIBS); // transform_feedback_buffer_mode
    put(&mut b, 4, 2); // num_transform_feedback_varyings
                       // entry[0]
    put(&mut b, 8, 1); // size
    put(&mut b, 12, GL_FLOAT_VEC2); // type
    put(&mut b, 16, 40); // name_offset
    put(&mut b, 20, 4); // name_length
                        // entry[1]
    put(&mut b, 24, 2);
    put(&mut b, 28, GL_FLOAT);
    put(&mut b, 32, 44);
    put(&mut b, 36, 8);
    b[40..44].copy_from_slice(b"cow\0");
    b[44..52].copy_from_slice(b"chicken\0");
    b
}

/// The reply that `BuildShaderLogsPayload` builds: a header with link_status
/// 1, then each log's bytes, then the entry array.
fn build_shader_logs_payload(logs: &[(GLuint, &[u8])]) -> Vec<u8> {
    let mut buf = vec![0u8; PROGRAM_INFO_HEADER_LEN];
    put(&mut buf, 0, 1); // link_status
    let mut entries: Vec<(GLuint, u32, u32)> = Vec::new();
    for &(id, log) in logs {
        let offset = buf.len() as u32;
        buf.extend_from_slice(log);
        entries.push((id, offset, log.len() as u32));
    }
    if !entries.is_empty() {
        let entries_offset = buf.len() as u32;
        for (id, offset, length) in &entries {
            buf.extend_from_slice(&id.to_le_bytes());
            buf.extend_from_slice(&offset.to_le_bytes());
            buf.extend_from_slice(&length.to_le_bytes());
        }
        put(&mut buf, 20, entries_offset); // shader_info_logs_offset
        put(&mut buf, 24, entries.len() as u32); // num_shader_info_logs
    }
    buf
}

/// Size of `ProgramInfoHeader` in the reply.
const PROGRAM_INFO_HEADER_LEN: usize = 28;

#[test]
fn update_es2() {
    let m = manager();
    let data = es2_data();
    with_program(&m, |p| {
        assert!(!p.is_cached(ProgramInfoType::Es2));
        p.update_es2(&data);
        assert!(p.is_cached(ProgramInfoType::Es2));

        let mut params: GLint = 0;
        assert!(p.get_programiv(GL_LINK_STATUS, &mut params));
        assert_ne!(0, params);

        params = 0;
        assert!(p.get_programiv(GL_ACTIVE_ATTRIBUTES, &mut params));
        assert_eq!(0, params);
        params = 0;
        assert!(p.get_programiv(GL_ACTIVE_ATTRIBUTE_MAX_LENGTH, &mut params));
        assert_eq!(0, params);

        params = 0;
        assert!(p.get_programiv(GL_ACTIVE_UNIFORMS, &mut params));
        assert_eq!(2, params);
        let mut active_uniform_max_length: GLint = 0;
        assert!(p.get_programiv(GL_ACTIVE_UNIFORM_MAX_LENGTH, &mut active_uniform_max_length));

        let names: [&[u8]; 2] = [b"cow", b"bull[0]"];
        let types = [GL_FLOAT, GL_FLOAT_VEC4];
        let sizes: [GLsizei; 2] = [1, 2];
        let locations: [&[GLint]; 2] = [&[1], &[2, 3]];
        for ii in 0..2 {
            let info = p.uniform_info(ii as GLint).expect("uniform info");
            assert_eq!(types[ii], info.ty);
            assert_eq!(sizes[ii], info.size);
            assert!(names[0].len() < active_uniform_max_length as usize);
            assert_eq!(names[ii], info.name.as_slice());
            assert_eq!(names[ii].last() == Some(&b']'), info.is_array);
            assert_eq!(sizes[ii] as usize, info.element_locations.len());
            assert_eq!(locations[ii], info.element_locations.as_slice());
        }
    });
}

#[test]
fn update_es3_uniform_blocks() {
    let m = manager();
    let data = uniform_blocks_data();
    let names: [&[u8]; 2] = [b"cow", b"chicken"];
    let indices: [&[GLuint]; 2] = [&[1, 2], &[3]];
    with_program(&m, |p| {
        assert!(!p.is_cached(ProgramInfoType::Es3UniformBlocks));
        p.update_es3_uniform_blocks(&data);
        assert!(p.is_cached(ProgramInfoType::Es3UniformBlocks));

        let mut uniform_block_count: GLint = 0;
        assert!(p.get_programiv(GL_ACTIVE_UNIFORM_BLOCKS, &mut uniform_block_count));
        assert_eq!(2, uniform_block_count);
        let mut max_name_length: GLint = 0;
        assert!(p.get_programiv(
            GL_ACTIVE_UNIFORM_BLOCK_MAX_NAME_LENGTH,
            &mut max_name_length
        ));

        let bindings: [GLuint; 2] = [0, 1];
        let data_sizes: [GLuint; 2] = [8, 4];
        let vertex: [bool; 2] = [true, false];
        let fragment: [bool; 2] = [false, true];
        for (ii, &name) in names.iter().enumerate() {
            assert_eq!(ii as GLuint, p.uniform_block_index(name));
            let block = p.uniform_block(ii as GLuint).expect("uniform block");
            assert_eq!(bindings[ii], block.binding);
            assert_eq!(data_sizes[ii], block.data_size);
            assert_eq!(indices[ii], block.active_uniform_indices.as_slice());
            assert_eq!(vertex[ii], block.referenced_by_vertex_shader != 0);
            assert_eq!(fragment[ii], block.referenced_by_fragment_shader != 0);
            assert_eq!(name, block.name.as_slice());
            assert!(max_name_length > block.name.len() as GLint);
        }

        assert_eq!(GL_INVALID_INDEX, p.uniform_block_index(b"BadName"));
        assert!(p.uniform_block(2).is_none());
    });
}

#[test]
fn update_es3_transform_feedback_varyings() {
    let m = manager();
    let data = transform_feedback_varyings_data();
    let names: [&[u8]; 2] = [b"cow", b"chicken"];
    with_program(&m, |p| {
        assert!(!p.is_cached(ProgramInfoType::Es3TransformFeedbackVaryings));
        p.update_es3_transform_feedback_varyings(&data);
        assert!(p.is_cached(ProgramInfoType::Es3TransformFeedbackVaryings));

        let mut buffer_mode: GLint = 0;
        assert!(p.get_programiv(GL_TRANSFORM_FEEDBACK_BUFFER_MODE, &mut buffer_mode));
        assert_eq!(GL_SEPARATE_ATTRIBS as GLint, buffer_mode);
        let mut varying_count: GLint = 0;
        assert!(p.get_programiv(GL_TRANSFORM_FEEDBACK_VARYINGS, &mut varying_count));
        assert_eq!(2, varying_count);
        let mut max_name_length: GLint = 0;
        assert!(p.get_programiv(
            GL_TRANSFORM_FEEDBACK_VARYING_MAX_LENGTH,
            &mut max_name_length
        ));

        let sizes: [GLsizei; 2] = [1, 2];
        let types = [GL_FLOAT_VEC2, GL_FLOAT];
        for ii in 0..2 {
            let varying = p.transform_feedback_varying(ii as GLuint).expect("varying");
            assert_eq!(sizes[ii], varying.size);
            assert_eq!(types[ii], varying.ty);
            assert_eq!(names[ii], varying.name.as_slice());
            assert!(max_name_length > varying.name.len() as GLint);
        }
        assert!(p.transform_feedback_varying(2).is_none());
    });
}

#[test]
fn get_uniform_block_index_cached() {
    let m = manager();
    let data = uniform_blocks_data();
    with_program(&m, |p| p.update_es3_uniform_blocks(&data));
    let mut gl = NoGl;

    assert_eq!(
        0,
        m.get_uniform_block_index(&mut gl, CLIENT_PROGRAM_ID, b"cow")
    );
    assert_eq!(
        1,
        m.get_uniform_block_index(&mut gl, CLIENT_PROGRAM_ID, b"chicken")
    );
    assert_eq!(
        GL_INVALID_INDEX,
        m.get_uniform_block_index(&mut gl, CLIENT_PROGRAM_ID, b"BadName")
    );
}

#[test]
fn get_active_uniform_block_name_cached() {
    let m = manager();
    let data = uniform_blocks_data();
    with_program(&m, |p| p.update_es3_uniform_blocks(&data));
    let mut gl = NoGl;

    let buf_size: GLsizei = 8;
    let mut buffer = vec![0u8; buf_size as usize];
    let mut length: GLsizei = 0;
    assert!(m.get_active_uniform_block_name(
        &mut gl,
        CLIENT_PROGRAM_ID,
        0,
        buf_size,
        Some(&mut length),
        Some(buffer.as_mut_slice()),
    ));
    assert_eq!(3, length);
    assert_eq!(b"cow\0", &buffer[..4]);

    assert!(m.get_active_uniform_block_name(
        &mut gl,
        CLIENT_PROGRAM_ID,
        1,
        buf_size,
        Some(&mut length),
        Some(buffer.as_mut_slice()),
    ));
    assert_eq!(7, length);
    assert_eq!(b"chicken\0", &buffer[..8]);

    // length == nullptr.
    assert!(m.get_active_uniform_block_name(
        &mut gl,
        CLIENT_PROGRAM_ID,
        0,
        buf_size,
        None,
        Some(buffer.as_mut_slice()),
    ));
    assert_eq!(b"cow\0", &buffer[..4]);

    // buffer == nullptr.
    length = -1;
    assert!(m.get_active_uniform_block_name(
        &mut gl,
        CLIENT_PROGRAM_ID,
        0,
        buf_size,
        Some(&mut length),
        None,
    ));
    assert_eq!(0, length);

    // buf_size smaller than the string size.
    let buf_size: GLsizei = 3;
    assert!(m.get_active_uniform_block_name(
        &mut gl,
        CLIENT_PROGRAM_ID,
        0,
        buf_size,
        Some(&mut length),
        Some(buffer.as_mut_slice()),
    ));
    assert_eq!(buf_size, length + 1);
    assert_eq!(b"co", &buffer[..2]);
}

#[test]
fn get_active_uniform_blockiv_cached() {
    let m = manager();
    let data = uniform_blocks_data();
    with_program(&m, |p| p.update_es3_uniform_blocks(&data));
    let mut gl = NoGl;

    let names: [&[u8]; 2] = [b"cow", b"chicken"];
    let indices: [&[GLuint]; 2] = [&[1, 2], &[3]];
    let active_counts: [GLint; 2] = [2, 1];
    for ii in 0..2 {
        let block = ii as GLuint;
        let mut params = [0 as GLint; 2];

        let mut get = |pname: GLenum, params: &mut [GLint; 2]| {
            m.get_active_uniform_blockiv(
                &mut gl,
                CLIENT_PROGRAM_ID,
                block,
                pname,
                Some(params.as_mut_slice()),
            )
        };

        assert!(get(GL_UNIFORM_BLOCK_BINDING, &mut params));
        assert_eq!(ii as GLint, params[0]);

        assert!(get(GL_UNIFORM_BLOCK_DATA_SIZE, &mut params));
        assert_eq!([8, 4][ii], params[0]);

        assert!(get(GL_UNIFORM_BLOCK_NAME_LENGTH, &mut params));
        assert_eq!(names[ii].len() as GLint + 1, params[0]);

        assert!(get(GL_UNIFORM_BLOCK_ACTIVE_UNIFORMS, &mut params));
        assert_eq!(active_counts[ii], params[0]);

        assert!(get(GL_UNIFORM_BLOCK_ACTIVE_UNIFORM_INDICES, &mut params));
        for (uu, &index) in indices[ii].iter().enumerate() {
            assert_eq!(index as GLint, params[uu]);
        }

        assert!(get(
            GL_UNIFORM_BLOCK_REFERENCED_BY_VERTEX_SHADER,
            &mut params
        ));
        assert_eq!([1, 0][ii], params[0]);

        assert!(get(
            GL_UNIFORM_BLOCK_REFERENCED_BY_FRAGMENT_SHADER,
            &mut params
        ));
        assert_eq!([0, 1][ii], params[0]);
    }
}

#[test]
fn get_transform_feedback_varying_cached() {
    let m = manager();
    let data = transform_feedback_varyings_data();
    with_program(&m, |p| p.update_es3_transform_feedback_varyings(&data));
    let mut gl = NoGl;

    let names: [&[u8]; 2] = [b"cow", b"chicken"];
    let sizes: [GLsizei; 2] = [1, 2];
    let types = [GL_FLOAT_VEC2, GL_FLOAT];
    let buf_size: GLsizei = 8;
    for ii in 0..2 {
        let mut buffer = vec![0u8; buf_size as usize];
        let mut length: GLsizei = 0;
        let mut size: GLsizei = 0;
        let mut ty: GLenum = 0;
        assert!(m.get_transform_feedback_varying(
            &mut gl,
            CLIENT_PROGRAM_ID,
            ii as GLuint,
            buf_size,
            Some(&mut length),
            Some(&mut size),
            Some(&mut ty),
            Some(buffer.as_mut_slice()),
        ));
        assert_eq!(sizes[ii], size);
        assert_eq!(types[ii], ty);
        assert_eq!(names[ii], &buffer[..names[ii].len()]);
        assert_eq!(names[ii].len() as GLsizei, length);
    }
}

#[test]
fn get_uniform_indices() {
    let m = manager();
    let data = es2_data();
    with_program(&m, |p| p.update_es2(&data));
    let mut gl = NoGl;

    // Original order.
    let names: [&[u8]; 2] = [b"cow", b"bull[0]"];
    let mut indices = [0 as GLuint; 2];
    assert!(m.get_uniform_indices(&mut gl, CLIENT_PROGRAM_ID, &names, &mut indices));
    assert_eq!([0, 1], indices);

    // Switched order.
    let names: [&[u8]; 2] = [b"bull[0]", b"cow"];
    assert!(m.get_uniform_indices(&mut gl, CLIENT_PROGRAM_ID, &names, &mut indices));
    assert_eq!([1, 0], indices);

    // With a bad name.
    let names: [&[u8]; 2] = [b"bull[0]", b"BadName"];
    assert!(m.get_uniform_indices(&mut gl, CLIENT_PROGRAM_ID, &names, &mut indices));
    assert_eq!([1, GL_INVALID_INDEX], indices);

    // Both "foo" and "foo[0]" are valid names for an array, but not "foo[1]".
    let names: [&[u8]; 3] = [b"bull", b"bull[0]", b"bull[1]"];
    let mut indices3 = [0 as GLuint; 3];
    assert!(m.get_uniform_indices(&mut gl, CLIENT_PROGRAM_ID, &names, &mut indices3));
    assert_eq!([1, 1, GL_INVALID_INDEX], indices3);
}

#[test]
fn get_active_uniformsiv_cached() {
    let m = manager();
    let es3 = uniforms_es3_data();
    with_program(&m, |p| {
        assert!(!p.is_cached(ProgramInfoType::Es3Uniformsiv));
        p.update_es3_uniformsiv(&es3);
        assert!(p.is_cached(ProgramInfoType::Es3Uniformsiv));
    });
    let mut gl = NoGl;

    let count: GLsizei = 2;
    let indices: [GLuint; 2] = [0, 1];

    let mut block_index = [0 as GLint; 2];
    assert!(m.get_active_uniformsiv(
        &mut gl,
        CLIENT_PROGRAM_ID,
        count,
        &indices,
        GL_UNIFORM_BLOCK_INDEX,
        Some(block_index.as_mut_slice()),
    ));
    let mut offset = [0 as GLint; 2];
    assert!(m.get_active_uniformsiv(
        &mut gl,
        CLIENT_PROGRAM_ID,
        count,
        &indices,
        GL_UNIFORM_OFFSET,
        Some(offset.as_mut_slice()),
    ));
    let mut array_stride = [0 as GLint; 2];
    assert!(m.get_active_uniformsiv(
        &mut gl,
        CLIENT_PROGRAM_ID,
        count,
        &indices,
        GL_UNIFORM_ARRAY_STRIDE,
        Some(array_stride.as_mut_slice()),
    ));
    let mut matrix_stride = [0 as GLint; 2];
    assert!(m.get_active_uniformsiv(
        &mut gl,
        CLIENT_PROGRAM_ID,
        count,
        &indices,
        GL_UNIFORM_MATRIX_STRIDE,
        Some(matrix_stride.as_mut_slice()),
    ));
    let mut is_row_major = [0 as GLint; 2];
    assert!(m.get_active_uniformsiv(
        &mut gl,
        CLIENT_PROGRAM_ID,
        count,
        &indices,
        GL_UNIFORM_IS_ROW_MAJOR,
        Some(is_row_major.as_mut_slice()),
    ));

    assert_eq!([1, 5], block_index);
    assert_eq!([2, 6], offset);
    assert_eq!([3, 7], array_stride);
    assert_eq!([4, 8], matrix_stride);
    assert_eq!([0, 1], is_row_major);

    // ES2 parameters.
    let es2 = es2_data();
    with_program(&m, |p| {
        assert!(!p.is_cached(ProgramInfoType::Es2));
        p.update_es2(&es2);
        assert!(p.is_cached(ProgramInfoType::Es2));
    });

    let mut size = [0 as GLint; 2];
    assert!(m.get_active_uniformsiv(
        &mut gl,
        CLIENT_PROGRAM_ID,
        count,
        &indices,
        GL_UNIFORM_SIZE,
        Some(size.as_mut_slice()),
    ));
    let mut ty = [0 as GLint; 2];
    assert!(m.get_active_uniformsiv(
        &mut gl,
        CLIENT_PROGRAM_ID,
        count,
        &indices,
        GL_UNIFORM_TYPE,
        Some(ty.as_mut_slice()),
    ));
    let mut name_length = [0 as GLint; 2];
    assert!(m.get_active_uniformsiv(
        &mut gl,
        CLIENT_PROGRAM_ID,
        count,
        &indices,
        GL_UNIFORM_NAME_LENGTH,
        Some(name_length.as_mut_slice()),
    ));

    assert_eq!([1, 2], size);
    assert_eq!([GL_FLOAT as GLint, GL_FLOAT_VEC4 as GLint], ty);
    // The name lengths in ES2 data are 3 and 7, plus one for the NUL.
    assert_eq!([4, 8], name_length);
}

/// ES2 uniform parameters must not be read when the cached ES2 info does not
/// match the ES3 uniform count that `indices` were validated against. The C++
/// test expects a CHECK failure. Here the call reports failure instead.
#[test]
fn get_uniformsiv_checks_es2_matches_es3_count() {
    let m = manager();
    let es3 = uniforms_es3_data();
    with_program(&m, |p| {
        p.update_es3_uniformsiv(&es3);
        assert!(p.is_cached(ProgramInfoType::Es3Uniformsiv));
        assert!(!p.is_cached(ProgramInfoType::Es2));

        let indices: [GLuint; 2] = [0, 1];
        for pname in [GL_UNIFORM_SIZE, GL_UNIFORM_TYPE, GL_UNIFORM_NAME_LENGTH] {
            let mut params = [0 as GLint; 2];
            assert!(!p.get_uniformsiv(2, &indices, pname, Some(params.as_mut_slice()),));
        }
    });
}

#[test]
fn update_program_info_ignores_stale_link_count() {
    let m = manager();
    with_program(&m, |p| assert_eq!(1, p.link_count()));

    let mut link1 = es2_data();
    put(&mut link1, 28, GL_INT); // uniforms[0].type
    let mut link2 = es2_data();
    put(&mut link2, 28, GL_FLOAT_MAT4); // uniforms[0].type
    let stale_blocks = uniform_blocks_data();

    // Relink the same program before Link 1's async return data arrives.
    m.create_info(CLIENT_PROGRAM_ID);
    with_program(&m, |p| assert_eq!(2, p.link_count()));

    // Stale Link 1 updates must be ignored.
    m.update_program_info(CLIENT_PROGRAM_ID, 1, &link1, ProgramInfoType::Es2);
    m.update_program_info(
        CLIENT_PROGRAM_ID,
        1,
        &stale_blocks,
        ProgramInfoType::Es3UniformBlocks,
    );
    with_program(&m, |p| {
        assert!(!p.is_cached(ProgramInfoType::Es2));
        assert!(!p.is_cached(ProgramInfoType::Es3UniformBlocks));
    });

    // The current Link 2 update must be accepted and cached.
    m.update_program_info(CLIENT_PROGRAM_ID, 2, &link2, ProgramInfoType::Es2);
    with_program(&m, |p| {
        assert!(p.is_cached(ProgramInfoType::Es2));
        let info = p.uniform_info(0).expect("uniform info");
        assert_eq!(GL_FLOAT_MAT4, info.ty);
    });
}

#[test]
fn update_es2_caches_info_log() {
    // ProgramES2WithLog: header 0..28, log 28..44.
    let warning: &[u8] = b"warn: precision";
    let mut data = vec![0u8; 44];
    put(&mut data, 0, 1); // link_status
    put(&mut data, 8, 0); // num_uniforms
    put(&mut data, 12, 28); // info_log_offset
    put(&mut data, 16, warning.len() as u32); // info_log_length
    data[28..28 + warning.len()].copy_from_slice(warning);

    let m = manager();
    with_program(&m, |p| {
        assert!(!p.is_cached(ProgramInfoType::InfoLog));
        p.update_es2(&data);
        assert!(p.is_cached(ProgramInfoType::Es2));
        assert!(p.is_cached(ProgramInfoType::InfoLog));

        let mut log_length: GLint = -1;
        assert!(p.get_programiv(GL_INFO_LOG_LENGTH, &mut log_length));
        assert_eq!(warning.len() as GLint + 1, log_length);
        assert_eq!(warning, p.cached_info_log());
    });

    // An empty info log on a newly linked program must return
    // GL_INFO_LOG_LENGTH=0.
    m.create_info(CLIENT_PROGRAM_ID);
    let mut empty_log = vec![0u8; PROGRAM_INFO_HEADER_LEN];
    put(&mut empty_log, 0, 1); // link_status
    put(&mut empty_log, 12, PROGRAM_INFO_HEADER_LEN as u32); // info_log_offset
    put(&mut empty_log, 16, 0); // info_log_length
    with_program(&m, |p| {
        p.update_es2(&empty_log);
        assert!(p.is_cached(ProgramInfoType::InfoLog));
        let mut log_length: GLint = -1;
        assert!(p.get_programiv(GL_INFO_LOG_LENGTH, &mut log_length));
        assert_eq!(0, log_length);
        assert!(p.cached_info_log().is_empty());
    });
}

#[test]
fn update_es2_caches_info_log_on_link_failure() {
    // FailedLinkData: header 0..28, log 28..60.
    let error: &[u8] = b"Varying v_uv type mismatch";
    let mut data = vec![0u8; 60];
    put(&mut data, 0, 0); // link_status
    put(&mut data, 12, 28); // info_log_offset
    put(&mut data, 16, error.len() as u32); // info_log_length
    data[28..28 + error.len()].copy_from_slice(error);

    let m = manager();
    with_program(&m, |p| {
        p.update_es2(&data);

        assert!(!p.is_cached(ProgramInfoType::Es2));
        assert!(p.is_cached(ProgramInfoType::InfoLog));
        let mut log_length: GLint = -1;
        assert!(p.get_programiv(GL_INFO_LOG_LENGTH, &mut log_length));
        assert_eq!(error.len() as GLint + 1, log_length);
        assert_eq!(error, p.cached_info_log());
    });
}

#[test]
fn invalidate_info_log_ignores_stale_async_push() {
    // ProgramES2WithLog with a link warning.
    let link_log: &[u8] = b"link warning";
    let mut data = vec![0u8; 44];
    put(&mut data, 0, 1); // link_status
    put(&mut data, 12, 28); // info_log_offset
    put(&mut data, 16, link_log.len() as u32); // info_log_length
    data[28..28 + link_log.len()].copy_from_slice(link_log);

    let m = manager();
    // glValidateProgram() arrives before the async ReturnProgramInfoData.
    m.invalidate_cached_info_log(CLIENT_PROGRAM_ID);
    m.update_program_info(CLIENT_PROGRAM_ID, 1, &data, ProgramInfoType::Es2);

    // The ES2 link metadata is cached, but the stale post-link info log must
    // not overwrite the invalidated post-validate state.
    with_program(&m, |p| {
        assert!(p.is_cached(ProgramInfoType::Es2));
        assert!(!p.is_cached(ProgramInfoType::InfoLog));
    });
}

#[test]
fn update_es2_caches_attached_shader_info_logs() {
    const VERT_ID: GLuint = 101;
    const FRAG_ID: GLuint = 102;
    let vert_warn: &[u8] = b"vs warn: precision";

    let m = manager();
    m.invalidate_cached_shader_info_log(VERT_ID);
    m.invalidate_cached_shader_info_log(FRAG_ID);
    m.create_info(CLIENT_PROGRAM_ID);
    // Batch compilation of an unrelated shader and deletion of an unrelated
    // program must not prevent caching this program's shader logs.
    m.invalidate_cached_shader_info_log(103);
    m.delete_info(999);

    let payload = build_shader_logs_payload(&[(VERT_ID, vert_warn), (FRAG_ID, b"")]);
    m.update_program_info(CLIENT_PROGRAM_ID, 2, &payload, ProgramInfoType::Es2);

    let mut log_len: GLint = -1;
    assert!(m.get_cached_shaderiv(VERT_ID, GL_INFO_LOG_LENGTH, &mut log_len));
    assert_eq!(vert_warn.len() as GLint + 1, log_len);
    let mut out_buf = [0u8; 64];
    let mut written: GLsizei = 0;
    assert!(m.get_cached_shader_info_log(
        VERT_ID,
        out_buf.len() as GLsizei,
        Some(&mut written),
        Some(out_buf.as_mut_slice()),
    ));
    assert_eq!(vert_warn, &out_buf[..written as usize]);

    log_len = -1;
    assert!(m.get_cached_shaderiv(FRAG_ID, GL_INFO_LOG_LENGTH, &mut log_len));
    assert_eq!(0, log_len);
    written = -1;
    assert!(m.get_cached_shader_info_log(
        FRAG_ID,
        out_buf.len() as GLsizei,
        Some(&mut written),
        Some(out_buf.as_mut_slice()),
    ));
    assert_eq!(0, written);
}

#[test]
fn invalidate_cached_shader_info_log_ignores_stale_async_push() {
    const INVALIDATED_ID: GLuint = 201;
    const UNCHANGED_ID: GLuint = 202;

    // The per-shader invalidation epoch filters INVALIDATED_ID while still
    // caching the untouched UNCHANGED_ID. Invalid ids (9999, 0) never populate
    // the cache.
    let m = manager();
    m.create_info(CLIENT_PROGRAM_ID);
    m.invalidate_cached_shader_info_log(INVALIDATED_ID);
    m.invalidate_cached_shader_info_log(9999);
    m.invalidate_cached_shader_info_log(0);
    let payload =
        build_shader_logs_payload(&[(INVALIDATED_ID, b"stale"), (UNCHANGED_ID, b"stale")]);
    m.update_program_info(CLIENT_PROGRAM_ID, 2, &payload, ProgramInfoType::Es2);

    let mut log_len: GLint = -1;
    for id in [INVALIDATED_ID, 9999, 0] {
        assert!(!m.get_cached_shaderiv(id, GL_INFO_LOG_LENGTH, &mut log_len));
    }
    assert!(m.get_cached_shaderiv(UNCHANGED_ID, GL_INFO_LOG_LENGTH, &mut log_len));
    assert_eq!(6, log_len);

    // Exceeding the invalidation epoch map cap clears the map and bumps the
    // epoch floor, rejecting any in-flight stale push.
    m.create_info(CLIENT_PROGRAM_ID);
    for i in 0..=MAX_TRACKED_SHADER_INVALIDATION_EPOCHS {
        m.invalidate_cached_shader_info_log(10000 + i as GLuint);
    }
    let payload = build_shader_logs_payload(&[(203, b"stale")]);
    m.update_program_info(CLIENT_PROGRAM_ID, 3, &payload, ProgramInfoType::Es2);
    assert!(!m.get_cached_shaderiv(203, GL_INFO_LOG_LENGTH, &mut log_len));
}

#[test]
fn update_cached_shader_info_logs_rejects_malformed_entries() {
    const VALID_ID: GLuint = 401;
    const OOB_OFFSET_ID: GLuint = 402;
    const OOB_LEN_ID: GLuint = 403;
    const OVERSIZE_ID: GLuint = 404;
    const FRESH_ID: GLuint = 405;
    let good_log: &[u8] = b"ok warn";

    // Payload: header 0..28, log 28..44, entries 44..104 (5 x 12 bytes).
    let build = |num: u32, entries: [(GLuint, u32, u32); 5]| -> Vec<u8> {
        let mut b = vec![0u8; 104];
        put(&mut b, 0, 1); // link_status
        put(&mut b, 20, 44); // shader_info_logs_offset
        put(&mut b, 24, num); // num_shader_info_logs
        b[28..28 + good_log.len()].copy_from_slice(good_log);
        for (i, (id, offset, length)) in entries.into_iter().enumerate() {
            put(&mut b, 44 + i * 12, id);
            put(&mut b, 44 + i * 12 + 4, offset);
            put(&mut b, 44 + i * 12 + 8, length);
        }
        b
    };

    let entries = [
        (0, 28, good_log.len() as u32),
        (OOB_OFFSET_ID, 4, 4),
        (OOB_LEN_ID, 28, 1024),
        (
            OVERSIZE_ID,
            28,
            MAX_CACHED_SHADER_INFO_LOGS_TOTAL_LENGTH + 1,
        ),
        (VALID_ID, 28, good_log.len() as u32),
    ];
    let m = manager();
    m.update_program_info(
        CLIENT_PROGRAM_ID,
        1,
        &build(5, entries),
        ProgramInfoType::Es2,
    );

    let mut log_len: GLint = -1;
    for bad_id in [0, OOB_OFFSET_ID, OOB_LEN_ID, OVERSIZE_ID] {
        assert!(!m.get_cached_shaderiv(bad_id, GL_INFO_LOG_LENGTH, &mut log_len));
    }
    assert!(m.get_cached_shaderiv(VALID_ID, GL_INFO_LOG_LENGTH, &mut log_len));
    assert_eq!(good_log.len() as GLint + 1, log_len);

    // An overflowing num_shader_info_logs must reject the entire batch.
    m.create_info(CLIENT_PROGRAM_ID);
    let mut fresh_entries = entries;
    fresh_entries[4].0 = FRESH_ID;
    m.update_program_info(
        CLIENT_PROGRAM_ID,
        2,
        &build(0xFFFF_FFFF, fresh_entries),
        ProgramInfoType::Es2,
    );
    assert!(!m.get_cached_shaderiv(FRESH_ID, GL_INFO_LOG_LENGTH, &mut log_len));
}

#[test]
fn get_cached_shader_info_log_edge_cases_and_kill_switch() {
    const SHADER_ID: GLuint = 601;
    let mut m = manager();
    m.update_program_info(
        CLIENT_PROGRAM_ID,
        1,
        &build_shader_logs_payload(&[(SHADER_ID, b"abcdef")]),
        ProgramInfoType::Es2,
    );

    // Non-GL_INFO_LOG_LENGTH pnames miss and leave *params untouched.
    for pname in [GL_COMPILE_STATUS, GL_SHADER_TYPE] {
        let mut param: GLint = 77;
        assert!(!m.get_cached_shaderiv(SHADER_ID, pname, &mut param));
        assert_eq!(77, param);
    }

    // bufsize == 0, bufsize == 1, infolog == nullptr, and length == nullptr.
    let mut sentinel = *b"XXX\0";
    let mut written: GLsizei = -1;
    assert!(m.get_cached_shader_info_log(SHADER_ID, 0, Some(&mut written), Some(&mut sentinel)));
    assert_eq!(0, written);
    assert_eq!(b"XXX\0", &sentinel);

    written = -1;
    assert!(m.get_cached_shader_info_log(SHADER_ID, 1, Some(&mut written), Some(&mut sentinel)));
    assert_eq!(0, written);
    assert_eq!(0, sentinel[0]);

    written = -1;
    assert!(m.get_cached_shader_info_log(SHADER_ID, 16, Some(&mut written), None));
    assert_eq!(0, written);

    let mut buf = [0u8; 4];
    assert!(m.get_cached_shader_info_log(SHADER_ID, buf.len() as GLsizei, None, Some(&mut buf)));
    assert_eq!(b"abc\0", &buf);

    // Disabling the feature bypasses lookups and prevents new inserts.
    m.features.set_enabled(&CACHE_SHADER_INFO_LOG, false);
    let mut log_len: GLint = -1;
    assert!(!m.get_cached_shaderiv(SHADER_ID, GL_INFO_LOG_LENGTH, &mut log_len));
    assert!(!m.get_cached_shader_info_log(
        SHADER_ID,
        buf.len() as GLsizei,
        Some(&mut written),
        Some(&mut buf),
    ));
    m.create_info(CLIENT_PROGRAM_ID);
    m.update_program_info(
        CLIENT_PROGRAM_ID,
        2,
        &build_shader_logs_payload(&[(602, b"warn")]),
        ProgramInfoType::Es2,
    );
    m.features.set_enabled(&CACHE_SHADER_INFO_LOG, true);
    assert!(!m.get_cached_shaderiv(602, GL_INFO_LOG_LENGTH, &mut log_len));
}

#[test]
fn cached_shader_info_log_respects_byte_budget() {
    const CHUNK_SIZE: usize = MAX_CACHED_SHADER_INFO_LOGS_TOTAL_LENGTH as usize;
    const CHUNKS_TO_FILL: usize = MAX_TOTAL_CACHED_SHADER_INFO_LOG_BYTES / CHUNK_SIZE;
    let chunk = vec![b'w'; CHUNK_SIZE];

    let m = manager();
    let push_shader = |program_id: GLuint, shader_id: GLuint| {
        m.create_info(program_id);
        let payload = build_shader_logs_payload(&[(shader_id, chunk.as_slice())]);
        m.update_program_info(program_id, 1, &payload, ProgramInfoType::Es2);
    };

    for i in 0..CHUNKS_TO_FILL {
        push_shader(1000 + i as GLuint, 2000 + i as GLuint);
    }
    push_shader(1999, 2999);
    let mut log_len: GLint = -1;
    assert!(!m.get_cached_shaderiv(2999, GL_INFO_LOG_LENGTH, &mut log_len));

    // Evicting one shader reclaims its bytes so a subsequent entry fits.
    m.invalidate_cached_shader_info_log(2000);
    push_shader(1998, 2998);
    assert!(m.get_cached_shaderiv(2998, GL_INFO_LOG_LENGTH, &mut log_len));
    assert_eq!(CHUNK_SIZE as GLint + 1, log_len);
}
