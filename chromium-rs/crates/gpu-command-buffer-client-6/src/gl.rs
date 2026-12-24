// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! GL types and enum values used by the ported code.
//!
//! The values are the Khronos registry values. The OpenGL ES 3.0 values are
//! not in the headers of the snapshot this crate was ported from, so they are
//! taken from the registry instead. The code only compares these values, so
//! they must be distinct and match the C++ names; the numbers are not used for
//! any arithmetic.

pub type GLenum = u32;
pub type GLboolean = u8;
pub type GLuint = u32;
pub type GLint = i32;
pub type GLsizei = i32;

pub const GL_NO_ERROR: GLenum = 0;
pub const GL_INVALID_VALUE: GLenum = 0x0501;
pub const GL_INVALID_OPERATION: GLenum = 0x0502;
pub const GL_OUT_OF_MEMORY: GLenum = 0x0505;
pub const GL_INT: GLenum = 0x1404;
pub const GL_FLOAT: GLenum = 0x1406;
pub const GL_FLOAT_VEC2: GLenum = 0x8B50;
pub const GL_FLOAT_VEC4: GLenum = 0x8B52;
pub const GL_FLOAT_MAT4: GLenum = 0x8B5C;
pub const GL_SHADER_TYPE: GLenum = 0x8B4F;
pub const GL_COMPILE_STATUS: GLenum = 0x8B81;
pub const GL_LINK_STATUS: GLenum = 0x8B82;
pub const GL_INFO_LOG_LENGTH: GLenum = 0x8B84;
pub const GL_ACTIVE_UNIFORMS: GLenum = 0x8B86;
pub const GL_ACTIVE_UNIFORM_MAX_LENGTH: GLenum = 0x8B87;
pub const GL_ACTIVE_ATTRIBUTES: GLenum = 0x8B89;
pub const GL_ACTIVE_ATTRIBUTE_MAX_LENGTH: GLenum = 0x8B8A;
pub const GL_ACTIVE_UNIFORM_BLOCK_MAX_NAME_LENGTH: GLenum = 0x8A35;
pub const GL_ACTIVE_UNIFORM_BLOCKS: GLenum = 0x8A36;
pub const GL_UNIFORM_TYPE: GLenum = 0x8A37;
pub const GL_UNIFORM_SIZE: GLenum = 0x8A38;
pub const GL_UNIFORM_NAME_LENGTH: GLenum = 0x8A39;
pub const GL_UNIFORM_BLOCK_INDEX: GLenum = 0x8A3A;
pub const GL_UNIFORM_OFFSET: GLenum = 0x8A3B;
pub const GL_UNIFORM_ARRAY_STRIDE: GLenum = 0x8A3C;
pub const GL_UNIFORM_MATRIX_STRIDE: GLenum = 0x8A3D;
pub const GL_UNIFORM_IS_ROW_MAJOR: GLenum = 0x8A3E;
pub const GL_UNIFORM_BLOCK_BINDING: GLenum = 0x8A3F;
pub const GL_UNIFORM_BLOCK_DATA_SIZE: GLenum = 0x8A40;
pub const GL_UNIFORM_BLOCK_NAME_LENGTH: GLenum = 0x8A41;
pub const GL_UNIFORM_BLOCK_ACTIVE_UNIFORMS: GLenum = 0x8A42;
pub const GL_UNIFORM_BLOCK_ACTIVE_UNIFORM_INDICES: GLenum = 0x8A43;
pub const GL_UNIFORM_BLOCK_REFERENCED_BY_VERTEX_SHADER: GLenum = 0x8A44;
pub const GL_UNIFORM_BLOCK_REFERENCED_BY_FRAGMENT_SHADER: GLenum = 0x8A46;
pub const GL_INVALID_INDEX: GLuint = 0xFFFF_FFFF;
pub const GL_TRANSFORM_FEEDBACK_VARYING_MAX_LENGTH: GLenum = 0x8C76;
pub const GL_TRANSFORM_FEEDBACK_BUFFER_MODE: GLenum = 0x8C7F;
pub const GL_TRANSFORM_FEEDBACK_VARYINGS: GLenum = 0x8C83;
pub const GL_SEPARATE_ATTRIBS: GLenum = 0x8C8D;

pub const GL_ANY_SAMPLES_PASSED: GLenum = 0x8C2F;
pub const GL_ANY_SAMPLES_PASSED_CONSERVATIVE: GLenum = 0x8D6A;
pub const GL_SAMPLES_PASSED_ARB: GLenum = 0x8914;
pub const GL_TIME_ELAPSED_EXT: GLenum = 0x88BF;
pub const GL_TIMESTAMP_EXT: GLenum = 0x8E28;
pub const GL_TRANSFORM_FEEDBACK_PRIMITIVES_WRITTEN: GLenum = 0x8C88;

pub const GL_GET_ERROR_QUERY_CHROMIUM: GLenum = 0x6003;
pub const GL_COMMANDS_ISSUED_CHROMIUM: GLenum = 0x6004;
pub const GL_ASYNC_PIXEL_PACK_COMPLETED_CHROMIUM: GLenum = 0x6006;
pub const GL_PROGRAM_COMPLETION_QUERY_CHROMIUM: GLenum = 0x6009;
pub const GL_COMMANDS_COMPLETED_CHROMIUM: GLenum = 0x84F7;
pub const GL_READBACK_SHADOW_COPIES_UPDATED_CHROMIUM: GLenum = 0x84F8;
